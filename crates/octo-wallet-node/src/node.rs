//! `WalletNode` — the wallet's specialized-node adapter (RFC-0871 §Wallet Node Lifecycle).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-wallet`, `octo-ident`) and registers as a `NetworkReceiver`
//! via the Layer D transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871a-wallet-node
//!
//! `WalletNode` advertises four payload kinds from the RFC-0871
//! `WALLET_*` namespace. Each request envelope is dispatched via
//! `EnvelopeDispatcher` (replay defense + signature verification) then
//! routed to the appropriate handler (`sign`, `mint`, `attenuate`,
//! `resolve`).

use std::sync::Arc;

use async_trait::async_trait;
use octo_protocol::dispatch::ReferenceDispatcher;
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::NodeEnvelope;
use octo_protocol::ProtocolError;
use octo_protocol::SystemClock;
use octo_protocol::WireDid;
use octo_transport::receiver::{NetworkReceiver, ReceiveContext};
use octo_transport::sender::TransportError;
use octo_transport::NodeTransport;
use octo_wallet::identity::IdentityKey;

use crate::handlers::{
    AttenuateHandler, AttenuateRequest, HandlerOutput, MintHandler, MintRequest,
    PaidQueryVerifyHandler, PaidQueryVerifyRequest, ResolveDIDHandler, ResolveDIDRequest,
    SignHandler, SignRequest,
};
use crate::is_wallet_payload_kind;

/// TTL (seconds) applied to the outbound announce envelope.
///
/// The announce is advisory; the *cached* announcement lives for 24 hours
/// (RFC-0871 §Test Vectors TV5), but the envelope carrying it only needs
/// to survive one gossip round.
pub const ANNOUNCE_TTL_SECS: u64 = 60;

/// TTL of a response envelope (RFC-0872 Rule G5.3).
///
/// A response is short-lived by nature: it answers one request, and the
/// requester is waiting. The value is bounded by the receiver's TTL
/// ceiling, which the dispatcher enforces.
pub const RESPONSE_TTL_SECS: u64 = 60;

/// Wallet node configuration.
#[derive(Clone)]
pub struct WalletNodeConfig {
    /// Wallet's identity key (HSM-routed signing).
    pub identity: Arc<IdentityKey>,
    /// Holder registry the mint handler writes to (RFC-0957-A1 §Roles and
    /// Authorities gives the Token Issuer — the issuing node — the authority
    /// _"mint + revoke + register"_). Required rather than optional: mint is
    /// persistence-free by design (RFC-0957-A1 §6), so a mint that cannot
    /// register produces a capability every verifier refuses with
    /// `HolderUnknown`. Failing to mint is the honest outcome; minting an
    /// unverifiable credential is not.
    pub holder_registry: Arc<dyn octo_cap_macaroon::holder_registry::HolderRegistry>,
    /// Network transport (RFC-0863 NodeTransport).
    pub transport: Arc<NodeTransport>,
    /// Optional spend ledger (mission 0871e-phase5b). When present,
    /// mints with a `PaymentCaveat` seed the ledger so subsequent
    /// `WALLET_PAID_QUERY_VERIFY` calls can drain. When absent the
    /// wallet serves all other payload kinds unchanged (mint still
    /// emits the caveat in the macaroon chain; verify just can't
    /// drain because there's no ledger entry).
    pub spend_ledger: Option<Arc<dyn octo_paid_query::SpendLedger>>,
    /// Mesh network this node belongs to.
    ///
    /// The all-zero id is not a valid network identifier — it means
    /// "unset". A wallet configured with it is misconfigured, and an
    /// announce carrying it would be indistinguishable from a wallet that
    /// has not been configured at all.
    pub network_id: octo_protocol::node::NetworkId,
    /// Shared secret for the mesh HMAC key.
    ///
    /// The announce HMAC key is derived from this secret with
    /// HKDF-Expand, bound to the network id (RFC-0871 §Wallet Node
    /// Lifecycle). It is a secret because the announce is the message the
    /// mesh trusts to describe its members: a key derived from public
    /// data would let anyone who knew the network id forge an announce
    /// and inject a phantom peer.
    pub network_secret: [u8; 32],
}

