//! `CapabilityIssuerNode` — the capability-issuer specialized-node
//! adapter (RFC-0871 §Roles and Authorities, mission
//! 0871d-capability-issuer-node).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-wallet`, `octo-ident`) + Layer 4 (`octo-cap-macaroon`) and
//! registers as a `NetworkReceiver` via the Layer D transport
//! (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871d-capability-issuer-node (RFC-0871 Phase 3)
//!
//! `CapabilityIssuerNode` advertises two Phase 3 MVP payload kinds
//! from the RFC-0871 `CAPABILITY_*` namespace (sub-namespace `0x0005`):
//! `CAPABILITY_ISSUE` + `CAPABILITY_REVOKE`. Each request envelope is
//! dispatched via `EnvelopeDispatcher` (replay defense + signature
//! verification) then routed to the appropriate handler
//! (`issue`, `revoke`).
//!
//! ## Phase 3 MVP scope
//!
//! The node accepts the Phase 3 MVP handler set; the macaroon substrate
//! (`CapabilityToken::mint` + `HolderRegistry::register` + RFC-0957-A1
//! §HolderRecord State Machine transitions) lands in mission 0957
//! Phase 2 follow-on. `CapabilityIssuerNodeConfig` carries only the
//! transport; `CapabilityIssuerNode::new` does NOT yet take an
//! `Arc<IdentityKey>` or `Arc<dyn HolderRegistry>` — those slot in
//! with the macaroon substrate.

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

use crate::handlers::{
    CapabilityLookupHandler, CapabilityLookupRequest, HandlerOutput, IssueHandler, IssueRequest,
    RevokeHandler, RevokeRequest,
};
use crate::is_capability_payload_kind;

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

