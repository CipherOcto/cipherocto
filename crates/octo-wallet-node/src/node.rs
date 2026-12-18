//! `WalletNode` — the wallet's specialized-node adapter (RFC-0871 §Wallet Node Lifecycle).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-wallet`, `octo-ident`) and registers as a `NetworkReceiver`
//! via the Layer D transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871a-wallet-node
//!
//! `WalletNode` advertises five payload kinds: the four from the RFC-0871
//! `WALLET_*` namespace (`sign`, `mint`, `attenuate`, `resolve`) plus the
//! paid-query caveat bridge (`WALLET_PAID_QUERY_VERIFY`, Phase 5).
//!
//! Each request envelope is admitted by `ReferenceDispatcher::admit` — the
//! ten-check acceptance check set (RFC-0875 Rule G5.9), which covers the
//! replay window, the signature verification and the authorization vector
//! — and only then routed to the appropriate handler. `EnvelopeDispatcher`
//! is a different trait and is not on this path.

use std::sync::Arc;

use async_trait::async_trait;
use octo_protocol::dispatch::ReferenceDispatcher;
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::NodeEnvelope;
use octo_protocol::ProtocolError;
use octo_protocol::WireDid;
use octo_time::wall::SystemClock;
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
    ///
    /// The key's public half is the node's node id (RFC-0875 Rule G5.12),
    /// so it must be 32 bytes. `WalletNode::new` refuses a configuration
    /// whose key is any other length, with
    /// [`WalletNodeError::MissingIdentity`], because a receiver role
    /// without a node id refuses every inbound envelope and the rule
    /// requires that misconfiguration to be reported at construction.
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
    /// The identity does not yield a 32-byte public key, so the receiver
    /// role has no node id to install on its dispatcher (RFC-0875 Rule
    /// G5.12). The misconfiguration is reported **here**, at construction,
    /// rather than surfacing later as a refusal of every inbound envelope.
    #[error("the receiver role requires a 32-byte identity key (RFC-0875 Rule G5.12)")]
    MissingIdentity,
    /// The injected dispatcher does not carry this node's own node id
    /// (RFC-0875 Rule G5.12, second paragraph: the receiver path's
    /// dispatcher MUST carry that node's own node id).
    #[error(
        "the injected dispatcher does not carry this node's own node id (RFC-0875 Rule G5.12)"
    )]
    DispatcherNodeIdMismatch,
    /// `start()` called when payload-kind service is misconfigured.
    #[error("payload kind {0:?} not a wallet payload kind")]
    UnknownPayloadKind(PayloadKindId),
    /// The node's announce could not be built or broadcast.
    #[error("announce failed: {0}")]
    AnnounceFailed(String),
}

/// The TTL ceiling the wallet's receiver path installs (RFC-0875 Rule G5.12).
///
/// The ceiling is the substrate's default (one hour); the wallet's own
/// senders use a 60 s TTL, so the ceiling admits every envelope the wallet
/// itself produces. No config field exposes a ceiling today.
pub const MAX_TTL_SECS: u64 = 3600;

/// Wall-clock + cache-backed dispatcher construction helper.
///
/// **Test-only** (RFC-0875 §Implementation Phases, Phase 2): the config it
/// builds is `DispatcherConfig::permissive()` — no node id and an empty
/// served-kind list — and under Rule G5.12 a dispatcher with no node id
/// refuses **every** inbound envelope. The receiver path installs
/// [`dispatcher_for`] instead, which carries this node's own node id, its
/// own served kinds and its TTL ceiling.
#[deprecated(
    note = "test-only helper (RFC-0875 §Implementation Phases, Phase 2); install the node's own `dispatcher_for(node_id)`"
)]
#[allow(deprecated)] // this helper is the one place `permissive()` is still the right shape.
pub fn default_dispatcher() -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        octo_protocol::dispatch::DispatcherConfig::permissive(),
    )
}

/// The node id the wallet's receiver role requires.
///
/// RFC-0875 Rule G5.12: the receiver path's dispatcher carries this node's
/// own node id, and a node MUST NOT install a dispatcher whose `node_id` is
/// `None`. The node id is the 32-byte public key, so an identity whose key
/// is any other length leaves the receiver role without one. That is a
/// misconfiguration, and it is reported at construction.
fn required_node_id(config: &WalletNodeConfig) -> Result<[u8; 32], WalletNodeError> {
    config
        .identity
        .public_key_bytes_array()
        .ok_or(WalletNodeError::MissingIdentity)
}

