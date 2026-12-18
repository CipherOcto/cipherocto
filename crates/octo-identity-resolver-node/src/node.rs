//! `IdentityResolverNode` — the identity-resolver specialized-node adapter
//! (RFC-0871 §Roles and Authorities).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-ident`) and registers as a `NetworkReceiver` via the Layer D
//! transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871b-storage-backend
//!
//! `IdentityResolverNodeConfig.registry: Arc<dyn DidRegistry>` slot
//! wires the production storage backend (`StoolapDidRegistry`) without
//! coupling this Layer C crate to `quota-router-storage`. Default
//! construction falls back to `InMemoryDidRegistry` for tests + Phase 1
//! deployments.
//!
//! ## Mission 0871e-f7-impl-resolver-mediation
//!
//! `IdentityResolverNodeConfig.write_coordinator: Option<Arc<dyn
//! DidWriteCoordinator>>` slot wires the cross-instance write
//! coordination substrate (RFC-0862 §DidWriteCoordinator) without
//! coupling this Layer C crate to the future `octo-sync` crate. When
//! `None`, the resolver-node refuses `IDENTITY_REGISTER` +
//! `IDENTITY_REVOKE` with `IdentityResolveError::CoordinatorUnavailable`
//! (fail-closed per RFC-0862 R12). Production HA / sharded
//! deployments inject a concrete coordinator; single-instance
//! deployments may legitimately leave this slot `None` (writes are
//! refused, which is the safe default for an unconfigured cluster).
//!
//! ## Mission 0871b-cross-domain-resolution-impl
//!
//! `IDENTITY_RESOLVE_CHAIN` adds multi-hop DID resolution. The chain
//! handler walks `Vec<ResolverHop>` with cycle detection + TTL budget
//! against the local `DidRegistry`. Cross-node forwarding (network
//! call hop N → hop N+1) requires a request/response substrate that
//! does not yet exist in `octo-transport` — the chain-traversal LOGIC
//! lands here; network forwarding lands in a follow-on mission when
//! the substrate is available.

use std::sync::Arc;

use async_trait::async_trait;
use octo_ident::{ChainId, DidRegistry, DidWriteCoordinator, InMemoryDidRegistry};
use octo_protocol::dispatch::ReferenceDispatcher;
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::NodeEnvelope;
use octo_protocol::ProtocolError;
use octo_time::wall::SystemClock;
use octo_transport::receiver::{NetworkReceiver, ReceiveContext};
use octo_transport::sender::TransportError;
use octo_transport::NodeTransport;

use crate::handlers::{
    resolver_error_to_protocol, ChainResolveRequest, LocalResolverBackend, PublishMethodRequest,
    RegisterHandler, RegisterRequest, ResolveChainHandler, ResolveHandler, ResolveRequest,
    ResolveWithChainHandler, ResolveWithChainRequest, RevokeHandler, RevokeRequest,
};
use crate::is_identity_resolver_payload_kind;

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
// Import the `ResolverBackend` trait from its canonical Layer-B site
// (`octo_ident::resolver_backend`) rather than the Layer-C re-export,
// so the layer boundary is auditable in source (no indirection through
// `crate::handlers`). `LocalResolverBackend` (the impl) is the
// `crate::handlers` re-export because it lives at Layer C.
use octo_ident::resolver_backend::ResolverBackend;

/// Default `ChainId` used when no explicit chain is configured.
///
/// Per RFC-0862 R12 + RFC-0010 §Future Work F2 the chain
/// identifier gains typed-namespace + federation semantics in a future
/// RFC-0010 amendment. Until then, `"cipherocto-mainnet"` is the
/// sole canonical chain and serves as the default for the
/// `IDENTITY_REGISTER` + `IDENTITY_REVOKE` mediation path.
pub const DEFAULT_CHAIN_ID: &str = "cipherocto-mainnet";

/// Identity-resolver node configuration.
#[derive(Clone)]
pub struct IdentityResolverNodeConfig {
    /// Network transport (RFC-0863 NodeTransport).
    pub transport: Arc<NodeTransport>,
    /// HSM-routed identity (mission 0959-placeholder-identity-binding).
    /// The identity binds the announce's `RouterNodeId` to a trustworthy
    /// key. Production deployments inject a real resolver identity via this
    /// slot.
    ///
    /// **The receiver role requires an identity.** A node with no identity
    /// has no node id, and a receiver with no node id refuses **every**
    /// inbound envelope with `ProtocolError::InvalidRecipient` (RFC-0875
    /// Rule G5.12). That rule requires the misconfiguration to be reported
    /// **at construction**, so `IdentityResolverNode::new` refuses with
    /// `IdentityResolverNodeError::MissingIdentity` and no such node is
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
    /// Mission 0871b-storage-backend: production DID-document registry.
    /// When `None` at construction time, `IdentityResolverNode::new`
    /// defaults to `InMemoryDidRegistry` (test + Phase 1 deployments).
    /// Production deployments pass `Arc::new(StoolapDidRegistry::open_path(...))`.
    /// Injected via `Arc<dyn DidRegistry>` — no `quota-router-storage`
    /// dep at this Layer C crate (registry is a trait-object boundary).
    pub registry: Option<Arc<dyn DidRegistry>>,
    /// Mission 0871e-f7-impl-resolver-mediation: cross-instance DID
    /// write coordination substrate. When `None`, the resolver-node
    /// refuses all writes with `CoordinatorUnavailable` (fail-closed).
    /// Injected via `Arc<dyn DidWriteCoordinator>` — no `octo-sync` dep
    /// at this Layer C crate (coordinator is a trait-object boundary;
    /// sealed trait per RFC-0862 prevents downstream extension).
    pub write_coordinator: Option<Arc<dyn DidWriteCoordinator>>,
    /// Mission 0871e-f7-impl-resolver-mediation: chain ID used for
    /// the `IDENTITY_REGISTER` + `IDENTITY_REVOKE` mediation path.
    /// Defaults to [`DEFAULT_CHAIN_ID`] when `None`. Operators with a
    /// custom chain namespace pass `Some(ChainId::new("..."))`.
    pub chain_id: Option<ChainId>,
    /// Mission `0870k-transport-request-response` + mission
    /// `0871b-cross-node-forwarding` T4: opt-in `ResolverBackend`
    /// for cross-node `IDENTITY_RESOLVE_CHAIN` walks. When `None`
    /// at construction time, `IdentityResolverNode::new` defaults
    /// to `LocalResolverBackend` over `self.registry` (in-process
    /// walk; no network). Production deployments with cross-node
    /// resolver chains inject `Some(RemoteResolverBackend::arc(self.transport.clone()))`
    /// to route `IDENTITY_RESOLVE_CHAIN` hops through the
    /// `NodeTransport::request_response` substrate.
    pub resolver_backend: Option<Arc<dyn ResolverBackend>>,
}

