//! `ReputationAnchorNode` — the reputation-anchor specialized-node adapter
//! (RFC-0871 §Roles and Authorities, mission 0871c-reputation-anchor-node).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-ident`) and registers as a `NetworkReceiver` via the Layer D
//! transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871c-reputation-anchor-node (RFC-0871 Phase 3)
//!
//! `ReputationAnchorNode` advertises the Phase 3 MVP payload kind
//! `REPUTATION_ANCHOR_QUERY` (UUID
//! `0x0009:0004:0000:0000:0000:0000:0000:0001`). The handler validates a
//! canonical DID via `octo_ident::CanonicalCodec::parse(s, false)` and
//! then refuses: this node holds no RFC-0968 `ReputationRegistry`, so it
//! cannot report a score. A zero would be a claim about the subject.
//!
//! The full RFC-0968 / RFC-0955-R1 reputation surface
//! (`REPUTATION_QUERY`, `REPUTATION_UPDATE`, `REPUTATION_ANCHOR`)
//! lands in mission 0968a-reputation-anchoring follow-on once the
//! reputation registry substrate + anchoring substrate are production-ready.
//!
//! ## Replay + authorization
//!
//! All inbound envelopes route through `octo_protocol::ReferenceDispatcher`
//! and its **acceptance check set** (RFC-0875 Rule G5.9): the wire version,
//! the `from_did` shape, the TTL ceiling, the expiry, the served payload
//! kind, the recipient, the response-authorization presence, the
//! envelope-id replay window, the nonce window and the authorization
//! vector. An envelope that fails a check is refused **before** any
//! handler is selected or invoked. The dispatcher reference is injectable
//! so production code uses the node's own `ReferenceDispatcher` (node id,
//! served kinds, TTL ceiling + cache) and tests inject their own.

use std::sync::Arc;

use async_trait::async_trait;
use octo_protocol::dispatch::ReferenceDispatcher;
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::NodeEnvelope;
use octo_protocol::ProtocolError;
use octo_time::wall::SystemClock;
use octo_transport::receiver::{NetworkReceiver, ReceiveContext};
use octo_transport::sender::TransportError;
use octo_transport::NodeTransport;

use crate::handlers::{HandlerOutput, QueryAnchorHandler, QueryAnchorRequest};
use crate::is_reputation_payload_kind;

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

/// Reputation-anchor node configuration.
#[derive(Clone)]
pub struct ReputationAnchorNodeConfig {
    /// Network transport (RFC-0863 NodeTransport).
    pub transport: Arc<NodeTransport>,
    /// HSM-routed identity (mission 0959-placeholder-identity-binding).
    ///
    /// **The receiver role requires an identity.** A node with no identity
    /// has no node id, and a receiver with no node id refuses **every**
    /// inbound envelope with `ProtocolError::InvalidRecipient` (RFC-0875
    /// Rule G5.12). That rule requires the misconfiguration to be reported
    /// **at construction**, so `ReputationAnchorNode::new` refuses with
    /// `ReputationAnchorNodeError::MissingIdentity` and no such node is
    /// ever installed on a receiver path. The slot stays optional at the
    /// type level so that a deployment configured without one is told, at
    /// construction, that the configuration is not usable.
    pub identity: Option<Arc<octo_wallet::identity::IdentityKey>>,
    /// Mesh network this node belongs to. The all-zero id is not a valid
    /// network identifier — it means "unset".
    pub network_id: octo_protocol::node::NetworkId,
    /// Shared secret for the mesh HMAC key.
    ///
    /// The announce HMAC key is derived from this secret with
    /// HKDF-Expand, bound to the network id (RFC-0871 §Wallet Node
    /// Lifecycle). It is a secret because the announce is the message the
    /// mesh trusts to describe its members.
    pub network_secret: [u8; 32],
}

/// Opaque handle returned by `ReputationAnchorNode::start()`.
#[derive(Clone, Debug)]
pub struct ReputationAnchorNodeHandle {
    pub(crate) _private: (),
}

/// Reputation-anchor node errors.
#[derive(Debug, thiserror::Error)]
pub enum ReputationAnchorNodeError {
    /// `start()` called when transport is already registered.
    #[error("already started")]
    AlreadyStarted,