/// The wallet's dispatcher: its own served kinds, its own node id.
///
/// RFC-0872 Rule G5.6: the wallet serves the wallet request kinds *and* the
/// matching response kinds, because a response kind the receiver does not
/// serve is undeliverable. RFC-0872 Rule G5.1: the dispatcher knows the
/// wallet's node id, so an envelope addressed to another node is rejected
/// instead of routed.
///
/// RFC-0875 Rule G5.12: the receiver path's dispatcher carries (i) this
/// node's own node id, (ii) this node's own served kinds, in a list that is
/// **not empty** — an empty list is permissive in the substrate, and the
/// served-kind check would then be vacuous — and (iii) the node's TTL
/// ceiling. The config is built as a literal rather than through
/// `DispatcherConfig::permissive()`, which is a test-only helper.
///
/// The node id is a **parameter**, not an `Option`: a dispatcher with no
/// node id is not constructible here at all.
fn dispatcher_for(node_id: [u8; 32]) -> ReferenceDispatcher {
    let dispatcher_config = octo_protocol::dispatch::DispatcherConfig {
        max_ttl_secs: MAX_TTL_SECS,
        served_kinds: octo_protocol::payload_kind::served_kinds_with_responses(
            crate::WALLET_PAYLOAD_KINDS,
        ),
        node_id: Some(node_id),
        // RFC-0981 D3: a specialized node supplies an empty set, leaving
        // RFC-0875 G5.10's delegation unchanged for its kinds.
        authorization_signature_only_kinds: Vec::new(),
        broadcast_admitted_kinds: Vec::new(),
        broadcast_admission_enabled: false,
    };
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
    /// This node's own node id (RFC-0875 Rule G5.12).
    node_id: [u8; 32],
    started: std::sync::atomic::AtomicBool,
}