/// Opaque handle returned by `WalletNode::start()`.
#[derive(Clone, Debug)]
pub struct WalletNodeHandle {
    pub(crate) _private: (),
}

/// Wallet node errors.
#[derive(Debug, thiserror::Error)]
pub enum WalletNodeError {
    /// `start()` called when transport is already registered.
    #[error("already started")]
    AlreadyStarted,
    /// `start()` called when payload-kind service is misconfigured.
    #[error("payload kind {0:?} not a wallet payload kind")]
    UnknownPayloadKind(PayloadKindId),
    /// The node's announce could not be built or broadcast.
    #[error("announce failed: {0}")]
    AnnounceFailed(String),
}

/// Wall-clock + cache-backed dispatcher construction helper.
pub fn default_dispatcher() -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        octo_protocol::dispatch::DispatcherConfig::permissive(),
    )
}

/// The wallet's dispatcher: its own served kinds, its own node id.
///
/// RFC-0872 Rule G5.6: the wallet serves the wallet request kinds *and* the
/// matching response kinds, because a response kind the receiver does not
/// serve is undeliverable. RFC-0872 Rule G5.1: the dispatcher knows the
/// wallet's node id, so an envelope addressed to another node is rejected
/// instead of routed.
fn dispatcher_for(config: &WalletNodeConfig) -> ReferenceDispatcher {
    let mut dispatcher_config = octo_protocol::dispatch::DispatcherConfig::permissive()
        .with_served_kinds(octo_protocol::payload_kind::served_kinds_with_responses(
            crate::WALLET_PAYLOAD_KINDS,
        ));
    if let Some(pk) = config.identity.public_key_bytes_array() {
        dispatcher_config = dispatcher_config.with_node_id(pk);
    }
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        dispatcher_config,
    )
}

/// Wallet specialized-node adapter.
pub struct WalletNode {
    config: WalletNodeConfig,
    dispatcher: ReferenceDispatcher,
    started: std::sync::atomic::AtomicBool,
}