/// Capability-issuer node configuration.
#[derive(Clone)]
pub struct CapabilityIssuerNodeConfig {
    /// Network transport (RFC-0863 NodeTransport).
    pub transport: Arc<NodeTransport>,
    /// `HolderRegistry` substrate (RFC-0957-A1 §Algorithms; mission
    /// 0957-phase2c). Used by `CAPABILITY_ISSUE` to register new
    /// `HolderRecord`s, by `CAPABILITY_REVOKE` to mutate the
    /// `revoked_at_millis_unix` field, and by `CAPABILITY_LOOKUP`
    /// to query by `cap_root_hash` PK.
    pub holder_registry: Arc<dyn quota_router_storage::HolderRegistry>,
    /// Clock for `HolderRegistry::revoke`, which takes it by injection rather
    /// than reading one internally (RFC-0957-A1 §HolderRegistry). Injecting it
    /// here is what lets revocation tests pin a timestamp instead of reading
    /// the wall clock.
    pub clock: Arc<dyn octo_cap_macaroon::Clock>,
    /// HSM-routed identity (mission 0959 placeholder-identity-binding).
    /// When present, `broadcast_announce` derives the node id from
    /// `identity.public_key_bytes()` and signs the announce envelope with
    /// it. When absent, the announce fails closed — an unsigned announce
    /// would let anyone inject a phantom capability issuer.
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

/// Opaque handle returned by `CapabilityIssuerNode::start()`.
#[derive(Clone, Debug)]
pub struct CapabilityIssuerNodeHandle {
    pub(crate) _private: (),
}

/// Capability-issuer node errors.
#[derive(Debug, thiserror::Error)]
pub enum CapabilityIssuerNodeError {
    /// `start()` called when transport is already registered.
    #[error("already started")]
    AlreadyStarted,
    /// The node's announce could not be built or broadcast.
    #[error("announce failed: {0}")]
    AnnounceFailed(String),
    /// `start()` called when payload-kind service is misconfigured.
    #[error("payload kind {0:?} not a capability-issuer payload kind")]
    UnknownPayloadKind(PayloadKindId),
}

/// The node's dispatcher: its own served kinds, its own node id.
///
/// RFC-0872 Rule G5.6: the node serves its request kinds *and* the matching
/// response kinds, because a response kind the receiver does not serve is
/// undeliverable. RFC-0872 Rule G5.1: when the node has an identity, the
/// dispatcher knows its node id, so an envelope addressed to another node is
/// rejected instead of routed.
fn dispatcher_for(config: &CapabilityIssuerNodeConfig) -> ReferenceDispatcher {
    let mut dispatcher_config = octo_protocol::dispatch::DispatcherConfig::permissive()
        .with_served_kinds(octo_protocol::payload_kind::served_kinds_with_responses(
            crate::CAPABILITY_PAYLOAD_KINDS,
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

/// Capability-issuer specialized-node adapter.
pub struct CapabilityIssuerNode {
    config: CapabilityIssuerNodeConfig,
    dispatcher: ReferenceDispatcher,
    started: std::sync::atomic::AtomicBool,
}

impl CapabilityIssuerNode {
    /// Construct a new `CapabilityIssuerNode`.
    #[must_use]
    pub fn new(config: CapabilityIssuerNodeConfig) -> Self {
        let dispatcher = dispatcher_for(&config);
        Self {
            config,
            dispatcher,
            started: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Construct a new `CapabilityIssuerNode` with a custom dispatcher.
    #[must_use]
    pub fn with_dispatcher(
        config: CapabilityIssuerNodeConfig,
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
    /// `NodeEnvelope` whose `payload_kind` is a `CAPABILITY_*` kind to
    /// this node's `on_receive` method.
    ///
    /// # Errors
    /// Returns `CapabilityIssuerNodeError::AlreadyStarted` if already
    /// registered. Returns `CapabilityIssuerNodeError::UnknownPayloadKind`
    /// for any payload kind in the capability-issuer namespace that the
    /// dispatcher doesn't serve.
    pub async fn start(&self) -> Result<CapabilityIssuerNodeHandle, CapabilityIssuerNodeError> {
        if self.started.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(CapabilityIssuerNodeError::AlreadyStarted);
        }
        for kind in crate::CAPABILITY_PAYLOAD_KINDS {
            if !is_capability_payload_kind(kind) {
                return Err(CapabilityIssuerNodeError::UnknownPayloadKind(*kind));
            }
        }
        self.config
            .transport
            .register_receiver(self_clone_to_receiver(self));
        // Announce the node so routers can discover it. The announce used
        // to be dead code — nothing ever called it — so a capability
        // issuer was never visible to the mesh.
        self.broadcast_announce()
            .await
            .map_err(|e| CapabilityIssuerNodeError::AnnounceFailed(e.to_string()))?;
        Ok(CapabilityIssuerNodeHandle { _private: () })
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
            k if k == octo_protocol::payload_kind::CAPABILITY_ISSUE => {
                let req = IssueRequest::from_borsh(&envelope.payload)?;
                // Fail closed without an identity. Minting signs with it, so
                // a node configured without one has nothing honest to return
                // — an MVP placeholder bundle would be a credential nobody can
                // verify, which is what this whole chain has been fixing.
                let identity = self.config.identity.as_ref().ok_or_else(|| {
                    ProtocolError::AuthorizationFailed(
                        "capability issuer has no identity key; CAPABILITY_ISSUE \
                         is unavailable"
                            .to_owned(),
                    )
                })?;
                IssueHandler::new(identity, &*self.config.holder_registry).handle(&req)
            }
            k if k == octo_protocol::payload_kind::CAPABILITY_REVOKE => {
                let req = RevokeRequest::from_borsh(&envelope.payload)?;
                RevokeHandler::new(&*self.config.holder_registry, &*self.config.clock).handle(&req)
            }
            k if k == octo_protocol::payload_kind::CAPABILITY_LOOKUP => {
                let req = CapabilityLookupRequest::from_borsh(&envelope.payload)?;
                CapabilityLookupHandler::new(&*self.config.holder_registry).handle(&req)
            }
            _ => Err(ProtocolError::AuthorizationFailed(format!(
                "unsupported payload kind: {:?}",
                envelope.payload_kind
            ))),
        }
    }

    /// Broadcast a `CAPABILITY_ISSUE` + `CAPABILITY_REVOKE` announce to
    /// the network via the transport's broadcast channel.
    ///
    /// Phase 3 MVP: announce is a stub borsh-encoded envelope that lists
    /// the served `CAPABILITY_*` payload kinds. The full
    /// `RouterAnnouncePayload` extension shape (per RFC-0871 §Roles and
    /// Authorities) lands in mission 0870-b follow-on or a dedicated
    /// capability-issuer-announce mission.
    ///
    /// Phase 3 MVP also uses a placeholder `from_did` derived from a
    /// zeroed 32-byte payload (no signing identity bound yet — full
    /// HSM-bound identity lands in mission 0957 Phase 2 follow-on
    /// alongside the macaroon substrate).
    pub async fn broadcast_announce(&self) -> Result<usize, TransportError> {
        // Mission 0871e-phase5c: emit canonical RouterAnnouncePayload
        // (replaces the Phase 3 MVP
        // `CIPHEROCTO_CAPABILITY_ISSUER_ANNOUNCE_V1:2_payload_kinds`
        // stub bytes).
        // Mission 0959-placeholder-identity-binding: when `identity`
        // is present, derive the real `RouterNodeId`.
        // Mission 0871-phase5-router-dispatch-wiring: use the shared
        // `RouterAnnounceBuilder` (single source of truth).
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        use octo_protocol::payload_kind::CAPABILITY_ANNOUNCE;

        let pk = self
            .config
            .identity
            .as_ref()
            // The node id encodes a fixed 32-byte slot on the wire.
            // Refused for any other length rather than truncated.
            .and_then(|i| i.public_key_bytes_array())
            .ok_or_else(|| {
                TransportError::EnvelopeConstruction(
                    "this identity's key is not 32 bytes and cannot be announced as a node id"
                        .to_owned(),
                )
            })?;
        let network_key = derive_network_key(&self.config.network_secret, &self.config.network_id)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let announce = NodeAnnounceBuilder::new(NodeId(pk), self.config.network_id)
            .served_payload_kinds(crate::CAPABILITY_PAYLOAD_KINDS.to_vec())
            .build(&network_key);
        // `from_did` carries the raw public key, not the RFC-0010 hash
        // form: the signature verifier reconstructs the verifying key
        // from exactly these 32 bytes.
        let from_did =
            octo_protocol::WireDid::new(format!("did:octo:z{}", bs58::encode(pk).into_string()));
        let identity = self
            .config
            .identity
            .as_ref()
            .expect("identity presence checked above")
            .clone();
        let bytes = octo_protocol::build_announce_envelope(
            &from_did,
            CAPABILITY_ANNOUNCE,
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

/// Helper: `CapabilityIssuerNode` -> `Arc<dyn NetworkReceiver>`.
///
/// `CapabilityIssuerNode` itself is not `NetworkReceiver`-shaped (it's
/// a plain struct). This wrapper implements the trait and delegates to
/// `CapabilityIssuerNode::handle_envelope`.
struct CapabilityIssuerNodeReceiver {
    node: Arc<CapabilityIssuerNode>,
}

#[async_trait]
impl NetworkReceiver for CapabilityIssuerNodeReceiver {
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
        "capability-issuer-node"
    }
}

fn self_clone_to_receiver(node: &CapabilityIssuerNode) -> Arc<dyn NetworkReceiver> {
    // Wrap in Arc — `CapabilityIssuerNode` is not Clone, so we move
    // the configuration into a new Arc<CapabilityIssuerNode> for the
    // receiver.
    let arc = Arc::new(CapabilityIssuerNode {
        config: node.config.clone(),
        dispatcher: default_dispatcher(),
        started: std::sync::atomic::AtomicBool::new(true),
    });
    Arc::new(CapabilityIssuerNodeReceiver { node: arc })
}

/// RFC-0872: the capability issuer node as a `SpecializedNode`.
///
/// The three identity forms are exposed separately, each bound to the field
/// it travels in (RFC-0872 Rule G1.3): the node id is the key, the
/// signature-form DID is what the envelope carries, and the canonical DID
/// is the operator-facing name. A node with no configured identity has no
/// node id and no DIDs — it cannot announce and cannot answer, which is the
/// fail-closed outcome.
#[async_trait]
impl octo_protocol::node::SpecializedNode for CapabilityIssuerNode {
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
        crate::CAPABILITY_PAYLOAD_KINDS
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
            .served_payload_kinds(crate::CAPABILITY_PAYLOAD_KINDS.to_vec())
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
    use crate::handlers::{IssueRequest, RevokeRequest};
    use octo_ident::{CanonicalCodec, DidCodec};
    use octo_protocol::envelope::VERSION_TAG_V2;
    use octo_protocol::recipient::RecipientRef;

    /// Single-threaded runtime for the async `start()` / announce paths.
    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
    }

    use octo_cap_macaroon::FixedClock;
    use octo_ident_storage::StoolapHolderRegistry;

    fn test_transport() -> Arc<NodeTransport> {
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        Arc::new(NodeTransport::new(senders))
    }

    fn test_registry() -> Arc<dyn quota_router_storage::HolderRegistry> {
        Arc::new(StoolapHolderRegistry::open_in_memory().unwrap())
    }

    fn test_identity() -> Arc<octo_wallet::identity::IdentityKey> {
        let mut k = octo_wallet::identity::IdentityKey::generate().unwrap();
        k.activate(1_700_000_000).unwrap();
        Arc::new(k)
    }

    /// The shape a real deployment has: an identity that can sign the
    /// capability it issues. A node without one refuses `CAPABILITY_ISSUE`
    /// (covered by `handle_envelope_refuses_capability_issue_without_an_identity`).
    fn test_config() -> CapabilityIssuerNodeConfig {
        CapabilityIssuerNodeConfig {
            transport: test_transport(),
            holder_registry: test_registry(),
            clock: Arc::new(FixedClock::new(1_700_000_000_000)),
            identity: Some(test_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
        }
    }

    fn sample_did() -> String {
        let pk = [0x42u8; 32];
        let encoded = bs58::encode(&pk).into_string();
        format!("did:octo:z{encoded}")
    }

    #[test]
    fn capability_issuer_node_constructs_and_starts() {
        let node = CapabilityIssuerNode::new(test_config());
        let handle = rt().block_on(node.start()).expect("start should succeed");
        let _ = handle;
    }

    #[test]
    fn capability_issuer_node_rejects_double_start() {
        let node = CapabilityIssuerNode::new(test_config());
        let _ = rt().block_on(node.start());
        let err = rt().block_on(node.start()).unwrap_err();
        assert!(matches!(err, CapabilityIssuerNodeError::AlreadyStarted));
    }

    /// Every payload kind the node dispatches must be one it declares as served.
    ///
    /// This crate used to carry its own `CAPABILITY_PAYLOAD_KINDS` listing two
    /// kinds while `handle_envelope` dispatched three, so `start` registered a
    /// smaller set than the node answered. Pinning the set here is what stops a
    /// handler being added to the dispatch match without being declared.
    #[test]
    fn every_dispatched_capability_kind_is_declared_as_served() {
        // The three arms of `handle_envelope`'s `CAPABILITY_*` match.
        let dispatched = [
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            octo_protocol::payload_kind::CAPABILITY_REVOKE,
            octo_protocol::payload_kind::CAPABILITY_LOOKUP,
        ];
        for kind in dispatched {
            assert!(
                crate::CAPABILITY_PAYLOAD_KINDS.contains(&kind),
                "{kind:?} is dispatched but not declared as served"
            );
        }
        // And nothing is declared that the node would refuse as unsupported.
        assert_eq!(
            crate::CAPABILITY_PAYLOAD_KINDS.len(),
            dispatched.len(),
            "a served kind with no dispatch arm would answer UnsupportedPayloadKind"
        );
    }

    #[test]
    fn handle_envelope_rejects_unsupported_payload_kind() {
        let node = CapabilityIssuerNode::new(test_config());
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

    #[test]
    fn handle_envelope_routes_capability_issue() {
        let node = CapabilityIssuerNode::new(test_config());
        let placeholder_pk = [0u8; 32];
        let placeholder_did = CanonicalCodec::mint(&placeholder_pk);
        let placeholder_wire =
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(&placeholder_did)
                .unwrap();
        let req = IssueRequest {
            holder_did: sample_did(),
            capability: [0xab; 32],
        };
        let payload = req.to_borsh().unwrap();
        let envelope = NodeEnvelope::build(
            placeholder_wire,
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            payload,
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .unwrap();
        let out = node.handle_envelope(&envelope).unwrap();
        assert!(out.response_payload.is_some());
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_ISSUE_RESPONSE)
        );
    }

    #[test]
    fn handle_envelope_refuses_capability_issue_without_an_identity() {
        // Minting signs with the issuer key (RFC-0871 §G8). A node configured
        // without one cannot produce a credential anybody can verify, so it
        // refuses rather than emitting an unsigned placeholder bundle.
        let mut config = test_config();
        config.identity = None;
        let node = CapabilityIssuerNode::new(config);
        let placeholder_pk = [0u8; 32];
        let placeholder_did = CanonicalCodec::mint(&placeholder_pk);
        let placeholder_wire =
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(&placeholder_did)
                .unwrap();
        let req = IssueRequest {
            holder_did: sample_did(),
            capability: [0xab; 32],
        };
        let envelope = NodeEnvelope::build(
            placeholder_wire,
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            req.to_borsh().unwrap(),
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .unwrap();
        let err = node.handle_envelope(&envelope).unwrap_err();
        // The unsupported-kind arm also returns `AuthorizationFailed`, so the
        // variant alone would pass even if `CAPABILITY_ISSUE` were not routed
        // at all. Pin the cause in the message so this test cannot pass for
        // the wrong reason.
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization refusal, got {err:?}");
        };
        assert!(
            message.contains("no identity key"),
            "refusal must name the missing identity, got: {message}"
        );
    }

    #[test]
    fn handle_envelope_routes_capability_revoke() {
        let node = CapabilityIssuerNode::new(test_config());
        let placeholder_pk = [0u8; 32];
        let placeholder_did = CanonicalCodec::mint(&placeholder_pk);
        let placeholder_wire =
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(&placeholder_did)
                .unwrap();
        let req = RevokeRequest {
            cap_root_hash: [0x42; 32],
        };
        let payload = req.to_borsh().unwrap();
        let envelope = NodeEnvelope::build(
            placeholder_wire,
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::CAPABILITY_REVOKE,
            payload,
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .unwrap();
        let out = node.handle_envelope(&envelope).unwrap();
        assert!(out.response_payload.is_some());
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_REVOKE_RESPONSE)
        );
    }

    #[test]
    fn handle_envelope_routes_capability_lookup() {
        // Mission 0957-phase2c TV: the new CAPABILITY_LOOKUP payload
        // kind routes through `CapabilityLookupHandler` (handler +
        // dispatcher entry).
        let node = CapabilityIssuerNode::new(test_config());
        let placeholder_pk = [0u8; 32];
        let placeholder_did = CanonicalCodec::mint(&placeholder_pk);
        let placeholder_wire =
            <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(&placeholder_did)
                .unwrap();
        let req = CapabilityLookupRequest {
            cap_root_hash: [0xab; 32],
        };
        let payload = req.to_borsh().unwrap();
        let envelope = NodeEnvelope::build(
            placeholder_wire,
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::CAPABILITY_LOOKUP,
            payload,
            vec![],
            [0u8; 32],
            0,
            VERSION_TAG_V2,
        )
        .unwrap();
        let out = node.handle_envelope(&envelope).unwrap();
        assert!(out.response_payload.is_some());
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_LOOKUP_RESPONSE)
        );
    }

    #[test]
    fn capability_lookup_uuid_matches_documented_slot() {
        // Defensive TV: pin the UUID byte-exact so a future refactor
        // of the protocol payload_kind module surfaces immediately.
        let uuid = octo_protocol::payload_kind::CAPABILITY_LOOKUP.as_bytes();
        let expected: [u8; 16] = [
            0x00, 0x09, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x03,
        ];
        assert_eq!(uuid, &expected);
    }
}