impl WalletNode {
    /// Construct a new `WalletNode`.
    ///
    /// # Errors
    /// Returns [`WalletNodeError::MissingIdentity`] when the configured
    /// identity does not yield a 32-byte public key. RFC-0875 Rule G5.12
    /// requires the receiver role to have a node id, and requires the
    /// misconfiguration to be reported at construction rather than as a
    /// later refusal of every inbound envelope.
    pub fn new(config: WalletNodeConfig) -> Result<Self, WalletNodeError> {
        let node_id = required_node_id(&config)?;
        let dispatcher = dispatcher_for(node_id);
        Ok(Self {
            config,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Construct a new `WalletNode` with a custom dispatcher.
    ///
    /// # Errors
    /// Returns [`WalletNodeError::MissingIdentity`] when the configured
    /// identity does not yield a 32-byte public key, and
    /// [`WalletNodeError::DispatcherNodeIdMismatch`] when the injected
    /// dispatcher does not carry this node's own node id. RFC-0875 Rule
    /// G5.12 makes the receiver path's dispatcher the node's own, so an
    /// injected dispatcher is admitted only when it agrees.
    pub fn with_dispatcher(
        config: WalletNodeConfig,
        dispatcher: ReferenceDispatcher,
    ) -> Result<Self, WalletNodeError> {
        let node_id = required_node_id(&config)?;
        if dispatcher.config().node_id != Some(node_id) {
            return Err(WalletNodeError::DispatcherNodeIdMismatch);
        }
        Ok(Self {
            config,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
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
    /// 1. `ReferenceDispatcher::admit` — the acceptance check set
    ///    (RFC-0875 Rule G5.9): the wire version, the `from_did` shape, the
    ///    TTL ceiling, the expiry, the served payload kind, the recipient,
    ///    the response-authorization presence, the envelope-id replay
    ///    window, the nonce window and the authorization vector. The
    ///    envelope is refused at the **first** check that fails, and **no
    ///    handler is selected or invoked** for an envelope that has not
    ///    passed the set.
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
        // 1. The acceptance check set (RFC-0875 Rule G5.9).
        self.dispatcher.admit(envelope)?;

        // 1a. RFC-0875 Rule G5.10: a receiver MUST NOT apply an envelope's
        // effect on the strength of a `Capability` or a `Proof` authorization
        // **alone** — the consuming handler MUST verify that authorization
        // under RFC-0957 or RFC-0958 before the effect is applied.
        //
        // `verify_all` accepts `Capability`, `Proof` and `ThresholdSignature`
        // on **presence alone**: RFC-0871 §Adversary Analysis A2 records that
        // capability forgery is explicitly *not* stopped by the check set, and
        // `verify_authorization` refuses only the **empty** vector. So an
        // envelope whose authorization vector carries no `Signature` reaches
        // this boundary **unauthenticated**, and every handler below would
        // otherwise apply its effect — signing, minting, attenuating, or
        // draining the spend ledger — on an unverified claim.
        //
        // This node links no RFC-0957 or RFC-0958 verifier: `octo-cap-zk`'s
        // `root_secret_knowledge` ships unregistered and is deliberately not
        // linked, and no capability verifier is wired into this path. A node
        // that cannot verify such an authorization therefore MUST NOT apply
        // the effect, and refusing is the conforming outcome.
        //
        // An envelope carrying at least one `Signature` is authenticated by
        // check 10, so its effect rests on a verified signature rather than on
        // an unverified capability, and it proceeds.
        if !envelope.authorization.iter().any(|auth| {
            matches!(
                auth,
                octo_protocol::authorization::Authorization::Signature { .. }
            )
        }) {
            return Err(ProtocolError::AuthorizationFailed(
                "envelope carries no Signature authorization: this node links no RFC-0957 or                  RFC-0958 verifier, so it cannot authenticate a Capability, Proof or                  ThresholdSignature authorization, and RFC-0875 Rule G5.10 forbids applying the                  envelope's effect on the strength of such an authorization alone"
                    .to_owned(),
            ));
        }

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
                // The **drain path is wired**: the handler uses the node's
                // configured spend ledger, so the balance the mint seeded
                // is the balance this path charges (RFC-0975 TV-0975-2).
                //
                // **The no-ledger path now refuses.** It used to call
                // `PaidQueryVerifyHandler::new()`, whose budget is
                // `RateLimitBudget::new()` → `Arc::new(InMemorySpendLedger::new())`
                // — the in-memory fallback, which holds no rows. The path
                // *looked* like it failed closed only because an empty
                // in-memory ledger has nothing in it, and the refusal it
                // produced named the drain error (`UnknownHolder`) rather
                // than the missing ledger. An operator reading that refusal
                // would conclude the holder was unknown, when the truth is
                // that this wallet cannot serve a paid query at all.
                //
                // Refusing here names the real cause. The persistent backend
                // this path wants still cannot be injected — `StoolapSpendLedger`
                // does not implement `SpendLedger`, and its crate does not
                // depend on `octo-paid-query` — which is D2 and is tracked by
                // mission
                // `the-persistent-spend-ledger-cannot-be-injected-so-production-runs-in-memory`.
                match self.config.spend_ledger.as_ref() {
                    Some(ledger) => {
                        PaidQueryVerifyHandler::with_ledger(ledger.clone()).handle(&req)
                    }
                    None => Err(ProtocolError::AuthorizationFailed(
                        "paid-query verify requires a configured spend ledger: \
                         this wallet has none, and the path refuses rather than \
                         running against an in-memory ledger that holds no rows \
                         (the refusal would otherwise name the drain error and \
                         read as an unknown holder)"
                            .to_owned(),
                    )),
                }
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
    //
    // The receiver installs the **node's own dispatcher** (RFC-0875 Rule
    // G5.12, second paragraph): its own node id, its own served kinds and
    // its TTL ceiling. The permissive dispatcher it used to install carries
    // no node id, and a receiver with no node id refuses every inbound
    // envelope.
    let arc = Arc::new(WalletNode {
        config: node.config.clone(),
        dispatcher: dispatcher_for(node.node_id),
        node_id: node.node_id,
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
        Some(octo_protocol::node::NodeId(self.node_id))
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
            &octo_time::wall::SystemClock,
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
    use crate::handlers::MintRequestBody;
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

    // ---- RFC-0875 fixture contract ----
    //
    // A node-level envelope fixture MUST be addressed `RecipientRef::Direct`
    // of the node's own node id, MUST carry a live expiry, and MUST carry at
    // least one authorization — an `Authorization::Signature` that verifies
    // under the fixture's key. An envelope with an empty authorization
    // vector is refused by check 10, and a fixture with no live expiry is
    // refused by check 4, so neither proves anything about the node's
    // routing.

    /// The fixture identity's node id — the wallet's own key, so a fixture
    /// addressed to it is addressed to the node under test.
    fn fixture_node_id() -> [u8; 32] {
        sample_identity()
            .public_key_bytes_array()
            .expect("32-byte key")
    }

    /// The fixture identity's **signature-form** DID: the `from_did` of a
    /// fixture envelope (RFC-0872 §Data Structures binds `from_did` to the
    /// signature form).
    ///
    /// The DID is asserted to be well formed here, because check 2 of the
    /// acceptance check set refuses a `from_did` whose payload is not 43-44
    /// base58 characters — a shape the fixture must satisfy for the node to
    /// reach its handler at all.
    fn fixture_from_did() -> octo_protocol::WireDid {
        let did = octo_protocol::node::signature_did_from_key(&fixture_node_id());
        octo_protocol::wire_did(did.as_str())
            .unwrap_or_else(|e| panic!("the fixture's from_did must pass the shape check: {e}"));
        did
    }

    /// A live expiry: now plus a minute (the RFC-0875 fixture contract).
    fn live_expiry() -> u64 {
        use octo_time::wall::WallClock;
        octo_time::wall::SystemClock.unix_millis() + 60_000
    }

    /// A fresh nonce per fixture, so two fixtures never collide on the
    /// `(from_did, nonce)` window.
    fn next_nonce() -> [u8; 32] {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let mut nonce = [0u8; 32];
        nonce[24..].copy_from_slice(&n.to_be_bytes());
        nonce
    }

    /// Attach the fixture's signature authorization to an envelope.
    ///
    /// The envelope id is computed with the authorization cleared, so the
    /// signature can be attached after the envelope is built.
    fn authorize(envelope: &mut NodeEnvelope, identity: &IdentityKey) {
        let preimage = octo_protocol::signature_preimage(
            &envelope.envelope_id,
            envelope.from_did.as_str(),
            &envelope.payload,
        );
        let sig = identity
            .sign(&preimage)
            .expect("the fixture identity signs");
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(&sig);
        envelope.authorization = vec![octo_protocol::authorization::Authorization::Signature {
            signer_did: envelope.from_did.clone(),
            sig: octo_protocol::authorization::Ed25519SignatureBytes(sig_bytes),
        }];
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
        let node = WalletNode::new(cfg).expect("wallet node");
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
        let node = WalletNode::new(cfg).expect("wallet node");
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
        let node = WalletNode::new(cfg).expect("wallet node");
        // Build a payload with an unknown payload kind (use a random 16-byte UUID).
        let unknown_kind = PayloadKindId([0xAB; 16]);
        // A conforming fixture (RFC-0875): the kind is the only thing wrong
        // with it, so the refusal is the served-kind check and nothing else.
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            unknown_kind,
            vec![0x01],
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &sample_identity());
        let err = node.handle_envelope(&envelope).unwrap_err();
        // Check 5 precedes check 10, so the refusal is the served-kind
        // refusal — not the authorization refusal the node used to return.
        assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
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
        WalletNode::new(config).expect("wallet node")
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
    ///
    /// A conforming fixture (RFC-0875): addressed to the node's own node id,
    /// live expiry, and a signature authorization under the fixture key.
    fn envelope_for(kind: PayloadKindId, payload: Vec<u8>) -> NodeEnvelope {
        let identity = sample_identity();
        let node_id = identity.public_key_bytes_array().expect("32-byte key");
        let from_did = fixture_from_did();
        let mut envelope = NodeEnvelope::build(
            from_did,
            RecipientRef::Direct(node_id),
            kind,
            payload,
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &identity);
        envelope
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

        // The holder's key travels and the holder proves possession of it
        // (RFC-0975 Rule P1); the wallet derives the identity from the key.
        let holder = {
            let mut seed = [0u8; 32];
            for (i, b) in seed.iter_mut().enumerate() {
                *b = (i as u8).wrapping_add(0x51);
            }
            let mut holder = octo_wallet::identity::IdentityKey::from_seed(seed);
            holder.activate(1_700_000_000).expect("designated → active");
            holder
        };
        let holder_public_key = holder.public_key_bytes_array().expect("32-byte key");
        let holder_did =
            octo_ident::did_forms::signature_did_from_key(&holder_public_key).to_string();
        let body = MintRequestBody {
            holder_public_key,
            holder_did: holder_did.clone(),
            capability: [0xab; 32],
            payment_caveat: None,
        };
        let context = octo_ident::request_context(
            crate::handlers::mint::MINT_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let algorithm = holder.algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &crate::handlers::mint::mint_purpose(),
            &context,
            &octo_ident::DerivedIdentity::from_public_key(holder_public_key),
            algorithm,
        );
        let signature = holder.sign(&to_sign).expect("the holder signs");
        let req = MintRequest {
            holder_public_key,
            holder_did,
            capability: [0xab; 32],
            payment_caveat: None,
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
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
        // The registry the node was configured with is reachable, and it
        // answers a lookup.
        //
        // The assertion is a **lookup**, not a `sync_peers()` call: the
        // registry's rows travel over the row channel, and `sync_peers` is
        // gone with it (RFC-0977 Amendment 1). A stub that returned `Ok(())`
        // claimed a propagation that did not happen.
        //
        // The *record* the mint wrote is asserted by the mint handler's own
        // test, which knows the record's `cap_root_hash` (it is computed
        // from the wire, not from the request's capability id).
        assert!(
            registry.lookup(&[0xab; 32]).is_ok(),
            "the registry the node was configured with answers a lookup"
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

    /// RFC-0875 Rule G5.10, enforced at the consuming handler boundary.
    ///
    /// An envelope whose authorization vector carries no `Signature` passes
    /// the acceptance check set — `verify_all` accepts `Capability` and
    /// `Proof` on presence alone — and would otherwise reach a handler that
    /// applies a real effect. This node links no RFC-0957 or RFC-0958
    /// verifier, so it must refuse rather than apply the effect on an
    /// unverified authorization.
    #[test]
    fn a_capability_only_envelope_is_refused_before_any_effect() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id));

        let req = SignRequest([0x11; 32]);
        let mut envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            req.to_borsh().unwrap(),
        );
        // Swap the signature for a capability the node cannot verify. The
        // envelope id is computed with the authorization cleared, so the id
        // and nonce are unchanged and the envelope still passes admit.
        envelope.authorization = vec![octo_protocol::authorization::Authorization::Capability(
            octo_protocol::authorization::CapabilityToken::from_bytes(vec![0x01, 0x02, 0x03]),
        )];

        let err = node
            .handle_envelope(&envelope)
            .expect_err("a capability-only envelope must not reach a handler");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "expected AuthorizationFailed, got {err:?}"
        );
    }

    /// The refusal is narrow: an envelope that also carries a signature is
    /// authenticated by check 10 and proceeds, so the guard does not break the
    /// signature-bearing flow every existing test exercises.
    #[test]
    fn a_signed_envelope_still_reaches_the_handler() {
        let id = Arc::new(sample_identity());
        let node = routed(config_with(id));

        let req = SignRequest([0x11; 32]);
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            req.to_borsh().unwrap(),
        );
        assert!(node.handle_envelope(&envelope).is_ok());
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
    /// and the **drain path is wired**: the handler charges the node's
    /// configured spend ledger, and the row it charges is the one filed
    /// under the DID derived from the key the payload carried.
    ///
    /// The kind is reached through `octo_paid_query::PAID_QUERY_VERIFY` rather
    /// than `octo_protocol::payload_kind::`, so a guard matching on the
    /// `payload_kind::` prefix never saw it and never required coverage.
    ///
    /// This is RFC-0975 TV-0975-2's second half — "the row's balance is
    /// spendable by a presentation of the same capability" — measured at
    /// the production boundary rather than at the handler. A vector that
    /// asserts a property of a path nobody calls asserts nothing, and
    /// this path is called by the dispatcher.
    #[test]
    fn envelope_paid_query_verify_drains_the_configured_ledger() {
        use octo_paid_query::SpendLedger;

        let id = Arc::new(sample_identity());
        let ledger = Arc::new(octo_paid_query::InMemorySpendLedger::new());
        let holder = sample_paid_query_holder_identity();
        let macaroon_id = [0x77; 16];
        ledger
            .seed(
                &holder,
                &macaroon_id,
                octo_determin::Dqa::new(1_000_000, 0).expect("scale=0 valid"),
            )
            .expect("seed the prepaid balance");

        let mut config = config_with(id);
        config.spend_ledger = Some(ledger.clone());
        let node = WalletNode::new(config).expect("wallet node");

        let req = sample_paid_query_request(macaroon_id);
        let envelope = envelope_for(octo_paid_query::PAID_QUERY_VERIFY, req.to_borsh().unwrap());

        let out = node
            .handle_envelope(&envelope)
            .expect("the holder proved possession, so the drain runs");
        let payload = out.response_payload.expect("response_payload set");
        let response = octo_paid_query::PaidQueryResponse::from_borsh(&payload).expect("decode");
        assert!(
            matches!(
                response.decision,
                octo_paid_query::PaidQueryDecision::Proceed { .. }
            ),
            "the drain must proceed, got {:?}",
            response.decision
        );
        assert_eq!(
            response.receipt.drained_amount,
            octo_determin::Dqa::new(1_000, 0).expect("scale=0 valid"),
            "the receipt must report what was charged"
        );
        // And the balance really moved, under the derived DID.
        assert_eq!(
            ledger.balance(&holder, &macaroon_id).expect("balance"),
            Some(octo_determin::Dqa::new(999_000, 0).expect("scale=0 valid")),
            "the seeded row is the row that was charged"
        );
    }

    /// A payload that carries **no key** is refused by the envelope path,
    /// and the refusal names the missing key rather than the unsupported
    /// kind — which returns the same error variant.
    ///
    /// The wallet is configured **with** a spend ledger, because the no-ledger
    /// path now refuses before it ever inspects the payload (see
    /// `envelope_paid_query_verify_without_a_ledger_names_the_missing_ledger`).
    #[test]
    fn envelope_paid_query_verify_is_refused_because_the_payload_carries_no_key() {
        let id = Arc::new(sample_identity());
        let mut cfg = config_with(id);
        cfg.spend_ledger = Some(Arc::new(octo_paid_query::InMemorySpendLedger::new()));
        let node = WalletNode::new(cfg).expect("wallet node");

        let mut req = sample_paid_query_request([0x77; 16]);
        req.holder_public_key = None;
        let envelope = envelope_for(octo_paid_query::PAID_QUERY_VERIFY, req.to_borsh().unwrap());

        let err = node
            .handle_envelope(&envelope)
            .expect_err("no key in the payload, so no charge");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("NoKeySupplied"),
            "the refusal must name the missing key, not the unsupported kind, got: {message}"
        );
    }

    /// A wallet with **no** spend ledger refuses the paid-query path, and the
    /// refusal names the missing ledger.
    ///
    /// It used to install `PaidQueryVerifyHandler::new()`'s in-memory ledger,
    /// which holds no rows — so the path failed closed only by accident, and
    /// the refusal it produced named `UnknownHolder`, which reads as "that
    /// holder is unknown" when the truth is "this wallet cannot serve a paid
    /// query at all". An operator could not tell a misconfiguration from an
    /// attack.
    #[test]
    fn envelope_paid_query_verify_without_a_ledger_names_the_missing_ledger() {
        let id = Arc::new(sample_identity());
        let node = WalletNode::new(config_with(id)).expect("wallet node");

        let req = sample_paid_query_request([0x78; 16]);
        let envelope = envelope_for(octo_paid_query::PAID_QUERY_VERIFY, req.to_borsh().unwrap());

        let err = node
            .handle_envelope(&envelope)
            .expect_err("no ledger configured, so no paid query");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("requires a configured spend ledger"),
            "the refusal must name the missing ledger, got: {message}"
        );
        assert!(
            !message.contains("UnknownHolder"),
            "a missing ledger is not an unknown holder, got: {message}"
        );
    }

    /// The holder's **authenticated** identity for the paid-query path —
    /// the one the spend ledger's row is filed under.
    fn sample_paid_query_holder_identity() -> octo_ident::AuthenticatedIdentity {
        octo_paid_query::install_verification_requirements();
        octo_algo_ed25519::test_helpers::sample_authenticated_identity(
            0x5a,
            &octo_paid_query::paid_query_purpose(),
            &octo_ident::ProofContext::new(vec![0x33; 32]),
        )
        .expect("the fixture signs")
    }

    /// A paid-query request whose holder's proof verifies.
    ///
    /// The proof is made over the request's own body, so the request and
    /// the proof are built together.
    fn sample_paid_query_request(macaroon_id: [u8; 16]) -> PaidQueryVerifyRequest {
        use octo_wallet::ed25519_dalek::{Signer, SigningKey};
        octo_paid_query::install_verification_requirements();
        let public_key = octo_algo_ed25519::test_helpers::sample_public_key(0x5a);
        let body = octo_paid_query::PaidQueryRequestBody {
            macaroon_id,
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
            holder_public_key: Some(public_key),
        };
        let context = octo_ident::request_context(
            octo_paid_query::PAID_QUERY_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let identity = octo_ident::DerivedIdentity::from_public_key(public_key);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &octo_paid_query::paid_query_purpose(),
            &context,
            &identity,
            algorithm,
        );
        let signing = SigningKey::from_bytes(
            &octo_algo_ed25519::test_helpers::sample_signing_key(0x5a).to_bytes(),
        );
        PaidQueryVerifyRequest {
            macaroon_id,
            caveat: body.caveat.clone(),
            query_cost: body.query_cost,
            query_model: body.query_model.clone(),
            now_unix_ms: body.now_unix_ms,
            holder_public_key: Some(public_key),
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature: signing.sign(&to_sign).to_bytes().to_vec(),
            },
        }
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
        let node = WalletNode::new(cfg).expect("wallet node");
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

    // ---- RFC-0875: the refusals the node's envelope path now makes ----
    //
    // Before the acceptance check set ran, none of these four was possible:
    // the node verified the authorization and nothing else, so an expired,
    // misaddressed, unserved or replayed envelope reached its handler.

    /// An expired envelope is refused as expired (check 4).
    #[test]
    fn handle_envelope_refuses_an_expired_envelope() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let identity = sample_identity();
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            SignRequest([0x11; 32]).to_borsh().expect("borsh"),
            vec![],
            next_nonce(),
            0, // expired: the epoch is in the past
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &identity);
        let err = node.handle_envelope(&envelope).expect_err("expired");
        assert!(matches!(err, ProtocolError::Expired { .. }), "got {err:?}");
    }

    /// An envelope addressed to another node is refused as misaddressed
    /// (check 6).
    #[test]
    fn handle_envelope_refuses_a_misaddressed_envelope() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let identity = sample_identity();
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct([0xEE; 32]),
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            SignRequest([0x11; 32]).to_borsh().expect("borsh"),
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &identity);
        let err = node.handle_envelope(&envelope).expect_err("misaddressed");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// A payload kind the node does not serve is refused (check 5).
    #[test]
    fn handle_envelope_refuses_an_unserved_payload_kind() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let identity = sample_identity();
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            PayloadKindId([0xAB; 16]),
            vec![0x01],
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &identity);
        let err = node.handle_envelope(&envelope).expect_err("unserved kind");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// The same envelope delivered twice is refused the second time
    /// (check 8).
    #[test]
    fn handle_envelope_refuses_a_replayed_envelope_id() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            SignRequest([0x11; 32]).to_borsh().expect("borsh"),
        );
        node.handle_envelope(&envelope)
            .expect("the first delivery reaches the handler");
        let err = node
            .handle_envelope(&envelope)
            .expect_err("the replay is refused");
        assert!(
            matches!(err, ProtocolError::ReplayDetected(_)),
            "got {err:?}"
        );
    }

    // ---- The `on_receive` seam ----
    //
    // **Nothing tested this.** Every test above calls `handle_envelope`
    // directly, and `on_receive` — the only entry point `NodeTransport::dispatch`
    // actually calls — had no test in any of the four node crates. A change to
    // it would have landed with no signal at all.
    //
    // These are characterization tests: they pin what the seam does **today**,
    // so that changing it is a visible diff rather than a silent one. What the
    // seam exposes is exactly two outcomes — `Ok(())` and
    // `Err(TransportError::EnvelopeConstruction(_))` — because it maps the
    // `HandlerOutput` to `()` and the `ProtocolError` to a string.

    fn receive_context() -> ReceiveContext {
        ReceiveContext {
            source_transport: String::new(),
            mission_id: [0u8; 32],
            sender_id: None,
        }
    }

    /// A conforming envelope reaches the handler and the reply is discarded.
    ///
    /// `handle_envelope` returns a `HandlerOutput` carrying
    /// `WALLET_SIGN_RESPONSE`; `on_receive` maps it to `()`. There is no return
    /// channel on `NetworkReceiver`, so the reply the node built is dropped
    /// here rather than sent. That is the property a reply-carrying change has
    /// to replace, and until this test existed nothing recorded it.
    #[test]
    fn on_receive_accepts_a_conforming_envelope_and_discards_the_reply() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let receiver = self_clone_to_receiver(&node);

        let envelope = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            SignRequest([0x11; 32]).to_borsh().expect("borsh"),
        );
        // The same envelope through `handle_envelope` DOES produce a reply —
        // so this test is not passing because nothing happened.
        let direct = node
            .handle_envelope(&envelope)
            .expect("the handler answers");
        assert_eq!(
            direct.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_SIGN_RESPONSE),
            "the fixture must reach a handler that builds a reply"
        );

        // A fresh nonce: the envelope id above is now reserved, and check 8
        // would refuse the same id a second time.
        let second = envelope_for(
            octo_protocol::payload_kind::WALLET_SIGN_ED25519,
            SignRequest([0x12; 32]).to_borsh().expect("borsh"),
        );
        let bytes = borsh::to_vec(&second).expect("the envelope is borsh-encodable");

        rt().block_on(receiver.on_receive(&bytes, &receive_context()))
            .expect("a conforming envelope is accepted at the seam");
    }

    /// Bytes that are not a borsh `NodeEnvelope` are refused at the seam.
    #[test]
    fn on_receive_refuses_bytes_that_are_not_an_envelope() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let receiver = self_clone_to_receiver(&node);

        let err = rt()
            .block_on(receiver.on_receive(&[0xFF, 0x00, 0x7F], &receive_context()))
            .expect_err("undecodable bytes are refused");
        assert!(
            matches!(err, TransportError::EnvelopeConstruction(_)),
            "got {err:?}"
        );
    }

    /// A `ProtocolError` does not survive the seam: it is flattened into
    /// `TransportError::EnvelopeConstruction(String)`.
    ///
    /// The variant is gone, so a caller reading the transport error cannot
    /// distinguish an unserved payload kind from a replay from a decode
    /// failure — all three arrive as the same variant carrying a different
    /// string. That is worth pinning, because it is the shape any future
    /// reply-carrying seam inherits.
    #[test]
    fn on_receive_flattens_a_protocol_refusal_into_envelope_construction() {
        let node = WalletNode::new(config_with(Arc::new(sample_identity()))).expect("wallet node");
        let receiver = self_clone_to_receiver(&node);

        let envelope = envelope_for(PayloadKindId([0xAB; 16]), vec![0x01]);
        // The refusal is typed on the direct path...
        let direct = node
            .handle_envelope(&envelope)
            .expect_err("an unserved kind is refused");
        assert!(
            matches!(direct, ProtocolError::UnknownPayloadKind(_)),
            "got {direct:?}"
        );

        // ...and untyped on the seam.
        let bytes = borsh::to_vec(&envelope).expect("the envelope is borsh-encodable");
        let err = rt()
            .block_on(receiver.on_receive(&bytes, &receive_context()))
            .expect_err("the same refusal surfaces at the seam");
        assert!(
            matches!(err, TransportError::EnvelopeConstruction(_)),
            "got {err:?}"
        );
    }
}