    /// The identity is absent, or its key is not 32 bytes, so the receiver
    /// role has no node id to install on its dispatcher (RFC-0875 Rule
    /// G5.12). The misconfiguration is reported **here**, at construction,
    /// rather than surfacing later as a refusal of every inbound envelope.
    #[error("the receiver role requires an identity (RFC-0875 Rule G5.12)")]
    MissingIdentity,
    /// The injected dispatcher does not carry this node's own node id
    /// (RFC-0875 Rule G5.12, second paragraph: the receiver path's
    /// dispatcher MUST carry that node's own node id).
    #[error(
        "the injected dispatcher does not carry this node's own node id (RFC-0875 Rule G5.12)"
    )]
    DispatcherNodeIdMismatch,
    /// The node's announce could not be built or broadcast.
    #[error("announce failed: {0}")]
    AnnounceFailed(String),
    /// `start()` called when payload-kind service is misconfigured.
    #[error("payload kind {0:?} not a reputation-anchor payload kind")]
    UnknownPayloadKind(PayloadKindId),
}

/// The TTL ceiling the anchor's receiver path installs (RFC-0875 Rule G5.12).
///
/// The substrate's default (one hour); the anchor's own senders use a 60 s
/// TTL, so the ceiling admits every envelope the anchor itself produces. No
/// config field exposes a ceiling today.
pub const MAX_TTL_SECS: u64 = 3600;

/// The node id the receiver role requires.
///
/// RFC-0875 Rule G5.12: the receiver path's dispatcher carries this node's
/// own node id, and a node MUST NOT install a dispatcher whose `node_id` is
/// `None`. The node id is the 32-byte public key, so an absent identity —
/// or one whose key is any other length — leaves the receiver role without
/// one. That is a misconfiguration, and it is reported at construction.
fn required_node_id(
    config: &ReputationAnchorNodeConfig,
) -> Result<[u8; 32], ReputationAnchorNodeError> {
    config
        .identity
        .as_ref()
        .and_then(|i| i.public_key_bytes_array())
        .ok_or(ReputationAnchorNodeError::MissingIdentity)
}