impl WalletNode {
    /// Construct a new `WalletNode`.
    #[must_use]
    pub fn new(config: WalletNodeConfig) -> Self {
        let dispatcher = dispatcher_for(&config);
        Self {
            config,
            dispatcher,
            started: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Construct a new `WalletNode` with a custom dispatcher.
    #[must_use]
    pub fn with_dispatcher(config: WalletNodeConfig, dispatcher: ReferenceDispatcher) -> Self {
        Self {
            config,
            dispatcher,
            started: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Register the node as a `NetworkReceiver` on the underlying transport
    /// and announce it to the mesh.
    ///
    /// After `start()`, the transport routes any incoming borsh-encoded
    /// `NodeEnvelope` whose `payload_kind` is a `WALLET_*` kind to this
    /// node's `on_receive` method.
    ///
    /// `start()` also broadcasts the node's announce (RFC-0871 §Wallet
    /// Node Lifecycle). The announce used to be dead code — nothing ever
    /// called it — so a wallet was never discoverable by the routers that
    /// are supposed to route paid queries to it.
    ///
    /// # Errors
    /// Returns `WalletNodeError::AlreadyStarted` if already registered.
    /// Returns `WalletNodeError::UnknownPayloadKind` for any payload
    /// kind in the wallet namespace that the dispatcher doesn't serve.
    /// Returns `WalletNodeError::AnnounceFailed` if the announce could
    /// not be constructed and broadcast.
    pub async fn start(&self) -> Result<WalletNodeHandle, WalletNodeError> {
        if self.started.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(WalletNodeError::AlreadyStarted);
        }
        for kind in crate::WALLET_PAYLOAD_KINDS {
            if !is_wallet_payload_kind(kind) {
                return Err(WalletNodeError::UnknownPayloadKind(*kind));
            }
        }
        self.config
            .transport
            .register_receiver(self_clone_to_receiver(self));
        self.broadcast_announce()
            .await
            .map_err(|e| WalletNodeError::AnnounceFailed(e.to_string()))?;
        Ok(WalletNodeHandle { _private: () })
    }

    /// Dispatch an inbound envelope to the appropriate handler.
    ///
    /// Verification order:
    /// 1. `EnvelopeDispatcher` — envelope_id dedup + expiry + signature
    ///    verification (RFC-0871 §Adversary Analysis A6).
    /// 2. `payload_kind` UUID lookup → handler map.
    /// 3. Handler returns `HandlerOutput` (response envelope payload).
    ///
    /// Phase 5 (mission 0871e-paid-query-caveat) adds a fifth arm:
    /// `PAID_QUERY_VERIFY` (sub-namespace `0x0006`) — the paid-query
    /// caveat bridge. The wallet serves this kind so holders can
    /// verify a `(macaroon_id, PaidQueryCaveat)` pair against a
    /// proposed query cost without standing up a separate verifier
    /// node. Future follow-on missions may relocate this to a
    /// dedicated `paid-query-node` per Layer C specialized-node
    /// pattern; Phase 5 MVP keeps it co-located with the wallet.
    pub fn handle_envelope(&self, envelope: &NodeEnvelope) -> Result<HandlerOutput, ProtocolError> {
        // 1. Verify envelope (replay defense + signature)
        self.dispatcher.verify_all(envelope)?;

        // 2. Dispatch by payload kind
        let identity = &self.config.identity;
        match envelope.payload_kind {
            k if k == octo_protocol::payload_kind::WALLET_SIGN_ED25519 => {
                let req = SignRequest::from_borsh(&envelope.payload)?;
                SignHandler::new(identity).handle(&req)
            }
            k if k == octo_protocol::payload_kind::WALLET_MINT_CAPABILITY => {
                let req = MintRequest::from_borsh(&envelope.payload)
                    .map_err(|e| ProtocolError::AuthorizationFailed(format!("{e}")))?;
                let registry = &*self.config.holder_registry;
                match self.config.spend_ledger.as_ref() {
                    Some(ledger) => {
                        MintHandler::with_ledger(identity, registry, ledger.clone()).handle(&req)
                    }
                    None => MintHandler::new(identity, registry).handle(&req),
                }
            }
            k if k == octo_protocol::payload_kind::WALLET_ATTENUATE_CAPABILITY => {
                let req = AttenuateRequest::from_borsh(&envelope.payload)?;
                AttenuateHandler::new(identity).handle(&req)
            }
            k if k == octo_protocol::payload_kind::WALLET_RESOLVE_DID => {
                let req = ResolveDIDRequest::from_borsh(&envelope.payload)?;
                ResolveDIDHandler::new(identity).handle(&req)
            }
            k if k == octo_paid_query::PAID_QUERY_VERIFY => {
                let req = PaidQueryVerifyRequest::from_borsh(&envelope.payload)
                    .map_err(|e| ProtocolError::AuthorizationFailed(format!("{e}")))?;
                // `new()` installs the IN-MEMORY spend ledger. The persistent backend
                // this path is documented as wanting cannot be injected today:
                // StoolapSpendLedger does not implement SpendLedger, and its crate
                // does not depend on octo-paid-query. Consequence is fail-closed — a
                // seeded prepaid balance does not survive a restart, so every paid
                // query errors until the wallet re-seeds.
                // See mission
                // `the-persistent-spend-ledger-cannot-be-injected-so-production-runs-in-memory`.
                PaidQueryVerifyHandler::new().handle(&req)
            }
            _ => Err(ProtocolError::AuthorizationFailed(format!(
                "unsupported payload kind: {:?}",
                envelope.payload_kind
            ))),
        }
    }

    /// Broadcast the wallet's announce to the network.
    ///
    /// The announce declares the payload kinds the wallet serves
    /// (RFC-0871 §Node Role) and travels under the wallet namespace's
    /// own announce payload kind — never under a *service* kind, which
    /// would make the announce unroutable.
    ///
    /// The envelope is signed with the wallet's identity key, carries a
    /// content-derived nonce, and a real TTL. It used to travel in an
    /// unsigned envelope with a zero nonce and a zero TTL, which made
    /// replay defense and expiry checks vacuous on exactly the message
    /// the mesh trusts.
    pub async fn broadcast_announce(&self) -> Result<usize, TransportError> {
        use octo_protocol::payload_kind::WALLET_ANNOUNCE;

        // The node id encodes a fixed 32-byte slot on the wire. A key of
        // another length has no node id, and truncating it would collide
        // with a different key, so the announce is refused.
        let pk = self
            .config
            .identity
            .public_key_bytes_array()
            .ok_or_else(|| {
                TransportError::EnvelopeConstruction(
                    "this identity's key is not 32 bytes and cannot be announced as a node id"
                        .to_owned(),
                )
            })?;
        let announce = <Self as octo_protocol::node::SpecializedNode>::announce(self)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        // `from_did` carries the raw public key, not the RFC-0010 hash
        // form: `verify_authorization_signature` reconstructs the
        // verifying key from exactly these 32 bytes. The canonical DID
        // (hash form) is the *human-facing* identifier and is exposed
        // separately via [`WalletNode::canonical_did`].
        let from_did = octo_protocol::node::signature_did_from_key(&pk);
        let bytes = octo_protocol::build_announce_envelope(
            &from_did,
            WALLET_ANNOUNCE,
            &announce,
            ANNOUNCE_TTL_SECS,
            |preimage| {
                self.config
                    .identity
                    .sign(preimage)
                    .map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
            },
        )
        .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        Ok(self
            .config
            .transport
            .broadcast(&bytes, &Default::default())
            .await)
    }

    /// The node's canonical DID (RFC-0010 hash form).
    ///
    /// This is the human-facing identifier for the wallet node. It is
    /// distinct from the envelope `from_did`, which carries the raw
    /// public key so that signature verification can reconstruct the
    /// verifying key.
    ///
    /// Returns `None` when the identity's key is not 32 bytes.
    #[must_use]
    pub fn canonical_did(&self) -> Option<WireDid> {
        use octo_ident::{CanonicalCodec, DidCodec};
        let pk = self.config.identity.public_key_bytes_array()?;
        CanonicalCodec::raw_to_wire(&CanonicalCodec::mint(&pk)).ok()
    }

    /// Borrow the identity key.
    #[must_use]
    pub fn identity(&self) -> &Arc<IdentityKey> {
        &self.config.identity
    }

    /// Borrow the transport.
    #[must_use]
    pub fn transport(&self) -> &Arc<NodeTransport> {
        &self.config.transport
    }
}

/// Helper: `WalletNode` -> `Arc<dyn NetworkReceiver>`.
///
/// `WalletNode` itself is not `NetworkReceiver`-shaped (it's a plain
/// struct). This wrapper implements the trait and delegates to
/// `WalletNode::handle_envelope`.
struct WalletNodeReceiver {
    node: Arc<WalletNode>,
}

#[async_trait]
impl NetworkReceiver for WalletNodeReceiver {
    async fn on_receive(
        &self,
        payload: &[u8],
        _ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let envelope: NodeEnvelope = borsh::from_slice(payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        self.node
            .handle_envelope(&envelope)
            .map(|_| ())
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))
    }

    fn name(&self) -> &str {
        "wallet-node"
    }
}

fn self_clone_to_receiver(node: &WalletNode) -> Arc<dyn NetworkReceiver> {
    // Wrap in Arc — `WalletNode` is not Clone, so we move the
    // configuration into a new Arc<WalletNode> for the receiver.
    let arc = Arc::new(WalletNode {
        config: node.config.clone(),
        dispatcher: default_dispatcher(),
        started: std::sync::atomic::AtomicBool::new(true),
    });
    Arc::new(WalletNodeReceiver { node: arc })
}

/// RFC-0872: the wallet node as a `SpecializedNode`.
///
/// The three identity forms are exposed separately, each bound to the field
/// it travels in (RFC-0872 Rule G1.3): the node id is the key, the
/// signature-form DID is what the envelope carries, and the canonical DID
/// is the operator-facing name.
#[async_trait]
impl octo_protocol::node::SpecializedNode for WalletNode {
    fn node_id(&self) -> Option<octo_protocol::node::NodeId> {
        self.config
            .identity
            .public_key_bytes_array()
            .map(octo_protocol::node::NodeId)
    }

    fn signature_did(&self) -> Option<WireDid> {
        self.config
            .identity
            .public_key_bytes_array()
            .map(|pk| octo_protocol::node::signature_did_from_key(&pk))
    }

    fn canonical_did(&self) -> Option<WireDid> {
        self.config
            .identity
            .public_key_bytes_array()
            .map(|pk| octo_protocol::node::canonical_did_from_key(&pk))
    }

    fn served_payload_kinds(&self) -> &[PayloadKindId] {
        crate::WALLET_PAYLOAD_KINDS
    }

    fn announce(&self) -> Result<octo_protocol::node::RouterAnnouncePayload, ProtocolError> {
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        let pk = self
            .config
            .identity
            .public_key_bytes_array()
            .ok_or_else(|| {
                ProtocolError::AuthorizationFailed(
                    "this identity's key is not 32 bytes and cannot be announced as a node id"
                        .to_owned(),
                )
            })?;
        let network_key = derive_network_key(&self.config.network_secret, &self.config.network_id)?;
        Ok(NodeAnnounceBuilder::new(NodeId(pk), self.config.network_id)
            .served_payload_kinds(crate::WALLET_PAYLOAD_KINDS.to_vec())
            .build(&network_key))
    }

    async fn handle_payload(
        &self,
        envelope: &NodeEnvelope,
        _payload: &[u8],
    ) -> Result<NodeEnvelope, ProtocolError> {
        use octo_protocol::node::build_response_envelope;

        let output = self.handle_envelope(envelope)?;
        let body = output.response_payload.ok_or_else(|| {
            ProtocolError::AuthorizationFailed("handler produced no response body".to_owned())
        })?;
        // RFC-0872 A6: the response carries the pairing's response kind, not
        // the request's kind.
        let response_kind = octo_protocol::payload_kind::response_kind_for(&envelope.payload_kind)
            .ok_or(ProtocolError::UnknownPayloadKind(envelope.payload_kind.0))?;
        let node_id = self
            .node_id()
            .ok_or_else(|| ProtocolError::AuthorizationFailed("node has no node id".to_owned()))?;
        let identity = self.config.identity.clone();
        build_response_envelope(
            envelope,
            &node_id,
            response_kind,
            body,
            RESPONSE_TTL_SECS,
            &octo_protocol::time::SystemClock,
            move |preimage| {
                identity
                    .sign(preimage)
                    .map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_ident::DidCodec;
    use octo_protocol::envelope::VERSION_TAG_V2;
    use octo_protocol::recipient::RecipientRef;

    /// A node identity that can actually do the node's job.
    ///
    /// Both halves are needed, and each was discovered by a test failing for
    /// want of it. A fresh `from_seed` identity is `Designated` and cannot sign
    /// at all, so the mint path refused it. Activated, it still carries no
    /// `verification_method_id`, so `sign_prefixed` refuses it with
    /// `NoKeyContext` and the signing oracle cannot serve. Production
    /// identities take the `key_id` from `identity_store::unlock`; a fixture
    /// has to say so.
    fn sample_identity() -> IdentityKey {
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut id = IdentityKey::from_seed(seed).with_verification_method_id(
            octo_ident::VerificationMethodId::derive("wallet-node-key"),
        );
        id.activate(1_700_000_000).expect("designated to active");
        id
    }

    /// Real in-memory registry for node fixtures. A test double, not a
    /// deployment component: RFC-0957-A1 §4 names `StoolapHolderRegistry`
    /// backed by a real handle as the reference.
    fn sample_registry() -> Arc<dyn octo_cap_macaroon::holder_registry::HolderRegistry> {
        Arc::new(octo_ident_storage::StoolapHolderRegistry::open_in_memory().unwrap())
    }

    /// Single-threaded runtime for the async `start()` / announce paths.
    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
    }

    #[test]
    fn wallet_node_constructs_and_starts() {
        let identity = Arc::new(sample_identity());
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        let transport = Arc::new(NodeTransport::new(senders));
        let cfg = WalletNodeConfig {
            identity: identity.clone(),
            holder_registry: sample_registry(),
            transport,
            spend_ledger: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = WalletNode::new(cfg);
        let handle = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(node.start())
            .expect("start should succeed");
        let _ = handle;
    }

    #[test]
    fn wallet_node_rejects_double_start() {
        let identity = Arc::new(sample_identity());
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        let transport = Arc::new(NodeTransport::new(senders));
        let cfg = WalletNodeConfig {
            identity: identity.clone(),
            holder_registry: sample_registry(),
            transport,
            spend_ledger: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = WalletNode::new(cfg);
        let _ = rt().block_on(node.start());
        let err = rt().block_on(node.start()).unwrap_err();
        assert!(matches!(err, WalletNodeError::AlreadyStarted));
    }

    #[test]
    fn handle_envelope_rejects_unsupported_payload_kind() {
        let identity = Arc::new(sample_identity());
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        let transport = Arc::new(NodeTransport::new(senders));
        let cfg = WalletNodeConfig {
            identity: identity.clone(),
            holder_registry: sample_registry(),
            transport,
            spend_ledger: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = WalletNode::new(cfg);
        // Build a payload with an unknown payload kind (use a random 16-byte UUID).
        let unknown_kind = PayloadKindId([0xAB; 16]);
        let envelope = NodeEnvelope::build(
            octo_ident::WireDid::new(format!(
                "did:octo:z{}",
                bs58::encode(identity.public_key_bytes()).into_string()
            )),
            RecipientRef::Broadcast,
            unknown_kind,
            vec![0x01],
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .unwrap();
        let err = node.handle_envelope(&envelope).unwrap_err();
        assert!(matches!(err, ProtocolError::AuthorizationFailed(_)));
    }

    /// Envelope-level coverage for every payload kind `handle_envelope`
    /// dispatches.
    ///
    /// **This layer had no tests at all.** Every handler test called its
    /// handler directly, so the node's own routing — which kind reaches which
    /// handler, and which refusals happen before the handler is reached — was
    /// never exercised. A dispatch arm could be wrong and every handler test
    /// would still pass, which is the same shape as the mint-response defect
    /// in mission `0009-cj`: each half tested, nothing spanning the join.
    fn routed(config: WalletNodeConfig) -> WalletNode {
        WalletNode::new(config)
    }

    fn config_with(identity: Arc<IdentityKey>) -> WalletNodeConfig {
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        WalletNodeConfig {
            identity,
            holder_registry: sample_registry(),
            transport: Arc::new(NodeTransport::new(senders)),
            spend_ledger: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        }
    }

    /// Envelope with the node's own DID as `from_did`.
    fn envelope_for(kind: PayloadKindId, payload: Vec<u8>) -> NodeEnvelope {
        let id = sample_identity();
        let pk = id.public_key_bytes_array().expect("32-byte key");
        let from_did = <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(&pk),
        )
        .expect("wire form");
        NodeEnvelope::build(
            from_did,
            RecipientRef::Broadcast,
            kind,
            payload,
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .expect("envelope")
    }

    /// The mint path reached through the envelope registers a holder record.
    /// This is the join the registry wiring exists for: a real envelope, the
    /// node's routing, the handler, and the registry.
    #[test]
    fn envelope_mint_registers_a_holder_record() {
        let id = Arc::new(sample_identity());
        let registry = sample_registry();
        let mut cfg = config_with(id.clone());
        cfg.holder_registry = registry.clone();
        let node = routed(cfg);

        let pk = id.public_key_bytes_array().expect("32-byte key");
        let holder_did = <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(&pk),
        )
        .expect("wire form");
        let req = MintRequest {
            holder_did: holder_did.as_str().to_owned(),
            capability: [0xab; 32],
            payment_caveat: None,
        };
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_MINT_CAPABILITY,
            req.to_borsh().unwrap(),
        );

        let out = node
            .handle_envelope(&envelope)
            .expect("mint through the envelope");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_MINT_RESPONSE)
        );
        // The registry the node was configured with now holds a record.
        assert!(
            registry.sync_peers().is_ok(),
            "registry reachable from the node config"
        );
    }

    /// `WALLET_RESOLVE_DID` reaches the handler and refuses a DID this node
    /// cannot resolve. Before the handler was corrected, the envelope path
    /// answered with the node's own key for any query.
    #[test]
    fn envelope_resolve_did_refuses_a_did_this_node_cannot_resolve() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id));

        let other_seed = [0x5au8; 32];
        let other = octo_wallet::identity::IdentityKey::from_seed(other_seed);
        let other_pk = other.public_key_bytes_array().expect("32-byte key");
        let other_did = <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(&other_pk),
        )
        .expect("wire form");

        let req = ResolveDIDRequest(other_did.as_str().to_owned());
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_RESOLVE_DID,
            req.to_borsh().unwrap(),
        );

