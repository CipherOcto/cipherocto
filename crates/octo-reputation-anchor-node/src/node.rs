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
//! returns a stub `(anchor_score = 0, attestation_count = 0)` response.
//!
//! The full RFC-0968 / RFC-0955-R1 reputation surface
//! (`REPUTATION_QUERY`, `REPUTATION_UPDATE`, `REPUTATION_ANCHOR`)
//! lands in mission 0968a-reputation-anchoring follow-on once the
//! reputation registry substrate + anchoring substrate are production-ready.
//!
//! ## Replay + authorization
//!
//! All inbound envelopes route through `octo_protocol::EnvelopeDispatcher`
//! for envelope_id dedup + expiry check + signature verification. The
//! dispatcher reference is injectable so production code uses a
//! `ReferenceDispatcher` (full verification + cache) and tests use the
//! default dispatcher (in-memory cache + system clock).

use std::sync::Arc;

use async_trait::async_trait;
use octo_protocol::dispatch::ReferenceDispatcher;
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::NodeEnvelope;
use octo_protocol::ProtocolError;
use octo_protocol::SystemClock;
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
    /// The node's announce could not be built or broadcast.
    #[error("announce failed: {0}")]
    AnnounceFailed(String),
    /// `start()` called when payload-kind service is misconfigured.
    #[error("payload kind {0:?} not a reputation-anchor payload kind")]
    UnknownPayloadKind(PayloadKindId),
}

/// The node's dispatcher: its own served kinds, its own node id.
///
/// RFC-0872 Rule G5.6: the node serves its request kinds *and* the matching
/// response kinds, because a response kind the receiver does not serve is
/// undeliverable. RFC-0872 Rule G5.1: when the node has an identity, the
/// dispatcher knows its node id, so an envelope addressed to another node is
/// rejected instead of routed.
fn dispatcher_for(config: &ReputationAnchorNodeConfig) -> ReferenceDispatcher {
    let mut dispatcher_config = octo_protocol::dispatch::DispatcherConfig::permissive()
        .with_served_kinds(octo_protocol::payload_kind::served_kinds_with_responses(
            crate::REPUTATION_PAYLOAD_KINDS,
        ));
    if let Some(pk) = config
        .identity
        .as_ref()
        .and_then(|i| i.public_key_bytes_array())
    {
        dispatcher_config = dispatcher_config.with_node_id(pk);
    }
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        dispatcher_config,
    )
}

/// Wall-clock + cache-backed dispatcher construction helper.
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
    started: std::sync::atomic::AtomicBool,
}

impl ReputationAnchorNode {
    /// Construct a new `ReputationAnchorNode`.
    #[must_use]
    pub fn new(config: ReputationAnchorNodeConfig) -> Self {
        let dispatcher = dispatcher_for(&config);
        Self {
            config,
            dispatcher,
            started: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Construct a new `ReputationAnchorNode` with a custom dispatcher.
    #[must_use]
    pub fn with_dispatcher(
        config: ReputationAnchorNodeConfig,
        dispatcher: ReferenceDispatcher,
    ) -> Self {
        Self {
            config,
            dispatcher,
            started: std::sync::atomic::AtomicBool::new(false),
        }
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
    /// 1. `EnvelopeDispatcher` — envelope_id dedup + expiry + signature
    ///    verification (RFC-0871 §Adversary Analysis A6).
    /// 2. `payload_kind` UUID lookup → handler map.
    /// 3. Handler returns `HandlerOutput` (response envelope payload).
    pub fn handle_envelope(&self, envelope: &NodeEnvelope) -> Result<HandlerOutput, ProtocolError> {
        // 1. Verify envelope (replay defense + signature)
        self.dispatcher.verify_all(envelope)?;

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
    let arc = Arc::new(ReputationAnchorNode {
        config: node.config.clone(),
        dispatcher: default_dispatcher(),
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
        self.config
            .identity
            .as_ref()
            .and_then(|i| i.public_key_bytes_array())
            .map(octo_protocol::node::NodeId)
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
        let response_kind =
            octo_protocol::payload_kind::response_kind_for(&envelope.payload_kind)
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
            &octo_protocol::time::SystemClock,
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
    fn active_identity() -> Arc<octo_wallet::identity::IdentityKey> {
        let mut id = octo_wallet::identity::IdentityKey::generate().expect("generate");
        id.activate(1_700_000_000).expect("designated to active");
        Arc::new(id)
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
        let node = ReputationAnchorNode::new(ReputationAnchorNodeConfig {
            transport: test_transport(),
            identity: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        });
        let pk = [0x61u8; 32];
        let req = QueryAnchorRequest(did_for(&pk));
        let envelope = NodeEnvelope::build(
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
                &octo_ident::CanonicalCodec::mint(&[0x62u8; 32]),
            )
            .expect("wire form"),
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY,
            req.to_borsh().expect("borsh"),
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .expect("envelope");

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
        let node = ReputationAnchorNode::new(cfg);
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
        let node = ReputationAnchorNode::new(cfg);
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
        let transport = test_transport();
        let cfg = ReputationAnchorNodeConfig {
            transport,
            identity: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        };
        let node = ReputationAnchorNode::new(cfg);
        // Build a payload with an unknown payload kind (use a random 16-byte UUID).
        let unknown_kind = PayloadKindId([0xAB; 16]);
        let placeholder_pk = [0u8; 32];
        let placeholder_did = CanonicalCodec::mint(&placeholder_pk);
        let placeholder_wire =
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(&placeholder_did)
                .unwrap();
        let envelope = NodeEnvelope::build(
            placeholder_wire,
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

    // ---- D1-A: identity binding (zero-key DID elimination) ----

    #[tokio::test]
    async fn announce_fails_closed_without_identity() {
        let transport = test_transport();
        let node = ReputationAnchorNode::new(ReputationAnchorNodeConfig {
            transport,
            identity: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        });

        let err = node
            .broadcast_announce()
            .await
            .expect_err("announce must fail closed without a bound identity");

        match err {
            TransportError::GovernanceViolation(msg) => {
                assert!(
                    msg.contains("bound identity"),
                    "error should name the missing identity, got: {msg}"
                );
            }
            other => panic!("expected GovernanceViolation, got {other:?}"),
        }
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
        });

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
}
