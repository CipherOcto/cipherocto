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
use octo_time::wall::SystemClock;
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
    pub clock: Arc<dyn octo_time::wall::WallClock>,
    /// HSM-routed identity (mission 0959 placeholder-identity-binding).
    /// `broadcast_announce` derives the node id from
    /// `identity.public_key_bytes()` and signs the announce envelope with
    /// it. An unsigned announce would let anyone inject a phantom
    /// capability issuer, so the announce fails closed without a key.
    ///
    /// **The receiver role requires an identity.** A node with no identity
    /// has no node id, and a receiver with no node id refuses **every**
    /// inbound envelope with `ProtocolError::InvalidRecipient` (RFC-0875
    /// Rule G5.12). That rule requires the misconfiguration to be reported
    /// **at construction**, so `CapabilityIssuerNode::new` refuses with
    /// `CapabilityIssuerNodeError::MissingIdentity` and no such node is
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
    #[error("payload kind {0:?} not a capability-issuer payload kind")]
    UnknownPayloadKind(PayloadKindId),
}

/// The TTL ceiling the issuer's receiver path installs (RFC-0875 Rule G5.12).
///
/// The substrate's default (one hour); the issuer's own senders use a 60 s
/// TTL, so the ceiling admits every envelope the issuer itself produces. No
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
    config: &CapabilityIssuerNodeConfig,
) -> Result<[u8; 32], CapabilityIssuerNodeError> {
    config
        .identity
        .as_ref()
        .and_then(|i| i.public_key_bytes_array())
        .ok_or(CapabilityIssuerNodeError::MissingIdentity)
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
            crate::CAPABILITY_PAYLOAD_KINDS,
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

/// Capability-issuer specialized-node adapter.
pub struct CapabilityIssuerNode {
    config: CapabilityIssuerNodeConfig,
    dispatcher: ReferenceDispatcher,
    /// This node's own node id (RFC-0875 Rule G5.12).
    node_id: [u8; 32],
    started: std::sync::atomic::AtomicBool,
}

impl CapabilityIssuerNode {
    /// Construct a new `CapabilityIssuerNode`.
    ///
    /// # Errors
    /// Returns [`CapabilityIssuerNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes. RFC-0875 Rule
    /// G5.12 requires the receiver role to have a node id, and requires the
    /// misconfiguration to be reported at construction rather than as a
    /// later refusal of every inbound envelope.
    pub fn new(config: CapabilityIssuerNodeConfig) -> Result<Self, CapabilityIssuerNodeError> {
        let node_id = required_node_id(&config)?;
        let dispatcher = dispatcher_for(node_id);
        Ok(Self {
            config,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Construct a new `CapabilityIssuerNode` with a custom dispatcher.
    ///
    /// # Errors
    /// Returns [`CapabilityIssuerNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes, and
    /// [`CapabilityIssuerNodeError::DispatcherNodeIdMismatch`] when the injected dispatcher does
    /// not carry this node's own node id. RFC-0875 Rule G5.12 makes the
    /// receiver path's dispatcher the node's own, so an injected dispatcher
    /// is admitted only when it agrees.
    pub fn with_dispatcher(
        config: CapabilityIssuerNodeConfig,
        dispatcher: ReferenceDispatcher,
    ) -> Result<Self, CapabilityIssuerNodeError> {
        let node_id = required_node_id(&config)?;
        if dispatcher.config().node_id != Some(node_id) {
            return Err(CapabilityIssuerNodeError::DispatcherNodeIdMismatch);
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
        // this boundary unauthenticated — and this node's kinds include
        // **writes**: CAPABILITY_ISSUE mints a credential and
        // CAPABILITY_REVOKE removes one.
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
                RevokeHandler::new(&*self.config.holder_registry).handle(&req)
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
    //
    // The receiver installs the **node's own dispatcher** (RFC-0875 Rule
    // G5.12, second paragraph): its own node id, its own served kinds and
    // its TTL ceiling. The permissive dispatcher it used to install carries
    // no node id, and a receiver with no node id refuses every inbound
    // envelope.
    let arc = Arc::new(CapabilityIssuerNode {
        config: node.config.clone(),
        dispatcher: dispatcher_for(node.node_id),
        node_id: node.node_id,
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
    use crate::handlers::{IssueRequest, IssueRequestBody, RevokeRequest};
    use octo_protocol::envelope::VERSION_TAG_V2;
    use octo_protocol::recipient::RecipientRef;

    /// Single-threaded runtime for the async `start()` / announce paths.
    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
    }

    use octo_ident_storage::StoolapHolderRegistry;
    use octo_time::wall::FixedClock;

    fn test_transport() -> Arc<NodeTransport> {
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        Arc::new(NodeTransport::new(senders))
    }

    fn test_registry() -> Arc<dyn quota_router_storage::HolderRegistry> {
        Arc::new(StoolapHolderRegistry::open_in_memory().unwrap())
    }

    fn test_identity() -> Arc<octo_wallet::identity::IdentityKey> {
        // A fixed seed, so the fixture's node id — and therefore the DID the
        // fixtures carry — is the same on every run. A generated key would
        // make the fixture's DID shape a lottery: check 2 of the acceptance
        // check set refuses a `from_did` whose payload is not 43-44 base58
        // characters, and a key whose first byte is zero encodes to 42.
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }
        let mut k = octo_wallet::identity::IdentityKey::from_seed(seed);
        k.activate(1_700_000_000).unwrap();
        Arc::new(k)
    }

    /// The node's own node id — the fixture's recipient (RFC-0875's fixture
    /// contract: a fixture is addressed `Direct` of the node's node id).
    fn fixture_node_id() -> [u8; 32] {
        test_identity()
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
    /// A signed revocation request, made by the party the seed fixes.
    fn signed_revoke_request(cap_root_hash: [u8; 32], seed: u8) -> RevokeRequest {
        use octo_ident::did_forms::canonical_did_from_key;
        use octo_wallet::ed25519_dalek::{Signer, SigningKey};
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let pub_key = signing.verifying_key().to_bytes();
        let mut record = octo_protocol::revocation::RevocationRecord {
            cap_root_hash,
            revoked_by_did: canonical_did_from_key(&pub_key),
            revoker_pub: pub_key,
            revoked_at_millis_unix: 1_700_000_500_000,
            signature: octo_protocol::authorization::Ed25519SignatureBytes([0u8; 64]),
        };
        let address = record.content_address();
        record.signature = octo_protocol::authorization::Ed25519SignatureBytes::from_signature(
            &signing.sign(address.as_bytes()),
        );
        RevokeRequest {
            cap_root_hash: record.cap_root_hash,
            revoked_by_did: record.revoked_by_did.as_str().to_owned(),
            revoker_pub: record.revoker_pub,
            revoked_at_millis_unix: record.revoked_at_millis_unix,
            signature: record.signature.0,
        }
    }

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
        authorize(&mut envelope, &test_identity());
        envelope
    }

    /// The shape a real deployment has: an identity that can sign the
    /// capability it issues. A node without one refuses `CAPABILITY_ISSUE`
    /// (covered by `construction_refuses_a_capability_issuer_without_an_identity`).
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

    /// The holder's signing key — a fixed seed, so the fixture is the same
    /// on every run.
    fn holder_signing_key() -> octo_wallet::ed25519_dalek::SigningKey {
        use octo_wallet::ed25519_dalek::SigningKey;
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x42);
        }
        SigningKey::from_bytes(&seed)
    }

    /// A request whose holder's proof verifies.
    ///
    /// The proof is made over the request's own body (RFC-0976 §The
    /// context), so the request and the proof are built together.
    fn signed_issue_request(capability: [u8; 32]) -> IssueRequest {
        use octo_wallet::ed25519_dalek::Signer;
        let holder_public_key = holder_signing_key().verifying_key().to_bytes();
        let holder_did =
            octo_ident::did_forms::signature_did_from_key(&holder_public_key).to_string();
        let body = IssueRequestBody {
            holder_public_key,
            holder_did: holder_did.clone(),
            capability,
        };
        let context = octo_ident::request_context(
            crate::handlers::issue::ISSUE_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &crate::handlers::issue::issue_purpose(),
            &context,
            &octo_ident::DerivedIdentity::from_public_key(holder_public_key),
            algorithm,
        );
        let signature = holder_signing_key().sign(&to_sign).to_bytes().to_vec();
        IssueRequest {
            holder_public_key,
            holder_did,
            capability,
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    #[test]
    fn capability_issuer_node_constructs_and_starts() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let handle = rt().block_on(node.start()).expect("start should succeed");
        let _ = handle;
    }

    #[test]
    fn capability_issuer_node_rejects_double_start() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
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
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let unknown_kind = PayloadKindId([0xAB; 16]);
        // A conforming fixture (RFC-0875): the kind is the only thing wrong
        // with it, so the refusal is the served-kind check and nothing else.
        let envelope = conforming_envelope(unknown_kind, vec![0x01]);
        let err = node.handle_envelope(&envelope).unwrap_err();
        // Check 5 precedes check 10, so the refusal is the served-kind
        // refusal — not the authorization refusal the node used to return.
        assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
    }

    #[test]
    fn handle_envelope_routes_capability_issue() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let req = signed_issue_request([0xab; 32]);
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            req.to_borsh().unwrap(),
        );
        let out = node.handle_envelope(&envelope).unwrap();
        assert!(out.response_payload.is_some());
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_ISSUE_RESPONSE)
        );
    }

    #[test]
    fn construction_refuses_a_capability_issuer_without_an_identity() {
        // Minting signs with the issuer key (RFC-0871 §G8), and the receiver
        // role needs a node id (RFC-0875 Rule G5.12). A node configured
        // without an identity therefore has neither, and RFC-0875 Rule G5.12
        // requires the misconfiguration to be **reported at construction**
        // rather than surfacing later as a refusal of every inbound
        // envelope. This is the shape that requirement asks for: the
        // constructor refuses, so no such node ever reaches the transport.
        let mut config = test_config();
        config.identity = None;
        let err = match CapabilityIssuerNode::new(config) {
            Ok(_) => panic!("a node without an identity must not construct"),
            Err(e) => e,
        };
        assert!(
            matches!(err, CapabilityIssuerNodeError::MissingIdentity),
            "the construction failure must name the missing identity, got {err:?}"
        );
    }

    /// A node with no identity has no node id, so the acceptance check set
    /// refuses every inbound envelope (RFC-0875 Rule G5.12). The refusal is
    /// the fail-closed outcome, and it names the missing node id.

    #[test]
    fn handle_envelope_routes_capability_revoke() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        // The request is a **signed** revocation record: the capability's key
        // alone is not a revoke (RFC-0957-A2 Rule R8). This one names a
        // capability the registry never registered, so the handler answers
        // "not revoked" rather than writing a row.
        let req = signed_revoke_request([0x42; 32], 0x77);
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_REVOKE,
            req.to_borsh().unwrap(),
        );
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
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let req = CapabilityLookupRequest {
            cap_root_hash: [0xab; 32],
        };
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_LOOKUP,
            req.to_borsh().unwrap(),
        );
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

    // ---- RFC-0875: the refusals the node's envelope path now makes ----
    //
    // Before the acceptance check set ran, none of these four was possible:
    // the node verified the authorization and nothing else, so an expired,
    // misaddressed, unserved or replayed envelope reached its handler.

    /// An expired envelope is refused as expired (check 4).
    #[test]
    fn handle_envelope_refuses_an_expired_envelope() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            signed_issue_request([0xab; 32]).to_borsh().unwrap(),
            vec![],
            next_nonce(),
            0, // expired: the epoch is in the past
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &test_identity());
        let err = node.handle_envelope(&envelope).expect_err("expired");
        assert!(matches!(err, ProtocolError::Expired { .. }), "got {err:?}");
    }

    /// An envelope addressed to another node is refused as misaddressed
    /// (check 6).
    #[test]
    fn handle_envelope_refuses_a_misaddressed_envelope() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct([0xEE; 32]),
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            signed_issue_request([0xab; 32]).to_borsh().unwrap(),
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .unwrap();
        authorize(&mut envelope, &test_identity());
        let err = node.handle_envelope(&envelope).expect_err("misaddressed");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// A payload kind the node does not serve is refused (check 5).
    #[test]
    fn handle_envelope_refuses_an_unserved_payload_kind() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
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
        authorize(&mut envelope, &test_identity());
        let err = node.handle_envelope(&envelope).expect_err("unserved kind");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// RFC-0875 Rule G5.10, enforced at this node's consuming-handler
    /// boundary.
    ///
    /// An envelope whose authorization vector carries no `Signature` passes
    /// the acceptance check set — `verify_all` accepts `Capability` and
    /// `Proof` on presence alone — and would otherwise reach a handler that
    /// **writes**: CAPABILITY_ISSUE mints a credential and CAPABILITY_REVOKE
    /// removes one. This node links no RFC-0957 or RFC-0958 verifier, so it
    /// must refuse rather than apply the effect on an unverified
    /// authorization.
    #[test]
    fn a_capability_only_envelope_is_refused_before_any_effect() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let mut envelope = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_LOOKUP,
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

    /// The same envelope delivered twice is refused the second time
    /// (check 8).
    #[test]
    fn handle_envelope_refuses_a_replayed_envelope_id() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let envelope = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            signed_issue_request([0xab; 32]).to_borsh().unwrap(),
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
    // actually calls — had no test in this crate. A change to it would have
    // landed with no signal at all.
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
    /// `CAPABILITY_ISSUE_RESPONSE`; `on_receive` maps it to `()`. There is no
    /// return channel on `NetworkReceiver`, so the capability the node just
    /// issued is dropped here rather than sent. That is the property a
    /// reply-carrying change has to replace, and until this test existed
    /// nothing recorded it.
    #[test]
    fn on_receive_accepts_a_conforming_envelope_and_discards_the_reply() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
        let receiver = self_clone_to_receiver(&node);

        // The same envelope through `handle_envelope` DOES produce a reply —
        // so this test is not passing because nothing happened.
        let direct = node
            .handle_envelope(&conforming_envelope(
                octo_protocol::payload_kind::CAPABILITY_ISSUE,
                signed_issue_request([0xab; 32]).to_borsh().unwrap(),
            ))
            .expect("the handler answers");
        assert_eq!(
            direct.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_ISSUE_RESPONSE),
            "the fixture must reach a handler that builds a reply"
        );

        // A fresh fixture: the envelope id above is now reserved, and check 8
        // would refuse the same id a second time.
        let second = conforming_envelope(
            octo_protocol::payload_kind::CAPABILITY_ISSUE,
            signed_issue_request([0xcd; 32]).to_borsh().unwrap(),
        );
        let bytes = borsh::to_vec(&second).expect("the envelope is borsh-encodable");

        rt().block_on(receiver.on_receive(&bytes, &receive_context()))
            .expect("a conforming envelope is accepted at the seam");
    }

    /// Bytes that are not a borsh `NodeEnvelope` are refused at the seam.
    #[test]
    fn on_receive_refuses_bytes_that_are_not_an_envelope() {
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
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
        let node = CapabilityIssuerNode::new(test_config()).expect("node");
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
        let err = rt()
            .block_on(receiver.on_receive(&bytes, &receive_context()))
            .expect_err("the same refusal surfaces at the seam");
        assert!(
            matches!(err, TransportError::EnvelopeConstruction(_)),
            "got {err:?}"
        );
    }
}