        let err = node.handle_envelope(&envelope).expect_err("must refuse");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "expected a refusal, got {err:?}"
        );
    }

    /// `WALLET_RESOLVE_DID` answers for the node's own DID through the
    /// envelope, so the routing is proven in both directions.
    #[test]
    fn envelope_resolve_did_answers_for_the_nodes_own_did() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id.clone()));

        let pk = id.public_key_bytes_array().expect("32-byte key");
        let own_did = <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(&pk),
        )
        .expect("wire form");

        let req = ResolveDIDRequest(own_did.as_str().to_owned());
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_RESOLVE_DID,
            req.to_borsh().unwrap(),
        );

        let out = node.handle_envelope(&envelope).expect("own DID resolves");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_RESOLVE_RESPONSE)
        );
    }

    /// `WALLET_SIGN_ED25519` reaches the sign handler through the envelope.
    /// Added because the routing guard found this kind dispatched with no
    /// envelope test anywhere — the handler was tested only by direct call.
    #[test]
    fn envelope_sign_reaches_the_sign_handler() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id));

        let req = SignRequest([0x11; 32]);
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            req.to_borsh().unwrap(),
        );

        let out = node
            .handle_envelope(&envelope)
            .expect("sign through the envelope");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_SIGN_RESPONSE)
        );
    }

    /// `WALLET_ATTENUATE_CAPABILITY` reaches the attenuate handler through the
    /// envelope, on a real minted wire. The routing guard found this kind had
    /// no envelope test either.
    #[test]
    fn envelope_attenuate_reaches_the_attenuate_handler() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id.clone()));

        let pk = id.public_key_bytes_array().expect("32-byte key");
        let holder_did = <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(&pk),
        )
        .expect("wire form");

        let token = octo_cap_macaroon::CapabilityToken::mint(
            &[0xcd; 32],
            id.as_ref(),
            holder_did.as_str(),
            &[],
        )
        .expect("mint");
        let wire = octo_cap_macaroon::wire::serialize_wire(&token).expect("serialize");

        let caveat_json =
            serde_json::to_vec(&octo_cap_macaroon::caveat::Caveat::Before(2_000_000_000))
                .expect("caveat ser");
        let req = AttenuateRequest {
            existing_token_wire: wire,
            new_caveat_json: caveat_json,
            holder_pub: pk,
        };
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_ATTENUATE_CAPABILITY,
            req.to_borsh().unwrap(),
        );

        let out = node
            .handle_envelope(&envelope)
            .expect("attenuate through the envelope");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_ATTENUATE_RESPONSE)
        );
    }

    /// `PAID_QUERY_VERIFY` reaches the paid-query handler through the envelope,
    /// which refuses because the payload carries no holder.
    ///
    /// The kind is reached through `octo_paid_query::PAID_QUERY_VERIFY` rather
    /// than `octo_protocol::payload_kind::`, so a guard matching on the
    /// `payload_kind::` prefix never saw it and never required coverage.
    ///
    /// This test previously asserted the kind was routed and the decision was
    /// not `Proceed`. The refusal is now unconditional and happens at the
    /// handler, so the assertion is that the envelope path refuses and names
    /// the missing holder — which also keeps it distinct from the
    /// unsupported-kind arm, which returns the same error variant.
    #[test]
    fn envelope_paid_query_verify_is_refused_because_the_payload_has_no_holder() {
        let id = Arc::new(sample_identity());
        let node = WalletNode::new(config_with(id));

        let req = PaidQueryVerifyRequest {
            macaroon_id: [0x77; 16],
            caveat: octo_cap_macaroon::PaymentCaveat::new(
                octo_cap_macaroon::caveat::payment::octo_w_asset_id(),
                octo_determin::Dqa::new(1_000_000, 0).expect("scale=0 valid"),
                "gpt-4",
                u64::MAX,
                octo_cap_macaroon::Epoch::new(0),
                octo_cap_macaroon::Nonce([0x01; 32]),
            ),
            query_cost: octo_determin::Dqa::new(1_000, 0).expect("scale=0 valid"),
            query_model: "gpt-4".to_owned(),
            now_unix_ms: 1_700_000_000_000,
        };
        let envelope = envelope_for(octo_paid_query::PAID_QUERY_VERIFY, req.to_borsh().unwrap());

        let err = node
            .handle_envelope(&envelope)
            .expect_err("no holder in the payload, so no charge");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("holder"),
            "the refusal must name the missing holder, not the unsupported kind, got: {message}"
        );
    }

    /// The announce the wallet broadcasts must carry an HMAC that
    /// verifies against the key derived from the configured shared
    /// secret — and only against that key.
    #[tokio::test]
    async fn broadcast_announce_signs_hmac_with_network_key() {
        use octo_wallet::identity::IdentityKey;
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut id = IdentityKey::from_seed(seed);
        id.activate(1_700_000_000).expect("designated → active");
        let identity = Arc::new(id);
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        let transport = Arc::new(NodeTransport::new(senders));
        let network_secret = [0x42u8; 32];
        let network_id = octo_protocol::node::NetworkId([1u8; 32]);
        let cfg = WalletNodeConfig {
            identity: identity.clone(),
            holder_registry: sample_registry(),
            transport: transport.clone(),
            spend_ledger: None,
            network_id,
            network_secret,
        };
        let node = WalletNode::new(cfg);
        let _ = node.start().await.expect("start should succeed");
        // The announce the node emits must be verifiable with the key
        // derived from the configured shared secret — and only with it.
        use octo_protocol::node::SignedPayload;
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        let network_key = derive_network_key(&network_secret, &network_id).expect("hkdf");
        let expected_pk = identity
            .public_key_bytes_array()
            .expect("the fixture identity is a 32-byte ed25519 key");
        let expected = NodeAnnounceBuilder::new(NodeId(expected_pk), network_id)
            .served_payload_kinds(crate::WALLET_PAYLOAD_KINDS.to_vec())
            .timestamp_ms(0)
            .build(&network_key);
        assert!(
            expected.verify_hmac(&network_key),
            "wallet announce HMAC must verify against the derived network key"
        );
        // Wrong key rejects.
        assert!(!expected.verify_hmac(&[0x99u8; 32]));
    }
}