impl Default for IdentityResolverNodeConfig {
    /// Default config for tests + Phase 1 MVP callers: no transport,
    /// no identity, no network key, no registry (defaults to
    /// `InMemoryDidRegistry`), no coordinator (fail-closed writes),
    /// no explicit chain (`DEFAULT_CHAIN_ID`), no resolver backend
    /// (defaults to `LocalResolverBackend`).
    ///
    /// Production deployments construct via struct-literal with all
    /// fields filled in.
    ///
    /// The default carries **no identity**, and the receiver role requires
    /// one (RFC-0875 Rule G5.12), so this default config does **not**
    /// produce a constructible node: `IdentityResolverNode::new` refuses it
    /// with `IdentityResolverNodeError::MissingIdentity`. It is a starting
    /// point for the other fields, not a working configuration.
    fn default() -> Self {
        Self {
            transport: Arc::new(NodeTransport::new(Vec::new())),
            identity: None,
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: None,
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        }
    }
}

/// Opaque handle returned by `IdentityResolverNode::start()`.
#[derive(Clone, Debug)]
pub struct IdentityResolverNodeHandle {
    pub(crate) _private: (),
}

/// Identity-resolver node errors.
#[derive(Debug, thiserror::Error)]
pub enum IdentityResolverNodeError {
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
    #[error("payload kind {0:?} not an identity-resolver payload kind")]
    UnknownPayloadKind(PayloadKindId),
}

/// The TTL ceiling the resolver's receiver path installs (RFC-0875 Rule
/// G5.12).
///
/// The substrate's default (one hour); the resolver's own senders use a
/// 60 s TTL, so the ceiling admits every envelope the resolver itself
/// produces. No config field exposes a ceiling today.
pub const MAX_TTL_SECS: u64 = 3600;

/// The node id the receiver role requires.
///
/// RFC-0875 Rule G5.12: the receiver path's dispatcher carries this node's
/// own node id, and a node MUST NOT install a dispatcher whose `node_id` is
/// `None`. The node id is the 32-byte public key, so an absent identity —
/// or one whose key is any other length — leaves the receiver role without
/// one. That is a misconfiguration, and it is reported at construction.
fn required_node_id(
    config: &IdentityResolverNodeConfig,
) -> Result<[u8; 32], IdentityResolverNodeError> {
    config
        .identity
        .as_ref()
        .and_then(|i| i.public_key_bytes_array())
        .ok_or(IdentityResolverNodeError::MissingIdentity)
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
fn dispatcher_for(node_id: [u8; 32], registry: Arc<dyn DidRegistry>) -> ReferenceDispatcher {
    let dispatcher_config = octo_protocol::dispatch::DispatcherConfig {
        max_ttl_secs: MAX_TTL_SECS,
        served_kinds: octo_protocol::payload_kind::served_kinds_with_responses(
            crate::IDENTITY_RESOLVER_PAYLOAD_KINDS,
        ),
        node_id: Some(node_id),
        // RFC-0981 D3: a specialized node supplies an empty set, leaving
        // RFC-0875 G5.10's delegation unchanged for its kinds.
        authorization_signature_only_kinds: Vec::new(),
        broadcast_admitted_kinds: Vec::new(),
        broadcast_admission_enabled: false,
    };
    // RFC-0983 §W9: a node crate attaches its DID registry to the dispatcher,
    // so `check_key_binding` is on the admission path and a published
    // operational key can be admitted as a signer.
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        dispatcher_config,
    )
    .with_key_registry(registry)
}