/// The node's dispatcher: its own served kinds, its own node id.
///
/// RFC-0872 Rule G5.6: the node serves its request kinds *and* the matching
/// response kinds, because a response kind the receiver does not serve is
/// undeliverable. RFC-0872 Rule G5.1: when the node has an identity, the
/// dispatcher knows its node id, so an envelope addressed to another node is
/// rejected instead of routed.
///
/// RFC-0875 Rule G5.12: the receiver path's dispatcher carries (i) this
/// node's own node id, (ii) this node's own served kinds, in a list that is
/// **not empty** — an empty list is permissive in the substrate, and the
/// served-kind check would then be vacuous — and (iii) the node's TTL
/// ceiling. The config is built as a literal rather than through
/// `DispatcherConfig::permissive()`, which is a test-only helper.
fn dispatcher_for(node_id: [u8; 32]) -> ReferenceDispatcher {
    let dispatcher_config = octo_protocol::dispatch::DispatcherConfig {
        max_ttl_secs: MAX_TTL_SECS,
        served_kinds: octo_protocol::payload_kind::served_kinds_with_responses(
            crate::REPUTATION_PAYLOAD_KINDS,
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

/// Reputation-anchor specialized-node adapter.
pub struct ReputationAnchorNode {
    config: ReputationAnchorNodeConfig,
    dispatcher: ReferenceDispatcher,
    /// This node's own node id (RFC-0875 Rule G5.12).
    node_id: [u8; 32],
    started: std::sync::atomic::AtomicBool,
}

impl ReputationAnchorNode {
    /// Construct a new `ReputationAnchorNode`.
    ///
    /// # Errors
    /// Returns [`ReputationAnchorNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes. RFC-0875 Rule
    /// G5.12 requires the receiver role to have a node id, and requires the
    /// misconfiguration to be reported at construction rather than as a
    /// later refusal of every inbound envelope.
    pub fn new(config: ReputationAnchorNodeConfig) -> Result<Self, ReputationAnchorNodeError> {
        let node_id = required_node_id(&config)?;
        let dispatcher = dispatcher_for(node_id);
        Ok(Self {
            config,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Construct a new `ReputationAnchorNode` with a custom dispatcher.
    ///
    /// # Errors
    /// Returns [`ReputationAnchorNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes, and
    /// [`ReputationAnchorNodeError::DispatcherNodeIdMismatch`] when the injected dispatcher does
    /// not carry this node's own node id. RFC-0875 Rule G5.12 makes the
    /// receiver path's dispatcher the node's own, so an injected dispatcher
    /// is admitted only when it agrees.
    pub fn with_dispatcher(
        config: ReputationAnchorNodeConfig,
        dispatcher: ReferenceDispatcher,
    ) -> Result<Self, ReputationAnchorNodeError> {
        let node_id = required_node_id(&config)?;
        if dispatcher.config().node_id != Some(node_id) {
            return Err(ReputationAnchorNodeError::DispatcherNodeIdMismatch);
        }
        Ok(Self {
            config,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Register the node as a `NetworkReceiver` on the underlying transport.
    ///
    /// After `start()`, the transport routes any incoming borsh-encoded
    /// `NodeEnvelope` whose `payload_kind` is a `REPUTATION_*` kind to
    /// this node's `on_receive` method.
    ///
    /// # Errors
    /// Returns `ReputationAnchorNodeError::AlreadyStarted` if already
    /// registered. Returns `ReputationAnchorNodeError::UnknownPayloadKind`
    /// for any payload kind in the reputation-anchor namespace that the
    /// dispatcher doesn't serve.
    pub async fn start(&self) -> Result<ReputationAnchorNodeHandle, ReputationAnchorNodeError> {
        if self.started.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(ReputationAnchorNodeError::AlreadyStarted);
        }
        for kind in crate::REPUTATION_PAYLOAD_KINDS {
            if !is_reputation_payload_kind(kind) {
                return Err(ReputationAnchorNodeError::UnknownPayloadKind(*kind));
            }
        }
        self.config
            .transport
            .register_receiver(self_clone_to_receiver(self));
        // Announce the node so routers can discover it. The announce used
        // to be dead code — nothing ever called it — so a reputation
        // anchor was never visible to the mesh.
        self.broadcast_announce()
            .await
            .map_err(|e| ReputationAnchorNodeError::AnnounceFailed(e.to_string()))?;
        Ok(ReputationAnchorNodeHandle { _private: () })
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
    ///
    /// **Authorization kind.** Before the handler is selected, an envelope
    /// whose authorization vector carries no `Signature` is refused: this
    /// node links no RFC-0957 or RFC-0958 verifier, so it cannot
    /// authenticate a `Capability`, `Proof` or `ThresholdSignature`
    /// authorization.
    /// 2. `payload_kind` UUID lookup → handler map.
    /// 3. Handler returns `HandlerOutput` (response envelope payload).
    pub fn handle_envelope(&self, envelope: &NodeEnvelope) -> Result<HandlerOutput, ProtocolError> {
        // 1. The acceptance check set (RFC-0875 Rule G5.9).
        self.dispatcher.admit(envelope)?;

        // 1b. The authorization kind this node can actually authenticate.
        //
        // `verify_all` accepts `Capability`, `Proof` and `ThresholdSignature`
        // on **presence alone** (RFC-0871 §Adversary Analysis A2), and
        // `verify_authorization` refuses only the **empty** vector. So an
        // envelope whose authorization vector carries no `Signature` reaches
        // this boundary unauthenticated — and `handle_payload` would then
        // answer it, building a signed response addressed to the node id
        // recovered from the request's unauthenticated `from_did`. A stranger
        // could therefore direct a signed reply at a node of its choosing.
        //
        // This node links no RFC-0957 or RFC-0958 verifier, so it cannot
        // authenticate such an authorization and MUST NOT apply the effect
        // (RFC-0875 Rule G5.10). Refusing is the conforming outcome. An
        // envelope carrying at least one `Signature` is authenticated by
        // check 10 and proceeds.
        if !envelope.authorization.iter().any(|auth| {
            matches!(
                auth,
                octo_protocol::authorization::Authorization::Signature { .. }
            )
        }) {
            return Err(ProtocolError::AuthorizationFailed(
                "envelope carries no Signature authorization: this node links no RFC-0957 or \
                 RFC-0958 verifier, so it cannot authenticate a Capability, Proof or \
                 ThresholdSignature authorization, and RFC-0875 Rule G5.10 forbids applying the \
                 envelope's effect on the strength of such an authorization alone"
                    .to_owned(),
            ));
        }

        // 2. Dispatch by payload kind
        match envelope.payload_kind {
            k if k == octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY => {
                let req = QueryAnchorRequest::from_borsh(&envelope.payload)?;
                QueryAnchorHandler::new().handle(&req)
            }
            _ => Err(ProtocolError::AuthorizationFailed(format!(
                "unsupported payload kind: {:?}",
                envelope.payload_kind
            ))),
        }
    }

    /// Broadcast a `REPUTATION_ANCHOR_QUERY` announce to the network via
    /// the transport's broadcast channel.
    ///
    /// Phase 3 MVP: announce is a stub borsh-encoded envelope that lists
    /// the served `REPUTATION_*` payload kinds. The full
    /// `RouterAnnouncePayload` extension shape (per RFC-0871
    /// §Roles and Authorities) lands in mission 0870-b follow-on or a
    /// dedicated reputation-announce mission.
    ///
    /// # Identity is mandatory (RFC-0009 §Identity)
    ///
    /// This node announces under a DID derived from its signing key, so
    /// [`ReputationAnchorNodeConfig::identity`] is **required**. The node
    /// fails closed without one.
    ///
    /// It previously substituted `pk = [0u8; 32]` and minted a DID from
    /// that. Because [`CanonicalCodec::mint`] is a pure function of its
    /// pubkey input, **every unconfigured anchor announced the identical
    /// DID** — a collision in the identifier space rather than an
    /// anonymous-but-distinct identity. Two anchors could not be told
    /// apart, and neither could be attributed.
    ///
    /// The zero-key fallback is therefore removed rather than defaulted.
    /// Binding a real identity (full registry-backed identity) lands in
    /// mission 0968a-reputation-anchoring; until then an operator must
    /// supply a key, and an unconfigured node refuses to announce.
    ///
    /// # Errors
    /// [`TransportError::GovernanceViolation`] when no identity is bound.
    pub async fn broadcast_announce(&self) -> Result<usize, TransportError> {
        // Mission 0871e-phase5c: emit canonical RouterAnnouncePayload
        // (replaces the Phase 3 MVP
        // `CIPHEROCTO_REPUTATION_ANCHOR_ANNOUNCE_V1:1_payload_kind`
        // stub bytes).
        // Mission 0959-placeholder-identity-binding: when `identity`
        // is present, derive real `RouterNodeId`.
        // Mission 0871-phase5-router-dispatch-wiring: use the shared
        // `RouterAnnounceBuilder` (single source of truth).
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        use octo_protocol::payload_kind::REPUTATION_ANNOUNCE;

        // Fail closed: no identity ⇒ no announce. See the doc comment for
        // why the zero-key DID was worse than an anonymous announce.
        let identity = self.config.identity.as_ref().ok_or_else(|| {
            TransportError::GovernanceViolation(
                "reputation-anchor announce requires a bound identity; refusing to mint a \
                 zero-key DID (see RFC-0009 §Identity)"
                    .to_string(),
            )
        })?;
        // The node id encodes a fixed 32-byte slot on the wire. Refused
        // for any other length rather than truncated.
        let pk = identity.public_key_bytes_array().ok_or_else(|| {
            TransportError::EnvelopeConstruction(
                "this identity's key is not 32 bytes and cannot be announced as a node id"
                    .to_owned(),
            )
        })?;
        let network_key = derive_network_key(&self.config.network_secret, &self.config.network_id)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let announce = NodeAnnounceBuilder::new(NodeId(pk), self.config.network_id)
            .served_payload_kinds(crate::REPUTATION_PAYLOAD_KINDS.to_vec())
            .build(&network_key);
        // `from_did` carries the raw public key, not the RFC-0010 hash
        // form: the signature verifier reconstructs the verifying key
        // from exactly these 32 bytes.
        let node_wire =
            octo_protocol::WireDid::new(format!("did:octo:z{}", bs58::encode(pk).into_string()));
        let bytes = octo_protocol::build_announce_envelope(
            &node_wire,
            &node_wire,
            REPUTATION_ANNOUNCE,
            &announce,
            ANNOUNCE_TTL_SECS,
            |preimage| {
                identity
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

    /// Borrow the transport.
    #[must_use]
    pub fn transport(&self) -> &Arc<NodeTransport> {
        &self.config.transport
    }
}

/// Helper: `ReputationAnchorNode` -> `Arc<dyn NetworkReceiver>`.
///
/// `ReputationAnchorNode` itself is not `NetworkReceiver`-shaped (it's a
/// plain struct). This wrapper implements the trait and delegates to
/// `ReputationAnchorNode::handle_envelope`.
struct ReputationAnchorNodeReceiver {
    node: Arc<ReputationAnchorNode>,
}

#[async_trait]
impl NetworkReceiver for ReputationAnchorNodeReceiver {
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
        "reputation-anchor-node"
    }
}

fn self_clone_to_receiver(node: &ReputationAnchorNode) -> Arc<dyn NetworkReceiver> {
    // Wrap in Arc — `ReputationAnchorNode` is not Clone, so we move the
    // configuration into a new Arc<ReputationAnchorNode> for the receiver.
    //
    // The receiver installs the **node's own dispatcher** (RFC-0875 Rule
    // G5.12, second paragraph): its own node id, its own served kinds and
    // its TTL ceiling. The permissive dispatcher it used to install carries
    // no node id, and a receiver with no node id refuses every inbound
    // envelope.
    let arc = Arc::new(ReputationAnchorNode {
        config: node.config.clone(),
        dispatcher: dispatcher_for(node.node_id),
        node_id: node.node_id,
        started: std::sync::atomic::AtomicBool::new(true),
    });
    Arc::new(ReputationAnchorNodeReceiver { node: arc })
}

/// RFC-0872: the reputation anchor node as a `SpecializedNode`.
///
/// The three identity forms are exposed separately, each bound to the field
/// it travels in (RFC-0872 Rule G1.3): the node id is the key, the
/// signature-form DID is what the envelope carries, and the canonical DID
/// is the operator-facing name. A node with no configured identity has no
/// node id and no DIDs — it cannot announce and cannot answer, which is the
/// fail-closed outcome.
#[async_trait]
impl octo_protocol::node::SpecializedNode for ReputationAnchorNode {
    fn node_id(&self) -> Option<octo_protocol::node::NodeId> {
        Some(octo_protocol::node::NodeId(self.node_id))
    }

    fn signature_did(&self) -> Option<octo_protocol::WireDid> {
        self.config
            .identity
            .as_ref()
            .and_then(|i| i.public_key_bytes_array())
            .map(|pk| octo_protocol::node::signature_did_from_key(&pk))
    }

    fn canonical_did(&self) -> Option<octo_protocol::WireDid> {
        self.config
            .identity
            .as_ref()
            .and_then(|i| i.public_key_bytes_array())
            .map(|pk| octo_protocol::node::canonical_did_from_key(&pk))
    }

    fn served_payload_kinds(&self) -> &[octo_protocol::PayloadKindId] {
        crate::REPUTATION_PAYLOAD_KINDS
    }

    fn announce(
        &self,
    ) -> Result<octo_protocol::node::RouterAnnouncePayload, octo_protocol::ProtocolError> {
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        let pk = self
            .config
            .identity
            .as_ref()
            .and_then(|i| i.public_key_bytes_array())
            .ok_or_else(|| {
                octo_protocol::ProtocolError::AuthorizationFailed(
                    "this identity's key is not 32 bytes and cannot be announced as a node id"
                        .to_owned(),
                )
            })?;
        let network_key = derive_network_key(&self.config.network_secret, &self.config.network_id)?;
        Ok(NodeAnnounceBuilder::new(NodeId(pk), self.config.network_id)
            .served_payload_kinds(crate::REPUTATION_PAYLOAD_KINDS.to_vec())
            .build(&network_key))
    }

    async fn handle_payload(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        _payload: &[u8],
    ) -> Result<octo_protocol::NodeEnvelope, octo_protocol::ProtocolError> {
        use octo_protocol::node::build_response_envelope;

        let output = self.handle_envelope(envelope)?;
        let body = output.response_payload.ok_or_else(|| {
            octo_protocol::ProtocolError::AuthorizationFailed(
                "handler produced no response body".to_owned(),
            )
        })?;
        // RFC-0872 A6: the response carries the pairing's response kind, not
        // the request's kind.
        let response_kind = octo_protocol::payload_kind::response_kind_for(&envelope.payload_kind)
            .ok_or(octo_protocol::ProtocolError::UnknownPayloadKind(
                envelope.payload_kind.0,
            ))?;
        let node_id = self.node_id().ok_or_else(|| {
            octo_protocol::ProtocolError::AuthorizationFailed(
                "this node has no node id and cannot answer".to_owned(),
            )
        })?;
        let identity = self
            .config
            .identity
            .as_ref()
            .ok_or_else(|| {
                octo_protocol::ProtocolError::AuthorizationFailed(
                    "this node has no identity and cannot sign a response".to_owned(),
                )
            })?
            .clone();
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
                    .map_err(|e| octo_protocol::ProtocolError::AuthorizationFailed(e.to_string()))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_ident::{CanonicalCodec, DidCodec};
    use octo_protocol::envelope::VERSION_TAG_V2;
    use octo_protocol::recipient::RecipientRef;

    /// An identity in the `Active` state, so it can actually sign the
    /// announce envelope. `IdentityKey::generate()` alone leaves the key
    /// `Designated`, and signing fails closed in that state.
    ///
    /// A fixed seed, so the fixture's node id — and therefore the DID the
    /// fixtures carry — is the same on every run. Check 2 of the acceptance
    /// check set refuses a `from_did` whose payload is not 43-44 base58
    /// characters, and a generated key makes that a lottery.
    fn active_identity() -> Arc<octo_wallet::identity::IdentityKey> {
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut id = octo_wallet::identity::IdentityKey::from_seed(seed);
        id.activate(1_700_000_000).expect("designated to active");
        Arc::new(id)
    }

    /// The fixture identity's node id — the fixture's recipient (RFC-0875's
    /// fixture contract: a fixture is addressed `Direct` of the node's node
    /// id).
    fn fixture_node_id() -> [u8; 32] {
        active_identity()
            .public_key_bytes_array()
            .expect("32-byte key")
    }

    /// The fixture identity's **signature-form** DID — the `from_did` of a
    /// fixture envelope (RFC-0872 §Data Structures binds `from_did` to the
    /// signature form).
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
    fn authorize(envelope: &mut NodeEnvelope, identity: &octo_wallet::identity::IdentityKey) {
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

    /// A conforming fixture envelope (RFC-0875's fixture contract):
    /// addressed to the node's own node id, live expiry, and a signature
    /// authorization under the fixture key.
    fn conforming_envelope(kind: octo_protocol::PayloadKindId, payload: Vec<u8>) -> NodeEnvelope {
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            kind,
            payload,
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &active_identity());
        envelope
    }

    /// A node with an identity, so the node under test has a node id.
    fn anchored_config() -> ReputationAnchorNodeConfig {
        ReputationAnchorNodeConfig {
            transport: test_transport(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        }
    }

    fn test_transport() -> Arc<NodeTransport> {
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        Arc::new(NodeTransport::new(senders))
    }

    /// Envelope-level coverage for `REPUTATION_ANCHOR_QUERY`.
    ///
    /// Added because the routing guard found this node dispatched a kind with
    /// no envelope test at all — the handler was tested by direct call, so the
    /// node's routing was untested.
    fn did_for(pk: &[u8; 32]) -> String {
        <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(pk),
        )
        .expect("wire form")
        .as_str()
        .to_owned()
    }

    #[test]
    fn envelope_anchor_query_is_refused_rather_than_scored_zero() {
        // The node under test is configured with an identity, so it has a
        // node id and the fixture is addressed to it (RFC-0875's fixture
        // contract). Without one the node would refuse every inbound
        // envelope at the recipient check and this refusal would prove
        // nothing about the handler.
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let pk = [0x61u8; 32];
        let req = QueryAnchorRequest(did_for(&pk));
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            req.to_borsh().expect("borsh"),
        );

        let err = node
            .handle_envelope(&envelope)
            .expect_err("no registry, so no score");
        // The unsupported-kind arm also returns `AuthorizationFailed`, so the
        // variant alone would pass even if this kind were not routed at all.
        // Pin the cause, or the test is measuring the wrong thing.
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("ReputationRegistry"),
            "the refusal must name the missing registry, got: {message}"
        );
    }

    #[test]
    fn reputation_anchor_node_constructs_and_starts() {
        let transport = test_transport();
        let cfg = ReputationAnchorNodeConfig {
            transport,
            // `start()` announces the node, and the announce fails closed
            // without a bound identity — so a started anchor has one.
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = ReputationAnchorNode::new(cfg).expect("node");
        let handle = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(node.start())
            .expect("start should succeed");
        let _ = handle;
    }

    #[test]
    fn reputation_anchor_node_rejects_double_start() {
        let transport = test_transport();
        let cfg = ReputationAnchorNodeConfig {
            transport,
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = ReputationAnchorNode::new(cfg).expect("node");
        let rt = || {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .expect("runtime")
        };
        let _ = rt().block_on(node.start());
        let err = rt().block_on(node.start()).unwrap_err();
        assert!(matches!(err, ReputationAnchorNodeError::AlreadyStarted));
    }

    #[test]
    fn handle_envelope_rejects_unsupported_payload_kind() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        // Build a payload with an unknown payload kind (use a random 16-byte UUID).
        let unknown_kind = PayloadKindId([0xAB; 16]);
        // A conforming fixture (RFC-0875): the kind is the only thing wrong
        // with it, so the refusal is the served-kind check and nothing else.
        let envelope = conforming_envelope(unknown_kind, vec![0x01]);
        let err = node.handle_envelope(&envelope).unwrap_err();
        // Check 5 precedes check 10, so the refusal is the served-kind
        // refusal — not the authorization refusal the node used to return.
        assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
    }

    // ---- D1-A: identity binding (zero-key DID elimination) ----

    #[tokio::test]
    async fn construction_refuses_an_anchor_without_an_identity() {
        // The announce is signed with the anchor's own key, and the receiver
        // role needs a node id (RFC-0875 Rule G5.12). A node configured
        // without an identity has neither, and Rule G5.12 requires the
        // misconfiguration to be **reported at construction**. The announce
        // path keeps its own fail-closed gate as defence in depth, but the
        // constructor refuses first.
        let transport = test_transport();
        let err = match ReputationAnchorNode::new(ReputationAnchorNodeConfig {
            transport,
            identity: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        }) {
            Ok(_) => panic!("a node without an identity must not construct"),
            Err(e) => e,
        };
        assert!(
            matches!(err, ReputationAnchorNodeError::MissingIdentity),
            "the construction failure must name the missing identity, got {err:?}"
        );
    }

    #[tokio::test]
    async fn announce_proceeds_with_bound_identity() {
        let transport = test_transport();
        // The test transport has zero senders, so `broadcast` returns
        // Ok(0) — it succeeds having delivered to nobody. Reaching `Ok`
        // proves the identity gate let the call through. Paired with
        // `announce_fails_closed_without_identity`, this pins the gate in
        // both directions: it is a real condition, not a blanket failure.
        let identity = active_identity();
        let node = ReputationAnchorNode::new(ReputationAnchorNodeConfig {
            transport,
            identity: Some(identity),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        })
        .expect("node");

        assert_eq!(
            node.broadcast_announce()
                .await
                .expect("bound identity must proceed"),
            0
        );
    }

    #[test]
    fn zero_key_mint_is_colliding_which_is_why_it_is_refused() {
        // Pins the property that made the zero-key DID dangerous:
        // `CanonicalCodec::mint` is a pure function of the pubkey, so the
        // former fallback produced the SAME DID for every unconfigured
        // anchor. If this ever stops holding, the rationale for failing
        // closed needs re-examination.
        let a = CanonicalCodec::mint(&[0u8; 32]);
        let b = CanonicalCodec::mint(&[0u8; 32]);
        assert_eq!(a, b, "mint must be deterministic — this is the collision");

        // Two distinct real keys must NOT collide.
        let k1 = octo_wallet::identity::IdentityKey::generate().expect("k1");
        let k2 = octo_wallet::identity::IdentityKey::generate().expect("k2");
        assert_ne!(
            CanonicalCodec::mint(
                &k1.public_key_bytes_array()
                    .expect("a generated ed25519 key is 32 bytes")
            ),
            CanonicalCodec::mint(
                &k2.public_key_bytes_array()
                    .expect("a generated ed25519 key is 32 bytes")
            ),
            "distinct identities must mint distinct DIDs"
        );
    }

    // ---- RFC-0875: the refusals the node's envelope path now makes ----
    //
    // Before the acceptance check set ran, none of these four was possible:
    // the node verified the authorization and nothing else, so an expired,
    // misaddressed, unserved or replayed envelope reached its handler.

    /// An expired envelope is refused as expired (check 4).
    #[test]
    fn handle_envelope_refuses_an_expired_envelope() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            QueryAnchorRequest(did_for(&[0x61u8; 32]))
                .to_borsh()
                .expect("borsh"),
            vec![],
            next_nonce(),
            0, // expired: the epoch is in the past
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &active_identity());
        let err = node.handle_envelope(&envelope).expect_err("expired");
        assert!(matches!(err, ProtocolError::Expired { .. }), "got {err:?}");
    }

    /// An envelope addressed to another node is refused as misaddressed
    /// (check 6).
    #[test]
    fn handle_envelope_refuses_a_misaddressed_envelope() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct([0xEE; 32]),
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            QueryAnchorRequest(did_for(&[0x61u8; 32]))
                .to_borsh()
                .expect("borsh"),
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &active_identity());
        let err = node.handle_envelope(&envelope).expect_err("misaddressed");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// A payload kind the node does not serve is refused (check 5).
    #[test]
    fn handle_envelope_refuses_an_unserved_payload_kind() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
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
        .unwrap();
        authorize(&mut envelope, &active_identity());
        let err = node.handle_envelope(&envelope).expect_err("unserved kind");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// The same envelope delivered twice is refused the second time
    /// (check 8). The first delivery is refused by the handler — there is no
    /// RFC-0875 Rule G5.10, enforced at this node's consuming-handler
    /// boundary.
    ///
    /// An envelope whose authorization vector carries no `Signature` passes
    /// the acceptance check set — `verify_all` accepts `Capability` and
    /// `Proof` on presence alone — and `handle_payload` would then answer it,
    /// building a signed response addressed to the node id recovered from the
    /// request's unauthenticated `from_did`. This node links no RFC-0957 or
    /// RFC-0958 verifier, so it must refuse rather than apply the effect on
    /// an unverified authorization.
    #[test]
    fn a_capability_only_envelope_is_refused_before_any_effect() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let mut envelope = conforming_envelope(
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            vec![0x01, 0x02, 0x03],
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

    /// reputation registry yet — but the admission step already reserved the
    /// envelope id, so the replay is caught before the handler runs again.
    #[test]
    fn handle_envelope_refuses_a_replayed_envelope_id() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            QueryAnchorRequest(did_for(&[0x61u8; 32]))
                .to_borsh()
                .expect("borsh"),
        );
        node.handle_envelope(&envelope)
            .expect_err("no registry, so the handler refuses");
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
    // actually calls — had no test in this crate. A change to it would have
    // landed with no signal at all.
    //
    // These are characterization tests: they pin what the seam does **today**,
    // so that changing it is a visible diff rather than a silent one. What the
    // seam exposes is exactly two outcomes — `Ok(())` and
    // `Err(TransportError::EnvelopeConstruction(_))` — because it maps the
    // `HandlerOutput` to `()` and the `ProtocolError` to a string.
    //
    // **The accept arm is deliberately absent here, and that is a finding
    // rather than an omission.** Every fixture in this crate configures a node
    // with no `ReputationRegistry`, so no envelope in this module reaches a
    // handler that returns `Ok` — `REPUTATION_ANCHOR_QUERY` is refused by the
    // handler for want of one. There is therefore no existing fixture with
    // which to characterize the discard of a reply at this node's seam, and
    // building one is a change to this crate's fixtures rather than a test of
    // the seam. Wallet and capability-issuer both carry the accept arm; this
    // crate does not, and a reader should not assume the three are equivalent.

    fn receive_context() -> ReceiveContext {
        ReceiveContext {
            source_transport: String::new(),
            mission_id: [0u8; 32],
            sender_id: None,
        }
    }

    /// Bytes that are not a borsh `NodeEnvelope` are refused at the seam.
    #[tokio::test]
    async fn on_receive_refuses_bytes_that_are_not_an_envelope() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let receiver = self_clone_to_receiver(&node);

        let err = receiver
            .on_receive(&[0xFF, 0x00, 0x7F], &receive_context())
            .await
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
    #[tokio::test]
    async fn on_receive_flattens_a_protocol_refusal_into_envelope_construction() {
        let node = ReputationAnchorNode::new(anchored_config()).expect("node");
        let receiver = self_clone_to_receiver(&node);

        let envelope = conforming_envelope(PayloadKindId([0xAB; 16]), vec![0x01]);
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
        let err = receiver
            .on_receive(&bytes, &receive_context())
            .await
            .expect_err("the same refusal surfaces at the seam");
        assert!(
            matches!(err, TransportError::EnvelopeConstruction(_)),
            "got {err:?}"
        );
    }
}