/// Install the proof substrate the identity-resolver node verifies documents
/// and revocations against (RFC-0983 §Implementation Phases Phase 2 item 9):
/// the document-write purpose and the Ed25519 algorithm. Both registries are
/// process-wide and idempotent; their fail-closed refusal is the mitigation
/// when startup did not run.
fn install_proof_substrate() {
    octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
    octo_ident::register_proof_purpose(crate::handlers::registration::revoke_purpose());
    let _ = octo_algo_ed25519::install();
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

/// Identity-resolver specialized-node adapter.
pub struct IdentityResolverNode {
    config: IdentityResolverNodeConfig,
    /// Cached resolved registry (either the injected one or the default
    /// `InMemoryDidRegistry`). Cloned into handler instances per request.
    registry: Arc<dyn DidRegistry>,
    /// Mission `0871b-cross-node-forwarding`: cached resolver backend
    /// (Layer B trait) used by `ResolveChainHandler` for chain walks.
    /// Default-wrapped to `LocalResolverBackend` over `self.registry`
    /// so the in-process behavior of mission
    /// `0871b-cross-domain-resolution-impl` is preserved. A future
    /// mission swaps this for `RemoteResolverBackend` once mission
    /// `0870k-transport-request-response` lands the substrate.
    resolver_backend: Arc<dyn ResolverBackend>,
    /// Mission 0871e-f7-impl-resolver-mediation: cached coordinator
    /// (cloned from `config.write_coordinator`) for the
    /// `IDENTITY_REGISTER` + `IDENTITY_REVOKE` mediation path. `None`
    /// means fail-closed (writes refused with
    /// `IdentityResolveError::CoordinatorUnavailable`).
    write_coordinator: Option<Arc<dyn DidWriteCoordinator>>,
    /// Mission 0871e-f7-impl-resolver-mediation: resolved chain ID
    /// (defaults to [`DEFAULT_CHAIN_ID`] when `config.chain_id` is `None`).
    chain_id: ChainId,
    dispatcher: ReferenceDispatcher,
    /// This node's own node id (RFC-0875 Rule G5.12).
    node_id: [u8; 32],
    started: std::sync::atomic::AtomicBool,
}

impl IdentityResolverNode {
    /// Construct a new `IdentityResolverNode`.
    ///
    /// Mission 0871b-storage-backend: if `config.registry` is `None`,
    /// defaults to `Arc::new(InMemoryDidRegistry::default())`. This
    /// keeps backward-compat with Phase 1 MVP callers that pre-date the
    /// storage substrate while allowing production deployments to inject
    /// `Arc::new(StoolapDidRegistry::open_path(...))`.
    ///
    /// Mission 0871e-f7-impl-resolver-mediation: `config.chain_id`
    /// defaults to [`DEFAULT_CHAIN_ID`] when `None`; the coordinator
    /// slot defaults to `None` (fail-closed writes).
    ///
    /// Mission `0870k-transport-request-response` T4 + mission
    /// `0871b-cross-node-forwarding` T4: `config.resolver_backend`
    /// defaults to `LocalResolverBackend` over `self.registry` when
    /// `None`. Production deployments with cross-node resolver chains
    /// inject `Some(RemoteResolverBackend::arc(self.transport.clone()))`.
    ///
    /// # Errors
    /// Returns [`IdentityResolverNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes. RFC-0875 Rule
    /// G5.12 requires the receiver role to have a node id, and requires the
    /// misconfiguration to be reported at construction rather than as a
    /// later refusal of every inbound envelope.
    pub fn new(config: IdentityResolverNodeConfig) -> Result<Self, IdentityResolverNodeError> {
        let node_id = required_node_id(&config)?;
        install_proof_substrate();
        // RFC-0979 §Where the derivation is called: the resolver node's
        // registry is already in scope and only the construction order is in
        // the way. Materialize the registry before the dispatcher so the
        // dispatcher can attach it (RFC-0983 §W9).
        let registry = Self::materialize_registry(&config);
        let dispatcher = dispatcher_for(node_id, registry.clone());
        let resolver_backend = Self::materialize_resolver_backend(&config, &registry);
        let write_coordinator = config.write_coordinator.clone();
        let chain_id = Self::materialize_chain_id(&config);
        Ok(Self {
            config,
            registry,
            resolver_backend,
            write_coordinator,
            chain_id,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Construct a new `IdentityResolverNode` with a custom dispatcher.
    ///
    /// # Errors
    /// Returns [`IdentityResolverNodeError::MissingIdentity`] when no identity is configured, or
    /// when the configured identity's key is not 32 bytes, and
    /// [`IdentityResolverNodeError::DispatcherNodeIdMismatch`] when the injected dispatcher does
    /// not carry this node's own node id. RFC-0875 Rule G5.12 makes the
    /// receiver path's dispatcher the node's own, so an injected dispatcher
    /// is admitted only when it agrees.
    pub fn with_dispatcher(
        config: IdentityResolverNodeConfig,
        dispatcher: ReferenceDispatcher,
    ) -> Result<Self, IdentityResolverNodeError> {
        let node_id = required_node_id(&config)?;
        if dispatcher.config().node_id != Some(node_id) {
            return Err(IdentityResolverNodeError::DispatcherNodeIdMismatch);
        }
        install_proof_substrate();
        let registry = Self::materialize_registry(&config);
        // RFC-0983 §W9: the node's dispatcher carries its DID registry, even
        // when the rest of the dispatcher is injected.
        let dispatcher = dispatcher.with_key_registry(registry.clone());
        let resolver_backend = Self::materialize_resolver_backend(&config, &registry);
        let write_coordinator = config.write_coordinator.clone();
        let chain_id = Self::materialize_chain_id(&config);
        Ok(Self {
            config,
            registry,
            resolver_backend,
            write_coordinator,
            chain_id,
            dispatcher,
            node_id,
            started: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Default `registry` from `IdentityResolverNodeConfig.registry`,
    /// falling back to `Arc::new(InMemoryDidRegistry::default())`.
    /// Single-purpose helper so `new()` + `with_dispatcher()` share the
    /// defaulting logic without triggering `clippy::type_complexity` on
    /// a multi-return helper.
    fn materialize_registry(config: &IdentityResolverNodeConfig) -> Arc<dyn DidRegistry> {
        config
            .registry
            .clone()
            .unwrap_or_else(|| Arc::new(InMemoryDidRegistry::default()))
    }

    /// Default `chain_id` from `IdentityResolverNodeConfig.chain_id`,
    /// falling back to [`DEFAULT_CHAIN_ID`].
    fn materialize_chain_id(config: &IdentityResolverNodeConfig) -> ChainId {
        config.chain_id.clone().unwrap_or_else(|| {
            // `DEFAULT_CHAIN_ID` is a 17-char static literal that
            // passes RFC-0010 validation (non-empty, ≤ 64 chars,
            // no control chars). `.expect` documents the invariant
            // at this call site.
            ChainId::new(DEFAULT_CHAIN_ID)
                .expect("DEFAULT_CHAIN_ID is a valid RFC-0010 chain namespace")
        })
    }

    /// Default `resolver_backend` from
    /// `IdentityResolverNodeConfig.resolver_backend`, falling back to a
    /// `LocalResolverBackend` over the already-materialized `registry`.
    fn materialize_resolver_backend(
        config: &IdentityResolverNodeConfig,
        registry: &Arc<dyn DidRegistry>,
    ) -> Arc<dyn ResolverBackend> {
        config
            .resolver_backend
            .clone()
            .unwrap_or_else(|| LocalResolverBackend::new(registry.clone()))
    }

    /// Register the node as a `NetworkReceiver` on the underlying transport.
    ///
    /// After `start()`, the transport routes any incoming borsh-encoded
    /// `NodeEnvelope` whose `payload_kind` matches one of the
    /// `IDENTITY_RESOLVER_PAYLOAD_KINDS` to this node's `on_receive`
    /// method (`IDENTITY_RESOLVE`, `IDENTITY_REGISTER`,
    /// `IDENTITY_REVOKE`, `IDENTITY_RESOLVE_CHAIN`).
    ///
    /// # Errors
    /// Returns `IdentityResolverNodeError::AlreadyStarted` if already registered.
    /// Returns `IdentityResolverNodeError::UnknownPayloadKind` for any payload
    /// kind in the identity-resolver namespace that the dispatcher doesn't serve.
    pub async fn start(&self) -> Result<IdentityResolverNodeHandle, IdentityResolverNodeError> {
        if self.started.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(IdentityResolverNodeError::AlreadyStarted);
        }
        for kind in crate::IDENTITY_RESOLVER_PAYLOAD_KINDS {
            if !is_identity_resolver_payload_kind(kind) {
                return Err(IdentityResolverNodeError::UnknownPayloadKind(*kind));
            }
        }
        self.config
            .transport
            .register_receiver(self_clone_to_receiver(self));
        // Announce the node so routers can discover it. The announce used
        // to be dead code — nothing ever called it — so an identity
        // resolver was never visible to the mesh.
        self.broadcast_announce()
            .await
            .map_err(|e| IdentityResolverNodeError::AnnounceFailed(e.to_string()))?;
        Ok(IdentityResolverNodeHandle { _private: () })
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
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` for unsupported
    /// payload kinds, borsh decode failures, or authorization failures.
    ///
    /// Mission 0871e-f7-impl-resolver-mediation: this method is `async`
    /// because the `IDENTITY_REGISTER` + `IDENTITY_REVOKE` paths consult
    /// an `Arc<dyn DidWriteCoordinator>` whose trait surface is
    /// async (RFC-0862). The `IDENTITY_RESOLVE` path remains
    /// synchronous (registry lookup is sync).
    pub async fn handle_envelope(
        &self,
        envelope: &NodeEnvelope,
    ) -> Result<crate::handlers::HandlerOutput, ProtocolError> {
        // 1. The acceptance check set (RFC-0875 Rule G5.9).
        self.dispatcher.admit(envelope)?;

        // 1a. RFC-0875 Rule G5.10: a receiver MUST NOT apply an envelope's
        // effect on the strength of a `Capability` or a `Proof` authorization
        // **alone** — the consuming handler MUST verify that authorization
        // under RFC-0957 or RFC-0958 first.
        //
        // `verify_all` accepts `Capability`, `Proof` and `ThresholdSignature`
        // on presence alone (RFC-0871 §Adversary Analysis A2), so an envelope
        // whose authorization vector carries no `Signature` reaches this
        // boundary unauthenticated. That matters more here than anywhere: the
        // kinds below include **writes** — IDENTITY_REGISTER and
        // IDENTITY_REVOKE mutate the identity registry.
        //
        // This node links no RFC-0957 or RFC-0958 verifier, so it cannot
        // authenticate such an authorization and MUST NOT apply the effect.
        // An envelope carrying at least one `Signature` is authenticated by
        // check 10 and proceeds.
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

        // 2. Dispatch by payload kind.
        match envelope.payload_kind {
            k if k == octo_protocol::payload_kind::IDENTITY_RESOLVE => {
                let req = ResolveRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                ResolveHandler::new(self.registry.clone())
                    .handle(&req)
                    .map_err(resolver_error_to_protocol)
            }
            k if k == octo_protocol::payload_kind::IDENTITY_REGISTER => {
                let req = RegisterRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                RegisterHandler::new(
                    self.registry.clone(),
                    self.write_coordinator.clone(),
                    self.chain_id.clone(),
                )
                .handle(&req)
                .await
                .map_err(resolver_error_to_protocol)
            }
            k if k == octo_protocol::payload_kind::IDENTITY_PUBLISH_METHOD => {
                let req = PublishMethodRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                RegisterHandler::new(
                    self.registry.clone(),
                    self.write_coordinator.clone(),
                    self.chain_id.clone(),
                )
                .handle_publication(&req)
                .await
                .map_err(resolver_error_to_protocol)
            }
            k if k == octo_protocol::payload_kind::IDENTITY_REVOKE => {
                let req = RevokeRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                RevokeHandler::new(
                    self.registry.clone(),
                    self.write_coordinator.clone(),
                    self.chain_id.clone(),
                )
                .handle(&req)
                .await
                .map_err(resolver_error_to_protocol)
            }
            k if k == octo_protocol::payload_kind::IDENTITY_RESOLVE_CHAIN => {
                // Mission 0871b-cross-domain-resolution-impl: chain
                // resolution. Handler is async since round-2
                // (`#[async_trait] ResolverBackend`); no cross-network
                // I/O in this mission but the trait signature stays
                // stable for when mission
                // `0870k-transport-request-response` lands. The `.await`
                // here is the visible bit; `LocalResolverBackend` is
                // sync internally but the trait dispatch is async.
                //
                // Mission 0871b-cross-node-forwarding: thread
                // `envelope.envelope_id` as the replay-defense
                // correlation key into the chain response (5-tuple
                // field added in mission T5). Use the cached
                // `self.resolver_backend` (default `LocalResolverBackend`
                // over `self.registry`) — production HA swaps this for
                // `RemoteResolverBackend` once the request/response
                // substrate lands.
                let req = ChainResolveRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                ResolveChainHandler::new(self.resolver_backend.clone())
                    .handle(&req, envelope.envelope_id)
                    .await
                    .map_err(resolver_error_to_protocol)
            }
            k if k == octo_protocol::payload_kind::IDENTITY_RESOLVE_WITH_CHAIN => {
                // Mission 0010-f2-multi-chain-routing: chain-aware
                // resolve. Routes a single resolve request to a
                // specific chain namespace on a multi-chain
                // deployment. Distinct from `IDENTITY_RESOLVE_CHAIN`
                // (chain-of-resolvers, walks `Vec<ResolverHop>`).
                let req = ResolveWithChainRequest::from_borsh(&envelope.payload)
                    .map_err(resolver_error_to_protocol)?;
                ResolveWithChainHandler::new(self.registry.clone())
                    .handle(&req)
                    .map_err(resolver_error_to_protocol)
            }
            _ => Err(ProtocolError::AuthorizationFailed(format!(
                "unsupported payload kind: {:?}",
                envelope.payload_kind
            ))),
        }
    }

    /// Broadcast an `IDENTITY_RESOLVE` announce to the network via the
    /// transport's broadcast channel.
    ///
    /// Phase 1 MVP: announce is a stub `RouterAnnouncePayload`-shaped
    /// envelope body that lists the `IDENTITY_RESOLVE` payload kind as
    /// supported. The full RFC-0870 `RouterAnnouncePayload` extension
    /// shape (per RFC-0871 §Roles and Authorities) lands in mission
    /// 0870-b follow-on.
    pub async fn broadcast_announce(&self) -> Result<usize, TransportError> {
        // Mission 0871e-phase5c: emit canonical RouterAnnouncePayload
        // (replaces the Phase 1 MVP
        // `CIPHEROCTO_IDENTITY_RESOLVER_ANNOUNCE_V1:1_payload_kind`
        // stub bytes).
        // Mission 0959-placeholder-identity-binding: when `identity`
        // is present, derive real `RouterNodeId` + sign HMAC.
        // Mission 0871-phase5-router-dispatch-wiring: use the shared
        // `RouterAnnounceBuilder` (single source of truth — matches
        // `QuotaRouterNode::broadcast_announce` + 3 other specialized
        // nodes).
        use octo_protocol::node::{derive_network_key, NodeAnnounceBuilder, NodeId};
        use octo_protocol::payload_kind::IDENTITY_ANNOUNCE;

        // The node id encodes a fixed 32-byte slot on the wire, so a
        // key of another length has no node id. Refused rather than truncated:
        // the first 32 bytes of two different keys would collide.
        let pk = self
            .config
            .identity
            .as_ref()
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
            .served_payload_kinds(crate::IDENTITY_RESOLVER_PAYLOAD_KINDS.to_vec())
            .build(&network_key);
        // `from_did` carries the raw public key, not the RFC-0010 hash
        // form: the signature verifier reconstructs the verifying key
        // from exactly these 32 bytes.
        let from_did =
            octo_protocol::wire_did(&format!("did:octo:z{}", bs58::encode(pk).into_string()))
                .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let identity = self
            .config
            .identity
            .as_ref()
            .expect("identity presence checked above")
            .clone();
        let bytes = octo_protocol::build_announce_envelope(
            &from_did,
            &from_did,
            IDENTITY_ANNOUNCE,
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

    /// Borrow the registry (mission 0871b-storage-backend test surface).
    #[must_use]
    pub fn registry(&self) -> &Arc<dyn DidRegistry> {
        &self.registry
    }
}

/// Helper: `IdentityResolverNode` -> `Arc<dyn NetworkReceiver>`.
///
/// `IdentityResolverNode` itself is not `NetworkReceiver`-shaped (it's a plain
/// struct). This wrapper implements the trait and delegates to
/// `IdentityResolverNode::handle_envelope`.
struct IdentityResolverNodeReceiver {
    node: Arc<IdentityResolverNode>,
}

#[async_trait]
impl NetworkReceiver for IdentityResolverNodeReceiver {
    async fn on_receive(
        &self,
        payload: &[u8],
        _ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let envelope: NodeEnvelope = borsh::from_slice(payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        self.node
            .handle_envelope(&envelope)
            .await
            .map(|_| ())
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))
    }

    fn name(&self) -> &str {
        "identity-resolver-node"
    }
}

fn self_clone_to_receiver(node: &IdentityResolverNode) -> Arc<dyn NetworkReceiver> {
    // Wrap in Arc — `IdentityResolverNode` is not Clone, so we move the
    // configuration into a new Arc<IdentityResolverNode> for the receiver.
    //
    // The receiver installs the **node's own dispatcher** (RFC-0875 Rule
    // G5.12, second paragraph): its own node id, its own served kinds and
    // its TTL ceiling. The permissive dispatcher it used to install carries
    // no node id, and a receiver with no node id refuses every inbound
    // envelope.
    let arc = Arc::new(IdentityResolverNode {
        config: node.config.clone(),
        registry: node.registry.clone(),
        resolver_backend: node.resolver_backend.clone(),
        write_coordinator: node.write_coordinator.clone(),
        chain_id: node.chain_id.clone(),
        dispatcher: dispatcher_for(node.node_id, node.registry.clone()),
        node_id: node.node_id,
        started: std::sync::atomic::AtomicBool::new(true),
    });
    Arc::new(IdentityResolverNodeReceiver { node: arc })
}

/// RFC-0872: the identity resolver node as a `SpecializedNode`.
///
/// The three identity forms are exposed separately, each bound to the field
/// it travels in (RFC-0872 Rule G1.3): the node id is the key, the
/// signature-form DID is what the envelope carries, and the canonical DID
/// is the operator-facing name. A node with no configured identity has no
/// node id and no DIDs — it cannot announce and cannot answer, which is the
/// fail-closed outcome.
#[async_trait]
impl octo_protocol::node::SpecializedNode for IdentityResolverNode {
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
        crate::IDENTITY_RESOLVER_PAYLOAD_KINDS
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
            .served_payload_kinds(crate::IDENTITY_RESOLVER_PAYLOAD_KINDS.to_vec())
            .build(&network_key))
    }

    async fn handle_payload(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        _payload: &[u8],
    ) -> Result<octo_protocol::NodeEnvelope, octo_protocol::ProtocolError> {
        use octo_protocol::node::build_response_envelope;

        let output = self.handle_envelope(envelope).await?;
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
    use crate::handlers::RevokeRequestBody;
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

    /// The operational signing key the fixture envelopes are signed with.
    ///
    /// RFC-0983 §W9 attaches the node's registry to its dispatcher, so
    /// `check_key_binding` is on the envelope path: an envelope for the
    /// fixture identity must be signed by an unrevoked `envelope-sign`
    /// verification method of that identity's document, not by its root key
    /// (RFC-0979 R2).
    fn operational_signing_key() -> octo_wallet::ed25519_dalek::SigningKey {
        octo_wallet::ed25519_dalek::SigningKey::from_bytes(&[0x5A; 32])
    }

    fn operational_public_key() -> [u8; 32] {
        operational_signing_key().verifying_key().to_bytes()
    }

    /// A root-key proof over `doc`, signed by the fixture identity's root key.
    fn root_authorization(
        identity: &octo_wallet::identity::IdentityKey,
        doc: &DidDocument,
    ) -> octo_ident::DocumentWriteAuthorization {
        let pk = identity
            .public_key_bytes_array()
            .expect("the fixture identity has a 32-byte key");
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let purpose = octo_ident::document_write_purpose();
        octo_ident::register_proof_purpose(purpose);
        let _ = octo_algo_ed25519::install();
        let body = octo_ident::identity_proof_body(
            &purpose,
            &octo_ident::document_write_context(doc),
            &octo_ident::DerivedIdentity::from_public_key(pk),
            algorithm,
        );
        let signature = identity.sign(&body).expect("the root identity signs");
        octo_ident::DocumentWriteAuthorization {
            proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    /// Seed the fixture identity's document with an unrevoked `envelope-sign`
    /// verification method carrying RFC-0983 §W6 provenance.
    fn seed_root_signer(registry: &Arc<dyn DidRegistry>) {
        let root = active_identity();
        let root_pk = root
            .public_key_bytes_array()
            .expect("the fixture identity has a 32-byte key");
        let doc = DidDocument {
            public_key: root_pk,
            revoked: false,
            verification_methods: vec![octo_ident::VerificationMethod::ed25519_derived(
                octo_ident::VerificationMethodId::derive("node-operational-1"),
                operational_public_key(),
                octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
                1,
                octo_ident::CustodyPosture::Software,
            )],
            ..Default::default()
        };
        let authorization = root_authorization(&root, &doc);
        registry
            .register(&root_pk, doc, Some(&authorization))
            .expect("the root-key proof seeds the root signer document");
    }

    /// Register a document for the fixture key `seed` with a real root-key
    /// proof over it, and return the registered public key.
    fn seed_document(registry: &Arc<dyn DidRegistry>, seed: u8) -> [u8; 32] {
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let doc = DidDocument {
            public_key: pk,
            revoked: false,
            ..Default::default()
        };
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        let authorization = octo_ident::DocumentWriteAuthorization {
            proof: octo_algo_ed25519::test_helpers::sample_proof_over(
                seed,
                &octo_ident::document_write_purpose(),
                &octo_ident::document_write_context(&doc),
            ),
        };
        registry
            .register(&pk, doc, Some(&authorization))
            .expect("a root-key proof seeds the registry");
        pk
    }

    /// Attach the fixture's signature authorization to an envelope, signed by
    /// `signer` with `signer_did` naming that key (RFC-0983 §W9).
    fn authorize(envelope: &mut NodeEnvelope, signer: &octo_wallet::ed25519_dalek::SigningKey) {
        use octo_wallet::ed25519_dalek::Signer;
        let preimage = octo_protocol::signature_preimage(
            &envelope.envelope_id,
            envelope.from_did.as_str(),
            &envelope.payload,
        );
        let sig = signer.sign(&preimage);
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(&sig.to_bytes());
        let signer_did =
            octo_protocol::node::signature_did_from_key(&signer.verifying_key().to_bytes());
        envelope.authorization = vec![octo_protocol::authorization::Authorization::Signature {
            signer_did,
            sig: octo_protocol::authorization::Ed25519SignatureBytes(sig_bytes),
        }];
    }

    /// Single-threaded runtime for the async `start()` / announce paths.
    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
    }
    use octo_ident::{DidCodec, DidDocument};

    fn fresh_transport() -> Arc<NodeTransport> {
        let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = vec![];
        Arc::new(NodeTransport::new(senders))
    }

    /// Envelope-level coverage for the payload kinds this node dispatches.
    ///
    /// Added because the routing guard found all five dispatched kinds had no
    /// envelope test: every handler here was tested by direct call, so the
    /// node's own routing was untested.
    ///
    /// A conforming fixture (RFC-0875's fixture contract): addressed to the
    /// node's own node id, live expiry, and a signature authorization under
    /// the fixture key.
    fn envelope_for(kind: octo_protocol::PayloadKindId, payload: Vec<u8>) -> NodeEnvelope {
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
        .expect("envelope");
        authorize(&mut envelope, &operational_signing_key());
        envelope
    }

    /// RFC-0875 Rule G5.10 at this node's consuming-handler boundary. An
    /// envelope whose authorization vector carries no `Signature` passes the
    /// acceptance check set — `verify_all` accepts `Capability` and `Proof` on
    /// presence alone — and would otherwise reach a handler that **writes** to
    /// the identity registry. This node links no RFC-0957 / RFC-0958 verifier,
    /// so it must refuse rather than apply the effect.
    #[tokio::test]
    async fn a_capability_only_envelope_is_refused_before_any_effect() {
        let node = resolver_node();
        let mut envelope = envelope_for(
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            vec![0x01, 0x02, 0x03],
        );
        envelope.authorization = vec![octo_protocol::authorization::Authorization::Capability(
            octo_protocol::authorization::CapabilityToken::from_bytes(vec![0x01, 0x02, 0x03]),
        )];

        let err = node
            .handle_envelope(&envelope)
            .await
            .expect_err("a capability-only envelope must not reach a handler");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "expected AuthorizationFailed, got {err:?}"
        );
    }

    /// A canonical DID derived from a real key, so shape validation passes.
    fn did_for(pk: &[u8; 32]) -> String {
        <octo_ident::CanonicalCodec as octo_ident::DidCodec>::raw_to_wire(
            &octo_ident::CanonicalCodec::mint(pk),
        )
        .expect("wire form")
        .as_str()
        .to_owned()
    }

    /// A register request carrying a real root-key proof over its document.
    fn signed_register_request(seed: u8) -> RegisterRequest {
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let doc = DidDocument {
            public_key: pk,
            revoked: false,
            ..Default::default()
        };
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        let proof = octo_algo_ed25519::test_helpers::sample_proof_over(
            seed,
            &octo_ident::document_write_purpose(),
            &octo_ident::document_write_context(&doc),
        );
        RegisterRequest {
            canonical_did: did_for(&pk),
            public_key: pk,
            revoked: false,
            document_proof: proof,
        }
    }

    /// An in-memory registry with a `ChainFixed`/`METHOD_SET_ONLY` genesis
    /// bound for the default namespace, so RFC-0984 write admission passes.
    fn configured_test_registry() -> Arc<dyn DidRegistry> {
        Arc::new(InMemoryDidRegistry::default().with_chain_config(
            octo_ident::test_helpers::chain_fixed_chain_config(octo_ident::ChainId::default()),
        ))
    }

    /// The node under test, configured with an identity so that it has a
    /// node id (RFC-0875's fixture contract: the node under test MUST be
    /// configured with an identity, so that the node id exists).
    fn resolver_node() -> IdentityResolverNode {
        let node = IdentityResolverNode::new(IdentityResolverNodeConfig {
            transport: fresh_transport(),
            identity: Some(active_identity()),
            registry: Some(configured_test_registry()),
            ..IdentityResolverNodeConfig::default()
        })
        .expect("node");
        seed_root_signer(&node.registry);
        node
    }

    /// Put a DID straight into the node's registry, bypassing the write
    /// coordinator. Setup for the read paths only — the write paths stay on the
    /// envelope and assert their fail-closed refusal.
    fn seed_registry(node: &IdentityResolverNode, seed: u8) -> [u8; 32] {
        seed_document(&node.registry, seed)
    }

    /// Writes are fail-closed without a coordinator. That refusal now has
    /// envelope-level coverage; it was previously reachable only by calling the
    /// handler directly.
    #[tokio::test]
    async fn envelope_register_refuses_without_a_coordinator() {
        let node = resolver_node();
        let req = signed_register_request(0x52);
        let err = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_REGISTER,
                req.to_borsh().expect("borsh"),
            ))
            .await
            .expect_err("no coordinator, so no write");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("coordinator"),
            "the refusal must name the missing coordinator, got: {message}"
        );
    }

    /// An `IDENTITY_PUBLISH_METHOD` envelope decodes its request and reaches
    /// the publication handler: the fail-closed coordinator refusal is the
    /// proof that the dispatch arm, not the unsupported-kind refusal, ran.
    #[tokio::test]
    async fn envelope_publish_method_reaches_the_publication_handler() {
        let node = resolver_node();
        let seed = 0x78;
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let method = octo_ident::VerificationMethod::ed25519_derived(
            octo_ident::VerificationMethodId::derive("operational:envelope-sign:1"),
            octo_algo_ed25519::test_helpers::sample_public_key(0x79),
            octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
            1,
            octo_ident::CustodyPosture::Software,
        );
        let doc = DidDocument {
            public_key: pk,
            revoked: false,
            verification_methods: vec![method.clone()],
            ..Default::default()
        };
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        let proof = octo_algo_ed25519::test_helpers::sample_proof_over(
            seed,
            &octo_ident::document_write_purpose(),
            &octo_ident::document_write_context(&doc),
        );
        let req = PublishMethodRequest {
            canonical_did: did_for(&pk),
            public_key: pk,
            verification_method: method,
            document_proof: proof,
        };
        let err = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_PUBLISH_METHOD,
                req.to_borsh().expect("borsh"),
            ))
            .await
            .expect_err("no coordinator, so no publication");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("publish") && message.contains("coordinator"),
            "the refusal must come from the publication path's missing coordinator, got: {message}"
        );
    }

    /// The revoker's signing key — a fixed seed, so the fixture is the same
    /// on every run.
    fn revoker_signing_key() -> octo_wallet::ed25519_dalek::SigningKey {
        use octo_wallet::ed25519_dalek::SigningKey;
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x31);
        }
        SigningKey::from_bytes(&seed)
    }

    /// A revocation request whose proof verifies.
    ///
    /// The revoker's key derives the target's DID, so the boundary's actor
    /// check passes and the request reaches the coordinator.
    fn signed_revoke_request() -> RevokeRequest {
        use octo_wallet::ed25519_dalek::Signer;
        let revoker_public_key = revoker_signing_key().verifying_key().to_bytes();
        let canonical_did =
            octo_ident::did_forms::canonical_did_from_key(&revoker_public_key).to_string();
        let body = RevokeRequestBody {
            canonical_did: canonical_did.clone(),
            revoker_public_key,
        };
        let context = octo_ident::request_context(
            crate::handlers::registration::REVOKE_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &crate::handlers::registration::revoke_purpose(),
            &context,
            &octo_ident::DerivedIdentity::from_public_key(revoker_public_key),
            algorithm,
        );
        let signature = revoker_signing_key().sign(&to_sign).to_bytes().to_vec();
        RevokeRequest {
            canonical_did,
            revoker_public_key,
            revoker_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    #[tokio::test]
    async fn envelope_revoke_refuses_without_a_coordinator() {
        let node = resolver_node();
        let _pk = seed_registry(&node, 0x53);
        let req = signed_revoke_request();
        let err = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_REVOKE,
                req.to_borsh().expect("borsh"),
            ))
            .await
            .expect_err("no coordinator, so no write");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "expected an authorization failure, got {err:?}"
        );
    }

    #[tokio::test]
    async fn envelope_resolve_chain_reaches_the_chain_handler() {
        let node = resolver_node();
        let pk = seed_registry(&node, 0x54);
        // Empty hops is documented as equivalent to a local resolve.
        let req = ChainResolveRequest {
            target: did_for(&pk),
            hops: Vec::new(),
            ttl_remaining_ms: 5_000,
        };
        let out = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_RESOLVE_CHAIN,
                req.to_borsh().expect("borsh"),
            ))
            .await
            .expect("chain resolve through the envelope");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::IDENTITY_RESOLVE_CHAIN_RESPONSE)
        );
    }

    #[tokio::test]
    async fn envelope_resolve_with_chain_reaches_its_handler() {
        let node = resolver_node();
        let pk = seed_registry(&node, 0x55);
        let req = ResolveWithChainRequest {
            query: did_for(&pk),
            chain_id: "cipherocto-mainnet".to_owned(),
        };
        let out = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_RESOLVE_WITH_CHAIN,
                req.to_borsh().expect("borsh"),
            ))
            .await
            .expect("resolve-with-chain through the envelope");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::IDENTITY_RESOLVE_WITH_CHAIN_RESPONSE)
        );
    }

    #[test]
    fn resolver_node_constructs_and_starts() {
        let transport = fresh_transport();
        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            // `start()` announces the node, and the announce refuses to
            // travel without a bound identity — so a started resolver
            // has one.
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: None,
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        let handle = rt().block_on(node.start()).expect("start should succeed");
        let _ = handle;
    }

    #[test]
    fn resolver_node_rejects_double_start() {
        let transport = fresh_transport();
        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: None,
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        let _ = rt().block_on(node.start());
        let err = rt().block_on(node.start()).unwrap_err();
        assert!(matches!(err, IdentityResolverNodeError::AlreadyStarted));
    }

    #[tokio::test]
    async fn handle_envelope_rejects_unsupported_payload_kind() {
        let transport = fresh_transport();
        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: None,
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        // Build a payload with an unknown payload kind (random 16-byte UUID).
        let unknown_kind = PayloadKindId([0xAB; 16]);
        // A conforming fixture (RFC-0875): the kind is the only thing wrong
        // with it, so the refusal is the served-kind check and nothing else.
        let envelope = envelope_for(unknown_kind, vec![0x01]);
        let err = node.handle_envelope(&envelope).await.unwrap_err();
        // Check 5 precedes check 10, so the refusal is the served-kind
        // refusal — not the authorization refusal the node used to return.
        assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
    }

    #[tokio::test]
    async fn handle_envelope_uses_injected_registry_when_provided() {
        // Mission 0871b-storage-backend TV: `resolve_handler_uses_registry`.
        // Inject a custom registry returning a distinct `public_key`;
        // handler returns THAT key, NOT the placeholder hash.
        let transport = fresh_transport();
        let registry: Arc<dyn DidRegistry> = configured_test_registry();
        // RFC-0983 §W9: the dispatcher carries this registry, so its document
        // for the fixture identity must list an operational signer method.
        seed_root_signer(&registry);
        let custom_pubkey = seed_document(&registry, 0x61);
        let wire_str = did_for(&custom_pubkey);

        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: Some(registry.clone()),
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        let req = ResolveRequest(wire_str.clone());
        let payload = req.to_borsh().unwrap();
        let envelope = envelope_for(octo_protocol::payload_kind::IDENTITY_RESOLVE, payload);
        let out = node
            .handle_envelope(&envelope)
            .await
            .expect("handle should succeed");
        let resp_bytes = out.response_payload.expect("response payload present");
        let resp: crate::handlers::ResolveResponse = borsh::from_slice(&resp_bytes).unwrap();
        assert_eq!(resp.canonical_did, wire_str);
        assert_eq!(resp.public_key, custom_pubkey);
    }

    #[tokio::test]
    async fn handle_envelope_defaults_to_in_memory_registry_when_omitted() {
        // Mission 0871b-storage-backend backward-compat: Phase 1 MVP callers
        // that pre-date the storage substrate still construct a node with no
        // injected registry, and the node defaults to an `InMemoryDidRegistry`.
        // Per RFC-0984 §Selection and RFC-0985 §C11 that default registry has
        // no bound genesis, so a write is refused with `UnconfiguredChain`
        // rather than fabricating a default regime.
        let transport = fresh_transport();
        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: None,
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        let registry = node.registry().clone();
        let root = active_identity();
        let root_pk = root
            .public_key_bytes_array()
            .expect("the fixture identity has a 32-byte key");
        let doc = DidDocument {
            public_key: root_pk,
            revoked: false,
            ..Default::default()
        };
        let authorization = root_authorization(&root, &doc);
        let err = registry
            .register(&root_pk, doc, Some(&authorization))
            .expect_err("an unconfigured chain must refuse the write");
        assert!(
            matches!(
                err,
                octo_ident::DidRegistryError::ChainConfig(
                    octo_ident::ChainConfigError::UnconfiguredChain { .. }
                )
            ),
            "expected UnconfiguredChain from the omitted default registry, got {err:?}"
        );
        // And an unknown DID remains fail-closed: the default registry is
        // empty (and its chain unconfigured, so no signer document can be
        // written to it), so the envelope's signer cannot be bound and the
        // envelope is refused before resolution runs.
        let req = ResolveRequest(did_for(&[0x62u8; 32]));
        let payload = req.to_borsh().unwrap();
        let envelope = envelope_for(octo_protocol::payload_kind::IDENTITY_RESOLVE, payload);
        let err = node
            .handle_envelope(&envelope)
            .await
            .expect_err("an empty default registry cannot resolve");
        assert!(
            matches!(err, ProtocolError::SignerNotBound { .. }),
            "got {err:?}"
        );
        assert_eq!(
            registry
                .resolve(&octo_ident::CanonicalCodec::mint(&[0x62u8; 32]).hash)
                .unwrap(),
            None
        );
    }

    // ---- RFC-0875: the refusals the node's envelope path now makes ----
    //
    // Before the acceptance check set ran, none of these four was possible:
    // the node verified the authorization and nothing else, so an expired,
    // misaddressed, unserved or replayed envelope reached its handler.

    /// An expired envelope is refused as expired (check 4).
    #[tokio::test]
    async fn handle_envelope_refuses_an_expired_envelope() {
        let node = resolver_node();
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct(fixture_node_id()),
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            ResolveRequest(did_for(&[0x54u8; 32]))
                .to_borsh()
                .expect("borsh"),
            vec![],
            next_nonce(),
            0, // expired: the epoch is in the past
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &operational_signing_key());
        let err = node.handle_envelope(&envelope).await.expect_err("expired");
        assert!(matches!(err, ProtocolError::Expired { .. }), "got {err:?}");
    }

    /// An envelope addressed to another node is refused as misaddressed
    /// (check 6).
    #[tokio::test]
    async fn handle_envelope_refuses_a_misaddressed_envelope() {
        let node = resolver_node();
        let mut envelope = NodeEnvelope::build(
            fixture_from_did(),
            RecipientRef::Direct([0xEE; 32]),
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            ResolveRequest(did_for(&[0x54u8; 32]))
                .to_borsh()
                .expect("borsh"),
            vec![],
            next_nonce(),
            live_expiry(),
            VERSION_TAG_V2,
        )
        .expect("envelope");
        authorize(&mut envelope, &operational_signing_key());
        let err = node
            .handle_envelope(&envelope)
            .await
            .expect_err("misaddressed");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// A payload kind the node does not serve is refused (check 5).
    #[tokio::test]
    async fn handle_envelope_refuses_an_unserved_payload_kind() {
        let node = resolver_node();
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
        authorize(&mut envelope, &operational_signing_key());
        let err = node
            .handle_envelope(&envelope)
            .await
            .expect_err("unserved kind");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// The same envelope delivered twice is refused the second time
    /// (check 8).
    #[tokio::test]
    async fn handle_envelope_refuses_a_replayed_envelope_id() {
        let node = resolver_node();
        let pk = seed_registry(&node, 0x56);
        let envelope = envelope_for(
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            ResolveRequest(did_for(&pk)).to_borsh().expect("borsh"),
        );
        node.handle_envelope(&envelope)
            .await
            .expect("the first delivery reaches the handler");
        let err = node
            .handle_envelope(&envelope)
            .await
            .expect_err("the replay is refused");
        assert!(
            matches!(err, ProtocolError::ReplayDetected(_)),
            "got {err:?}"
        );
    }

    /// A node with no identity has no node id, so the acceptance check set
    /// refuses every inbound envelope (RFC-0875 Rule G5.12). The refusal is
    /// the fail-closed outcome, and it names the missing node id.
    #[tokio::test]
    async fn construction_refuses_a_resolver_without_an_identity() {
        // A receiver with no node id refuses every inbound envelope
        // (RFC-0875 Rule G5.12), and Rule G5.12 requires the
        // misconfiguration to be **reported at construction**. So a
        // resolver configured without an identity never reaches the
        // transport at all — the constructor refuses it first.
        let err = match IdentityResolverNode::new(IdentityResolverNodeConfig {
            transport: fresh_transport(),
            ..IdentityResolverNodeConfig::default()
        }) {
            Ok(_) => panic!("a node without an identity must not construct"),
            Err(e) => e,
        };
        assert!(
            matches!(err, IdentityResolverNodeError::MissingIdentity),
            "the construction failure must name the missing identity, got {err:?}"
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
    /// `handle_envelope` returns a `HandlerOutput` carrying a resolved
    /// `ResolveResponse`; `on_receive` maps it to `()`. There is no return
    /// channel on `NetworkReceiver`, so the answer the node just built is
    /// dropped here rather than sent. That is the property a reply-carrying
    /// change has to replace, and until this test existed nothing recorded it.
    #[tokio::test]
    async fn on_receive_accepts_a_conforming_envelope_and_discards_the_reply() {
        let transport = fresh_transport();
        let cfg = IdentityResolverNodeConfig {
            transport: transport.clone(),
            identity: Some(active_identity()),
            network_id: octo_protocol::node::NetworkId([1u8; 32]),
            network_secret: [0x42u8; 32],
            registry: Some(configured_test_registry()),
            write_coordinator: None,
            chain_id: None,
            resolver_backend: None,
        };
        let node = IdentityResolverNode::new(cfg).expect("node");
        let receiver = self_clone_to_receiver(&node);

        let registry = node.registry().clone();
        seed_root_signer(&registry);
        let pk_bytes = seed_document(&registry, 0x63);
        let wire_str = did_for(&pk_bytes);

        // The same envelope through `handle_envelope` DOES produce a reply —
        // so this test is not passing because nothing happened.
        let direct = node
            .handle_envelope(&envelope_for(
                octo_protocol::payload_kind::IDENTITY_RESOLVE,
                ResolveRequest(wire_str.clone()).to_borsh().unwrap(),
            ))
            .await
            .expect("the handler answers");
        assert!(
            direct.response_payload.is_some(),
            "the fixture must reach a handler that builds a reply"
        );

        // A fresh fixture: the envelope id above is now reserved, and check 8
        // would refuse the same id a second time.
        let second = envelope_for(
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            ResolveRequest(wire_str).to_borsh().unwrap(),
        );
        let bytes = borsh::to_vec(&second).expect("the envelope is borsh-encodable");

        receiver
            .on_receive(&bytes, &receive_context())
            .await
            .expect("a conforming envelope is accepted at the seam");
    }

    /// Bytes that are not a borsh `NodeEnvelope` are refused at the seam.
    #[tokio::test]
    async fn on_receive_refuses_bytes_that_are_not_an_envelope() {
        let node = resolver_node();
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
        let node = resolver_node();
        let receiver = self_clone_to_receiver(&node);

        let envelope = envelope_for(PayloadKindId([0xAB; 16]), vec![0x01]);
        // The refusal is typed on the direct path...
        let direct = node
            .handle_envelope(&envelope)
            .await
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
