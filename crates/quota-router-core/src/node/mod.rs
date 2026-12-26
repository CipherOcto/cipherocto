pub mod announce;
pub mod envelope_v2;
pub mod forward;
pub mod gossip;
pub mod handler;
pub mod metrics;
pub mod provider;
pub mod ratelimit;
pub mod request;
pub mod role_binding;
pub mod role_binding_audit;
pub mod role_binding_consumer_audit;
pub mod scorer;
#[cfg(any(test, feature = "test-helpers"))]
pub mod testing;

/// Re-export of the Layer-1 network-key derivation
/// (RFC-0871 §Wallet Node Lifecycle) so mesh tooling does not need a
/// direct `octo-protocol` dependency.
pub use octo_protocol::node::derive_network_key;

use std::sync::{Arc, Mutex};

use octo_protocol::dispatch::{DispatcherConfig, ReferenceDispatcher, ValidationCache};
use octo_protocol::payload_kind::{
    PayloadKindId, CAPABILITY_ANNOUNCE, IDENTITY_ANNOUNCE, QUOTA_CAPACITY_GOSSIP,
    QUOTA_CAPACITY_REQUEST, QUOTA_FORWARD_REJECT, QUOTA_FORWARD_REQUEST, QUOTA_FORWARD_RESPONSE,
    QUOTA_ROUTER_ANNOUNCE, QUOTA_ROUTER_WITHDRAW, REPUTATION_ANNOUNCE, WALLET_ANNOUNCE,
};
use octo_protocol::recipient::RecipientRef;
use octo_time::wall::WallClock;
use octo_transport::node_transport::NodeTransport;
use octo_transport::sender::{NetworkSender, SendContext};

use announce::SignedPayload;
use envelope_v2::{wrap_outbound_envelope, wrap_outbound_envelope_to};
use forward::{ForwardOutcome, ForwardRequestPayload, PendingRequests};
use gossip::{monotonic_now, CapacityGossipPayload, GossipCache};
use provider::{
    LocalProvider, LocalProviderSender, NetworkId, PeerConfig, PeerTrust, ProviderCapacity,
    ProviderConfig, ProviderError, ProviderId, RouterNodeId,
};
use request::{ForwardingConfig, RequestContext, RoutingPolicy};
use scorer::{select_destinations, select_destinations_with_state, Destination, SelectionState};

/// Discriminator byte prepended to every outbound DOT envelope.
///
/// The handler (`QuotaRouterHandler::on_receive`) reads the first byte
/// of an inbound payload and dispatches to the matching `handle_*`
/// method. Every outbound site MUST prepend one of these bytes —
/// otherwise the peer drops the message as "unknown discriminator".
pub const DISC_FORWARD_REQUEST: u8 = 0xC3;
pub const DISC_FORWARD_RESPONSE: u8 = 0xC4;
pub const DISC_FORWARD_REJECT: u8 = 0xC5;
pub const DISC_CAPACITY_GOSSIP: u8 = 0xC6;
pub const DISC_CAPACITY_REQUEST: u8 = 0xC7;
pub const DISC_ROUTER_ANNOUNCE: u8 = 0xCA;
pub const DISC_ROUTER_WITHDRAW: u8 = 0xCB;

/// The eleven payload kinds the router's `New` branch dispatches (RFC-0981
/// D3 and D11).
///
/// This is the construction-supplied `authorization_signature_only_kinds` and
/// `served_kinds` the router's `ReferenceDispatcher` is built with. It is a
/// router-owned constant — D3's set MUST NOT be built into `octo-protocol` and
/// MUST NOT be populated from `ROUTER_SERVED_PAYLOAD_KINDS`, which is the
/// three-kind advertise list rather than the dispatch table.
pub(crate) const ROUTER_DISPATCHED_PAYLOAD_KINDS: [PayloadKindId; 11] = [
    QUOTA_FORWARD_REQUEST,
    QUOTA_FORWARD_RESPONSE,
    QUOTA_FORWARD_REJECT,
    QUOTA_CAPACITY_GOSSIP,
    QUOTA_CAPACITY_REQUEST,
    QUOTA_ROUTER_ANNOUNCE,
    WALLET_ANNOUNCE,
    IDENTITY_ANNOUNCE,
    REPUTATION_ANNOUNCE,
    CAPABILITY_ANNOUNCE,
    QUOTA_ROUTER_WITHDRAW,
];

/// The seven discovery payload kinds (RFC-0982 Rule D9b).
///
/// These are the five announce kinds, capacity gossip and router withdraw.
/// Their envelope ids are reserved in a fenced set of their own, injected
/// into the `ValidationCache` at construction; the four non-discovery kinds
/// (`QUOTA_FORWARD_REQUEST`, `QUOTA_FORWARD_RESPONSE`, `QUOTA_FORWARD_REJECT`
/// and `QUOTA_CAPACITY_REQUEST`) stay in the general seen-id set.
pub(crate) const ROUTER_DISCOVERY_PAYLOAD_KINDS: [PayloadKindId; 7] = [
    QUOTA_ROUTER_ANNOUNCE,
    WALLET_ANNOUNCE,
    IDENTITY_ANNOUNCE,
    REPUTATION_ANNOUNCE,
    CAPABILITY_ANNOUNCE,
    QUOTA_CAPACITY_GOSSIP,
    QUOTA_ROUTER_WITHDRAW,
];

/// TTL ceiling the router's dispatcher enforces on inbound frames.
const ROUTER_DISPATCHER_MAX_TTL_SECS: u64 = 3600;

/// Derive a persistent router identity key seed from the configured node id
/// and network id (RFC-0981 D4b).
///
/// The builder used to draw a fresh `identity_key` from `rand::thread_rng()`
/// inside `build`, so every restart presented a new node id and D4 would
/// refuse the node's own announces. When no explicit
/// [`QuotaRouterNodeBuilder::identity_key`] is supplied, the seed is derived
/// deterministically from the configured node id and network id: the same
/// configuration on a restarted process yields the same signing key and the
/// same derived node id (TV-0981-13). The derived public key replaces
/// `config.node_id`; an operator-supplied `node_id` is the seed, not the id.
fn derive_identity_key_from_seed(seed: &RouterNodeId, network_id: &NetworkId) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"OCTO_ROUTER_PERSISTENT_IDENTITY_KEY_V1");
    hasher.update(&seed.0);
    hasher.update(&network_id.0);
    *hasher.finalize().as_bytes()
}

/// TTL (seconds) applied to outbound announce envelopes.
///
/// An announce is advisory and short-lived on the wire: the *cached*
/// announcement lives for 24 hours (RFC-0871 §Test Vectors TV5), but the
/// envelope carrying it only needs to survive one gossip round.
pub const ANNOUNCE_TTL_SECS: u64 = 60;

/// How long a cached announce stays fresh, in unix-time milliseconds.
///
/// RFC-0871 §Test Vectors TV5: an announce is cached for 24 hours.
pub const ANNOUNCE_CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;

/// How far ahead of this node's clock an announce's `timestamp_ms` may be
/// and still be admitted.
///
/// Without a ceiling on the future, an announce stamped at the maximum
/// never expires: its expiry is `timestamp_ms + TTL`, so a withdrawn peer
/// can be re-inserted for ever by replaying a captured announce.
pub const ANNOUNCE_MAX_SKEW_MS: u64 = 5 * 60 * 1000;

/// Whether an announce's own `timestamp_ms` is inside the window this node
/// will cache: not older than [`ANNOUNCE_CACHE_TTL_MS`] and not further
/// ahead than [`ANNOUNCE_MAX_SKEW_MS`].
///
/// `now_ms` is the **local** clock. The announce is HMAC'd with a
/// network-wide key and its `node_id` is self-asserted, so this is a
/// freshness window and not an authentication check — it bounds how long a
/// captured announce stays usable, and nothing more.
#[must_use]
pub fn announce_is_fresh(timestamp_ms: u64, now_ms: u64) -> bool {
    let not_from_the_future = timestamp_ms <= now_ms.saturating_add(ANNOUNCE_MAX_SKEW_MS);
    let not_too_old = now_ms.saturating_sub(timestamp_ms) <= ANNOUNCE_CACHE_TTL_MS;
    not_from_the_future && not_too_old
}

/// Wrap a serializable payload in a DOT envelope with the given
/// discriminator byte. Wire format: `[discriminator: u8][body: bincode(payload)]`.
///
/// Used by every outbound site so peers can dispatch on the discriminator
/// without trying to interpret bincode framing bytes as message kinds.
pub fn envelope<T: serde::Serialize>(
    discriminator: u8,
    payload: &T,
) -> Result<Vec<u8>, octo_transport::sender::TransportError> {
    let mut out = Vec::with_capacity(1 + 64);
    out.push(discriminator);
    let body = bincode::serialize(payload)
        .map_err(|e| octo_transport::sender::TransportError::EnvelopeConstruction(e.to_string()))?;
    out.extend_from_slice(&body);
    Ok(out)
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouterNodeLifecycle {
    Init = 0x00,
    Bootstrapping = 0x01,
    Discovering = 0x02,
    Active = 0x03,
    Degraded = 0x04,
    Draining = 0x05,
    Terminated = 0x06,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RouterNodeConfig {
    pub node_id: RouterNodeId,
    pub network_id: NetworkId,
    /// Shared secret for the mesh.
    ///
    /// The announce/gossip HMAC key is derived from this secret with
    /// HKDF-Expand, bound to `network_id` (RFC-0871 §Wallet Node
    /// Lifecycle). Deriving the key from the *public* network id
    /// (`blake3(network_id)`) meant anyone who knew the network id
    /// could forge announces, so the secret is mandatory input.
    pub network_secret: [u8; 32],
    pub providers: Vec<ProviderConfig>,
    pub peers: Vec<PeerConfig>,
    pub policy: RoutingPolicy,
    pub forwarding: ForwardingConfig,
    pub gossip_interval: std::time::Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum RouterNodeError {
    #[error("node_id is required")]
    MissingNodeId,
    #[error("network_id is required")]
    MissingNetworkId,
    #[error("network_secret is required to derive the mesh HMAC key")]
    MissingNetworkSecret,
    #[error("no providers configured")]
    NoProviders,
    #[error("no destination supports request")]
    NoProvider,
    #[error("forwarded request was rejected: {0:?}")]
    ForwardRejected(forward::ForwardRejectReason),
    #[error("forwarded request timed out")]
    ForwardTimeout,
    #[error("rate limit exceeded for consumer")]
    RateLimited,
    #[error("provider dispatch failed: {0}")]
    Provider(#[from] ProviderError),
    #[error("transport error: {0}")]
    Transport(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(String),
    /// A named recipient could not be resolved to an addressable peer.
    ///
    /// RFC-0876 Rule G5.19: a sender that addresses an envelope to a
    /// `RecipientRef::Named` slot MUST resolve the name to a node id before
    /// it sends. A name that matches no cached peer resolves to nothing, and
    /// the sender MUST refuse to send rather than deliver to somebody else.
    #[error("named recipient {did} resolves to no known peer, so the envelope was not sent")]
    NamedRecipientUnresolved {
        /// The canonical DID the envelope named.
        did: String,
    },
}

pub struct QuotaRouterNode {
    pub config: RouterNodeConfig,
    pub state: std::sync::Mutex<RouterNodeLifecycle>,
    pub transport: Arc<NodeTransport>,
    /// Cached capacities learned via gossip. Wrapped in `Mutex` so the
    /// inbound handler can merge entries through the `Arc<QuotaRouterNode>`
    /// shared via `Weak`.
    pub gossip_cache: Mutex<GossipCache>,
    /// Discovered/configured peer table. Wrapped in `Mutex` so the
    /// inbound handler can add/remove entries through the
    /// `Arc<QuotaRouterNode>` shared via `Weak`.
    pub peer_cache: Mutex<PeerCache>,
    pub(crate) pending: PendingRequests,
    pub identity_key: [u8; 32],
    /// The admission dispatcher the `New` branch consults before any handler
    /// (RFC-0981 Rule D11). It owns the replay cache, the wall clock and the
    /// `DispatcherConfig` carrying the router's own node id, its dispatched
    /// kinds, and D3's signature-only kind set.
    pub dispatcher: ReferenceDispatcher,
    #[allow(dead_code)]
    primary_provider: Arc<dyn LocalProvider>,
    /// Two node-scoped buckets (RFC-0981 D9a): inbound spend and outbound
    /// `route()`. See [`ratelimit::RateLimiter`].
    pub rate_limiter: std::sync::Mutex<ratelimit::RateLimiter>,
    pub metrics: Option<metrics::QuotaRouterMetrics>,
    /// Live count of in-flight remote forwards. Incremented when a
    /// forward is dispatched, decremented when its oneshot resolves
    /// or the request times out. Used to enforce
    /// `config.forwarding.max_concurrent_forwards` in `route()`.
    pub active_forwards: std::sync::atomic::AtomicUsize,
    /// The relay branch's in-flight set, keyed by request id and valued by
    /// the monotonic second at which the slot expires.
    ///
    /// `route()` bounds its own forwards with `active_forwards` because it
    /// holds a oneshot and learns when the forward resolves. The relay
    /// branch of `handle_forward_request` does not: it sends and returns,
    /// and the outcome arrives later over the mesh. Without a set of its
    /// own the relay would forward without bound, so this is the state that
    /// makes the same `config.forwarding.max_concurrent_forwards` cap apply
    /// to both paths.
    pub relay_forwards: std::sync::Mutex<std::collections::HashMap<[u8; 32], u64>>,
    /// Internal inbound handler. Owned by the node and registered
    /// with `self.transport` by the builder so inbound envelopes
    /// are dispatched into the handler without callers having to
    /// wire it up manually.
    pub(crate) handler: Arc<handler::QuotaRouterHandler>,
}

pub struct PeerCache {
    direct: std::collections::BTreeMap<RouterNodeId, PeerInfo>,
    discovered: std::collections::BTreeMap<RouterNodeId, PeerInfo>,
    max_peers: usize,
}

pub struct PeerInfo {
    pub node_id: RouterNodeId,
    pub trust_level: PeerTrust,
    pub discovered: bool,
    pub last_seen: u64,
    /// Payload kinds the peer announced it serves (RFC-0871 §Node Role).
    ///
    /// Empty for peers learned by configuration rather than by announce.
    pub served_payload_kinds: Vec<octo_protocol::payload_kind::PayloadKindId>,
    /// Unix-time milliseconds of the announce this entry came from.
    pub announced_at_ms: u64,
    /// Unix-time milliseconds after which this announce is stale.
    ///
    /// RFC-0871 §Test Vectors TV5: an announce is cached for 24 hours.
    pub announce_expires_at_ms: u64,
    /// The authenticated sender that inserted this discovered entry
    /// (RFC-0981 FW-0981-2). `None` for configured or announce-derived
    /// entries.
    pub discovered_by: Option<RouterNodeId>,
}

impl PeerInfo {
    fn new(node_id: RouterNodeId, trust_level: PeerTrust, discovered: bool) -> Self {
        Self {
            node_id,
            trust_level,
            discovered,
            last_seen: monotonic_now(),
            served_payload_kinds: Vec::new(),
            announced_at_ms: 0,
            announce_expires_at_ms: 0,
            discovered_by: None,
        }
    }
}

/// The most discovered peers one authenticated sender may insert into
/// [`PeerCache`] (RFC-0981 FW-0981-2).
///
/// A sender that already holds this many discovered entries has its own
/// oldest entry evicted before a new one is inserted, so one sender cannot
/// take over the discovered space even when it fills `max_peers`.
pub const MAX_DISCOVERED_PEERS_PER_SENDER: usize = 16;

impl Default for PeerCache {
    fn default() -> Self {
        Self::new()
    }
}

impl PeerCache {
    pub fn new() -> Self {
        Self::with_max_peers(128)
    }

    pub fn with_max_peers(max_peers: usize) -> Self {
        Self {
            direct: std::collections::BTreeMap::new(),
            discovered: std::collections::BTreeMap::new(),
            max_peers,
        }
    }

    pub fn max_peers(&self) -> usize {
        self.max_peers
    }

    pub fn add_direct(&mut self, node_id: RouterNodeId, _capacities: Vec<ProviderCapacity>) {
        // A new peer may not grow the map past its bound. An announce-derived
        // entry is displaced for it; a configured peer is never displaced, so
        // a full cache of operator-configured peers refuses the new entry
        // instead.
        if !self.direct.contains_key(&node_id) && !self.make_room_for_announce() {
            return;
        }
        // Preserve any announce-derived state (served payload kinds,
        // announcement freshness) already recorded for this peer: a
        // direct-peer upgrade must not wipe the role declaration.
        let entry = self
            .direct
            .entry(node_id)
            .or_insert_with(|| PeerInfo::new(node_id, PeerTrust::Verified, false));
        entry.trust_level = PeerTrust::Verified;
        entry.discovered = false;
    }

    /// Record a peer's announce: the payload kinds it serves and when the
    /// announcement goes stale.
    ///
    /// RFC-0871 §Test Vectors TV5: an announce is cached for 24 hours. An
    /// entry older than that is dropped rather than kept, so a node that
    /// has gone away stops being advertised.
    ///
    /// **The expiry is measured against this node's clock, never against
    /// the announce's own `timestamp_ms`.** The purge used to run with the
    /// announced timestamp as its `now`, so one announce carrying a
    /// timestamp at the maximum purged every announce-derived peer this
    /// node held: the sender chose which peers this node forgot. TV5's
    /// rule — drop an announce whose `timestamp_ms` is more than 24 hours
    /// old — is unchanged; what changed is the clock the comparison runs
    /// against.
    pub fn add_announced(
        &mut self,
        node_id: RouterNodeId,
        served_payload_kinds: &[octo_protocol::payload_kind::PayloadKindId],
        timestamp_ms: u64,
    ) {
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        self.expire_stale_announcements(now_ms);
        if !self.direct.contains_key(&node_id) && !self.make_room_for_announce() {
            // The cache is full of peers this node cannot displace. The
            // announce is dropped rather than grown into: a cap that only
            // applies to some insert paths is not a cap.
            return;
        }
        let entry = self
            .direct
            .entry(node_id)
            .or_insert_with(|| PeerInfo::new(node_id, PeerTrust::Verified, false));
        entry.served_payload_kinds = served_payload_kinds.to_vec();
        entry.announced_at_ms = timestamp_ms;
        entry.announce_expires_at_ms = timestamp_ms.saturating_add(ANNOUNCE_CACHE_TTL_MS);
        entry.last_seen = monotonic_now();
    }

    /// Make room for one new announce-derived peer, or report that none can
    /// be made.
    ///
    /// A **configured** peer is never displaced: the victim is the oldest
    /// announce-derived entry, and only when there is none does a discovered
    /// entry go. The trade is stated rather than hidden — a sender that can
    /// forge announces can still displace announce-derived peers, which is
    /// what the sibling authentication missions own; what this bounds is the
    /// size of the map.
    fn make_room_for_announce(&mut self) -> bool {
        if self.total() < self.max_peers {
            return true;
        }
        let victim = self
            .direct
            .iter()
            .filter(|(_, info)| info.announce_expires_at_ms != 0)
            .min_by_key(|(_, info)| (info.announced_at_ms, info.last_seen))
            .map(|(id, _)| *id)
            .or_else(|| {
                self.discovered
                    .iter()
                    .min_by_key(|(_, info)| info.last_seen)
                    .map(|(id, _)| *id)
            });
        match victim {
            Some(id) => {
                self.remove(id);
                true
            }
            None => false,
        }
    }

    /// The node id whose canonical DID is `domain` (RFC-0872 §Algorithms A4).
    ///
    /// The join runs in the forward direction: the cache holds node ids, and
    /// the canonical DID of a node id is derived locally. The reverse is
    /// not computable — the canonical DID is a hash — which is exactly why
    /// the cache is keyed on the node id and this helper exists.
    ///
    /// A domain that names no cached peer resolves to `None`: the router
    /// then has no addressable peer for it, and a request addressed to an
    /// unknown domain is not forwarded to anyone.
    #[must_use]
    pub fn node_id_for_domain(&self, domain: &octo_protocol::WireDid) -> Option<RouterNodeId> {
        self.node_id_for_named(domain)
    }

    /// The node id whose canonical DID is `did` — the sender-side resolution
    /// of a `RecipientRef::Named` slot (RFC-0876 Rule G5.19).
    ///
    /// This is the same forward join as [`Self::node_id_for_domain`]: the
    /// cache holds node ids, and the canonical DID of a node id is derived
    /// locally, so a named recipient is resolved by comparing the named
    /// canonical DID against the canonical DIDs derived from the cached node
    /// ids.
    ///
    /// A name that matches no cached peer resolves to `None`. The sender then
    /// has no addressable peer for it and MUST refuse to send (RFC-0876 Rule
    /// G5.19) rather than deliver to somebody else.
    #[must_use]
    pub fn node_id_for_named(&self, did: &octo_protocol::WireDid) -> Option<RouterNodeId> {
        self.direct
            .keys()
            .chain(self.discovered.keys())
            .find(|node_id| octo_protocol::node::canonical_did_from_key(node_id.as_bytes()) == *did)
            .copied()
    }

    /// The canonical DID of a cached peer (RFC-0872 §Algorithms A2).
    ///
    /// The operator-facing name of a peer, derived from its node id. It is
    /// the form a `RecipientRef::Domain` slot carries.
    #[must_use]
    pub fn canonical_did_for(&self, node_id: &RouterNodeId) -> Option<octo_protocol::WireDid> {
        self.direct
            .contains_key(node_id)
            .then(|| octo_protocol::node::canonical_did_from_key(node_id.as_bytes()))
            .or_else(|| {
                self.discovered
                    .contains_key(node_id)
                    .then(|| octo_protocol::node::canonical_did_from_key(node_id.as_bytes()))
            })
    }

    /// The trust level currently held for `node_id`, if it is cached.
    #[must_use]
    pub fn trust_level(&self, node_id: &RouterNodeId) -> Option<PeerTrust> {
        self.direct
            .get(node_id)
            .map(|p| p.trust_level.clone())
            .or_else(|| self.discovered.get(node_id).map(|p| p.trust_level.clone()))
    }

    /// The payload kinds a cached peer announced it serves.
    #[must_use]
    pub fn served_payload_kinds(
        &self,
        node_id: &RouterNodeId,
    ) -> &[octo_protocol::payload_kind::PayloadKindId] {
        self.direct
            .get(node_id)
            .map(|p| p.served_payload_kinds.as_slice())
            .unwrap_or(&[])
    }

    /// Drop announce-derived entries whose announcement has expired.
    fn expire_stale_announcements(&mut self, now_ms: u64) {
        self.direct.retain(|_, info| {
            info.announce_expires_at_ms == 0 || info.announce_expires_at_ms > now_ms
        });
    }

    pub fn try_add(&mut self, node_id: RouterNodeId) {
        self.insert_discovered(None, node_id);
    }

    /// Insert `peer_id` as an unauthenticated discovered peer attributed to
    /// `sender_id` (RFC-0981 FW-0981-2).
    pub fn try_add_from(&mut self, sender_id: RouterNodeId, peer_id: RouterNodeId) {
        self.insert_discovered(Some(sender_id), peer_id);
    }

    fn insert_discovered(&mut self, sender_id: Option<RouterNodeId>, node_id: RouterNodeId) {
        if self.direct.contains_key(&node_id) || self.discovered.contains_key(&node_id) {
            return;
        }
        // Per-sender bound: evict this sender's own oldest entry before it can
        // hold more than `MAX_DISCOVERED_PEERS_PER_SENDER` entries.
        if let Some(sender) = sender_id {
            let owned = self
                .discovered
                .iter()
                .filter(|(_, info)| info.discovered_by == Some(sender))
                .count();
            if owned >= MAX_DISCOVERED_PEERS_PER_SENDER {
                if let Some(victim) = self
                    .discovered
                    .iter()
                    .filter(|(_, info)| info.discovered_by == Some(sender))
                    .min_by_key(|(_, info)| info.last_seen)
                    .map(|(k, _)| *k)
                {
                    self.discovered.remove(&victim);
                }
            }
        }
        if self.total() >= self.max_peers {
            if let Some(oldest) = self
                .discovered
                .iter()
                .min_by_key(|(_, info)| info.last_seen)
                .map(|(k, _)| *k)
            {
                self.discovered.remove(&oldest);
            }
        }
        let mut entry = PeerInfo::new(node_id, PeerTrust::Untrusted, true);
        entry.discovered_by = sender_id;
        self.discovered.insert(node_id, entry);
    }

    pub fn remove(&mut self, node_id: RouterNodeId) {
        self.direct.remove(&node_id);
        self.discovered.remove(&node_id);
    }

    pub fn total(&self) -> usize {
        self.direct.len() + self.discovered.len()
    }

    pub fn direct_ids(&self) -> Vec<RouterNodeId> {
        self.direct.keys().copied().collect()
    }
}

impl QuotaRouterNode {
    pub fn builder() -> QuotaRouterNodeBuilder {
        QuotaRouterNodeBuilder::default()
    }

    pub async fn receive(
        &self,
        payload: &[u8],
        ctx: &octo_transport::receiver::ReceiveContext,
    ) -> Result<(), octo_transport::sender::TransportError> {
        self.transport.dispatch(payload, ctx).await
    }

    /// Register an additional inbound receiver on the underlying
    /// transport. Used by the e2e test harness after swapping
    /// `node.transport` to an in-process implementation — the
    /// builder-registered handler stays attached to the OLD transport
    /// and must be re-attached to the new one. Production code paths
    /// do not need this method because they construct the transport
    /// once and never replace it.
    pub fn register_receiver(&self, receiver: Arc<dyn octo_transport::receiver::NetworkReceiver>) {
        self.transport.register_receiver(receiver);
    }

    /// Re-register the internal `QuotaRouterHandler` on the current
    /// `node.transport`. The builder registers the handler on the
    /// transport at construction time; if the transport is later
    /// swapped (e.g. the e2e harness swapping in an `InProcessSender`-
    /// backed transport), the handler remains attached to the OLD
    /// transport. Calling this method re-attaches it to the current
    /// transport. Production code paths never swap the transport.
    pub fn reattach_internal_handler(&self) {
        self.transport.register_receiver(
            self.handler.clone() as Arc<dyn octo_transport::receiver::NetworkReceiver>
        );
    }

    /// Temporarily clear the handler's back-reference so the inner
    /// `Arc<QuotaRouterNode>` becomes uniquely owned. Callers must
    /// follow up with `restore_handler_back_ref(...)` once mutation
    /// is done so inbound dispatch still resolves the node.
    ///
    /// This is a test-only escape hatch — production code does not
    /// need to mutate the node post-construction because it sets up
    /// all state through the builder.
    pub fn release_handler_back_ref(&self) -> std::sync::Weak<QuotaRouterNode> {
        self.handler.release_back_ref()
    }

    /// Restore the handler's back-reference after
    /// `release_handler_back_ref`. Pass back the weak returned by
    /// the release call.
    pub fn restore_handler_back_ref(&self, weak: std::sync::Weak<QuotaRouterNode>) {
        self.handler.restore_back_ref(weak);
    }

    pub fn peer_count(&self) -> usize {
        // Peer table sources, potentially overlapping:
        //   1. `config.peers` — populated by the builder and by
        //      `add_peer` (which mirrors into `peer_cache.direct`).
        //   2. `peer_cache.discovered` — populated by gossip when a
        //      previously-unknown peer announces itself.
        //   3. `peer_cache.direct` — runtime entries added via
        //      `add_peer` (also in `config.peers`) and via
        //      `handle_router_announce` (peer cache only, NOT in
        //      `config.peers`).
        // To avoid double-counting we sum the disjoint sources:
        //   - `config.peers` (the configured set)
        //   - `peer_cache.discovered.len()` (the gossip-discovered set)
        //   - `peer_cache.direct` entries whose node_id is NOT in
        //     `config.peers` (announce-added set).
        let cache = self.peer_cache.lock().unwrap();
        let mut count = self.config.peers.len() + cache.discovered.len();
        let configured: std::collections::BTreeSet<RouterNodeId> =
            self.config.peers.iter().map(|p| p.node_id).collect();
        for id in cache.direct.keys() {
            if !configured.contains(id) {
                count += 1;
            }
        }
        count
    }

    /// Set the lifecycle state. Public for bootstrap/init flows that
    /// mutate the node post-construction without holding a unique
    /// reference. Used by `build_with_bootstrap` after staging peers.
    pub fn set_lifecycle(&self, next: RouterNodeLifecycle) {
        *self.state.lock().unwrap() = next;
    }

    pub fn local_provider_models(&self) -> Vec<String> {
        self.config
            .providers
            .iter()
            .flat_map(|p| p.models.iter().cloned())
            .collect()
    }

    pub fn add_peer(&mut self, peer: PeerConfig) {
        self.peer_cache
            .lock()
            .unwrap()
            .add_direct(peer.node_id, vec![]);
        self.config.peers.push(peer);
    }

    /// Admit one relay forward, or refuse when the cap is already reached.
    ///
    /// The relay branch sends and returns, so nothing tells this node when a
    /// relayed request resolves. A slot therefore lives until the request's
    /// outcome arrives over the mesh (see [`Self::release_relay_forward`]) or
    /// until `forward_timeout` elapses, whichever comes first — which is the
    /// same bound `route()` gives its own forwards.
    ///
    /// `now_secs` is injected rather than read here, so the expiry is
    /// testable without sleeping. Expired slots are purged before the cap is
    /// read, so a forward whose outcome never arrives cannot hold a slot for
    /// ever, and the map stays bounded by the cap.
    pub fn try_admit_relay_forward(&self, request_id: [u8; 32], now_secs: u64) -> bool {
        let timeout = self.config.forwarding.forward_timeout.as_secs().max(1);
        let cap = self.config.forwarding.max_concurrent_forwards as usize;
        let mut live = self.relay_forwards.lock().unwrap();
        live.retain(|_, deadline| *deadline > now_secs);
        if live.len() >= cap {
            return false;
        }
        live.insert(request_id, now_secs.saturating_add(timeout));
        true
    }

    /// Free a relay forward's slot when its outcome arrives.
    ///
    /// A no-op for a request this node did not relay, which is what makes it
    /// safe to call on every response and reject: outcomes are broadcast, so
    /// a node sees outcomes for requests it never relayed.
    pub fn release_relay_forward(&self, request_id: [u8; 32]) {
        self.relay_forwards.lock().unwrap().remove(&request_id);
    }

    pub fn select_destinations(
        &self,
        request: &RequestContext,
        local_providers: &[ProviderCapacity],
        peer_capabilities: &[(RouterNodeId, Vec<ProviderCapacity>)],
        policy: &RoutingPolicy,
    ) -> Vec<Destination> {
        select_destinations(request, local_providers, peer_capabilities, policy)
    }

    pub fn select_destinations_with_state(
        &self,
        request: &RequestContext,
        local_providers: &[ProviderCapacity],
        peer_capabilities: &[(RouterNodeId, Vec<ProviderCapacity>)],
        policy: &RoutingPolicy,
    ) -> SelectionState {
        select_destinations_with_state(request, local_providers, peer_capabilities, policy)
    }

    pub fn pending_origin(&self, request_id: [u8; 32]) -> Option<RouterNodeId> {
        self.pending.origin(request_id)
    }

    /// The sender's resolution obligation (RFC-0876 Rule G5.19).
    ///
    /// A sender that addresses an envelope to a `RecipientRef::Named` slot
    /// MUST resolve the name to a node id before it sends. The resolution
    /// compares the named canonical DID against the canonical DIDs derived
    /// from the cached peers' node ids.
    ///
    /// A name that matches no cached peer resolves to nothing, and the sender
    /// MUST refuse to send: the envelope is returned as an error rather than
    /// delivered to somebody else.
    pub fn resolve_named_recipient(
        &self,
        did: &octo_protocol::WireDid,
    ) -> Result<RouterNodeId, RouterNodeError> {
        let cache = self.peer_cache.lock().unwrap();
        cache
            .node_id_for_named(did)
            .ok_or_else(|| RouterNodeError::NamedRecipientUnresolved {
                did: did.as_str().to_string(),
            })
    }

    /// Resolve an envelope's recipient to an addressable peer.
    ///
    /// A `Named` slot is resolved under RFC-0876 Rule G5.19 and refuses when
    /// the name is unknown. A `Domain` slot keeps its fan-out meaning: it
    /// resolves to the cached peer whose canonical DID it names, and to
    /// `None` when no cached peer answers to it. The other forms name no
    /// peer and resolve to `None`.
    pub fn resolve_recipient(
        &self,
        recipient: &RecipientRef,
    ) -> Result<Option<RouterNodeId>, RouterNodeError> {
        match recipient {
            RecipientRef::Named(did) => self.resolve_named_recipient(did).map(Some),
            RecipientRef::Domain(did) => {
                Ok(self.peer_cache.lock().unwrap().node_id_for_domain(did))
            }
            RecipientRef::Direct(_) | RecipientRef::Broadcast => Ok(None),
        }
    }

    pub fn primary_provider_id(&self) -> ProviderId {
        ProviderId(
            *blake3::hash(
                format!(
                    "{}|{}",
                    self.config.providers[0].name,
                    hex::encode(self.config.node_id.0)
                )
                .as_bytes(),
            )
            .as_bytes(),
        )
    }

    pub fn build_capacity_gossip(&self) -> CapacityGossipPayload {
        let capacities: Vec<ProviderCapacity> = self
            .config
            .providers
            .iter()
            .map(|p| ProviderCapacity::from_config(p, self.config.node_id))
            .collect();
        let known_peers: Vec<RouterNodeId> = self
            .peer_cache
            .lock()
            .unwrap()
            .direct_ids()
            .into_iter()
            .take(32)
            .collect();
        let mut payload = CapacityGossipPayload {
            sender_id: self.config.node_id,
            timestamp: monotonic_now(),
            capacities,
            known_peers,
            hmac: [0u8; 32],
        };
        payload.hmac = payload.compute_hmac(&self.network_key());
        payload
    }

    pub fn request_capacity_from(&self, peer_id: RouterNodeId) {
        let _ = peer_id;
    }

    pub async fn broadcast_gossip(&self) -> Result<usize, octo_transport::sender::TransportError> {
        let gossip = self.build_capacity_gossip();
        let payload_body = bincode::serialize(&gossip).map_err(|e| {
            octo_transport::sender::TransportError::EnvelopeConstruction(e.to_string())
        })?;
        let payload = wrap_outbound_envelope(
            &self.identity_key,
            &self.config.network_id,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            payload_body,
            60,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .map_err(|e| octo_transport::sender::TransportError::EnvelopeConstruction(e.to_string()))?;
        if let Some(m) = &self.metrics {
            m.add_gossip_bytes(payload.len());
        }
        let ctx = SendContext::default();
        Ok(self.transport.broadcast(&payload, &ctx).await)
    }

    pub async fn broadcast_announce(
        &self,
    ) -> Result<usize, octo_transport::sender::TransportError> {
        let announce =
            announce::RouterAnnounceBuilder::new(self.config.node_id, self.config.network_id)
                .supported_models(self.local_provider_models())
                .capacities(
                    self.config
                        .providers
                        .iter()
                        .map(|p| ProviderCapacity::from_config(p, self.config.node_id))
                        .collect(),
                )
                // The router advertises a default pricing policy. Drain = 0
                // (rate-limit-only) until the economic policy module lands.
                .pricing_policy(Some(announce::PricingPolicy::default()))
                .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
                .build(&self.network_key());
        // The announce body is borsh-encoded (RFC-0871 §Algorithms) — one
        // codec for one struct. It used to be bincode here and JSON in the
        // four specialized nodes, which is how the same payload ended up
        // with three different wire forms.
        let payload_body = borsh::to_vec(&announce).map_err(|e| {
            octo_transport::sender::TransportError::EnvelopeConstruction(e.to_string())
        })?;
        let payload = wrap_outbound_envelope(
            &self.identity_key,
            &self.config.network_id,
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            payload_body,
            ANNOUNCE_TTL_SECS,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .map_err(|e| octo_transport::sender::TransportError::EnvelopeConstruction(e.to_string()))?;
        if let Some(m) = &self.metrics {
            m.add_gossip_bytes(payload.len());
        }
        let ctx = SendContext::default();
        Ok(self.transport.broadcast(&payload, &ctx).await)
    }

    /// The mesh HMAC key for this node.
    ///
    /// Derived from the configured shared secret with HKDF-Expand, bound
    /// to the network id (RFC-0871 §Wallet Node Lifecycle). Deriving it
    /// from public data would let anyone who knew the network id forge
    /// announces and gossip.
    fn network_key(&self) -> [u8; 32] {
        octo_protocol::node::derive_network_key(
            &self.config.network_secret,
            &self.config.network_id,
        )
        .unwrap_or_default()
    }

    pub async fn route(
        &self,
        context: &RequestContext,
        payload: &[u8],
    ) -> Result<Vec<u8>, RouterNodeError> {
        let started = std::time::Instant::now();
        // Sweep first, on every path: an entry whose `route()` future was
        // dropped by its caller is removed by no exit path, so without a
        // sweep here it would occupy the registry for the life of the
        // process. The window is the same `forward_timeout` the remote
        // branch waits for.
        self.pending.evict_expired(
            monotonic_now(),
            self.config.forwarding.forward_timeout.as_secs(),
        );
        // D9a: this is the outbound route() limiter, a separate node-scoped
        // bucket from the inbound spend bucket so an inbound flood cannot
        // rate-limit the node's own local forwarding.
        if !self.rate_limiter.lock().unwrap().check_outbound() {
            if let Some(m) = &self.metrics {
                m.record_outcome("rate_limited");
            }
            return Err(RouterNodeError::RateLimited);
        }

        let local: Vec<ProviderCapacity> = self
            .config
            .providers
            .iter()
            .map(|p| ProviderCapacity::from_config(p, self.config.node_id))
            .collect();
        let peer_caps = self.gossip_cache.lock().unwrap().snapshot();
        let effective_policy = context
            .policy_override
            .as_ref()
            .unwrap_or(&self.config.policy);
        let destinations = self.select_destinations(context, &local, &peer_caps, effective_policy);
        if destinations.is_empty() {
            if let Some(m) = &self.metrics {
                m.record_outcome("no_provider");
            }
            return Err(RouterNodeError::NoProvider);
        }

        let outcome_label: &'static str;
        let result = match &destinations[0] {
            Destination::Local { provider, .. } => {
                outcome_label = "local_success";
                self.primary_provider
                    .completion(&context.model, payload, provider)
                    .await
                    .map_err(RouterNodeError::Provider)
            }
            Destination::Remote { peer_id, .. } => {
                // RFC-0876 Rule G5.19: the forward envelope names its
                // recipient by canonical DID, and the sender resolves that
                // name to a node id before it delivers. A name that
                // resolves to no cached peer is **not** forwarded — the
                // sender has no node it may deliver to, and delivering to
                // somebody else is what the rule forbids.
                let destination_did =
                    octo_protocol::node::canonical_did_from_key(peer_id.as_bytes());
                let resolved_peer = match self.resolve_named_recipient(&destination_did) {
                    Ok(node_id) => node_id,
                    Err(e) => {
                        if let Some(m) = &self.metrics {
                            m.record_outcome("named_recipient_unresolved");
                        }
                        return Err(e);
                    }
                };
                // Concurrent-forward gate. If we've hit the configured
                // cap, refuse the forward rather than queuing — keeps the
                // in-flight set bounded so backpressure is observable to
                // callers. Pre-check (load) is a hint; the post-add
                // fetch_add ensures the counter is correct under races.
                if self
                    .active_forwards
                    .load(std::sync::atomic::Ordering::SeqCst)
                    >= self.config.forwarding.max_concurrent_forwards as usize
                {
                    if let Some(m) = &self.metrics {
                        m.record_outcome("rate_limited");
                    }
                    return Err(RouterNodeError::RateLimited);
                }
                self.active_forwards
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                // RFC-0982 Rule D7: the originating node derives
                // `request_id` from a CSPRNG as 32 bytes. The previous
                // derivation hashed the caller-supplied `consumer_id` with a
                // one-second clock, so any mesh member could guess or replay
                // it and complete or deny an in-flight forward. D7b binds
                // this derivation to the originating node only: a relay
                // preserves the id unchanged.
                let request_id = {
                    use rand::TryRngCore as _;
                    let mut id = [0u8; 32];
                    rand::rngs::OsRng
                        .try_fill_bytes(&mut id)
                        .expect("OS CSPRNG must be available");
                    id
                };
                let mut fwd = ForwardRequestPayload {
                    request_id,
                    network_id: self.config.network_id,
                    context: context.clone(),
                    payload: payload.to_vec(),
                    ttl: self.config.forwarding.max_ttl,
                    origin_node: self.config.node_id,
                    hop_count: 0,
                    created_at: monotonic_now(),
                    hmac: [0u8; 32],
                };
                fwd.hmac = fwd.compute_hmac(&self.network_key());
                let (tx, rx) = tokio::sync::oneshot::channel();
                self.pending.insert(request_id, tx, self.config.node_id);
                let fwd_body = bincode::serialize(&fwd)
                    .map_err(|e| RouterNodeError::Serialization(e.to_string()))?;
                // The envelope's wire lifetime is measured in seconds while
                // `max_ttl` is a hop budget. Give a zero-hop forward a
                // one-second wire lifetime so it reaches the receiver, whose
                // `handle_forward_request` refuses `ttl == 0` with a
                // `TtlExpired` reject (RFC-0870 §Algorithms, Test Vector 2)
                // instead of expiring at admission and leaving the origin to
                // time out.
                let fwd_bytes = wrap_outbound_envelope_to(
                    &self.identity_key,
                    &self.config.network_id,
                    octo_protocol::recipient::RecipientRef::Named(destination_did.clone()),
                    octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
                    fwd_body,
                    u64::from(self.config.forwarding.max_ttl).max(1),
                    octo_time::wall::SystemClock.unix_millis(),
                )
                .map_err(|e| RouterNodeError::Serialization(e.to_string()))?;
                if let Some(m) = &self.metrics {
                    m.active_forwards.inc();
                }
                // The envelope goes to the one peer the name resolved to,
                // and to no other peer (RFC-0876 Rule G5.19). When the
                // transport cannot address that peer the send fails
                // closed: the fan-out is not a fallback, because the
                // fan-out delivers to peers the rule does not name.
                let send_result = self
                    .transport
                    .send_to_peer(&fwd_bytes, &SendContext::default(), resolved_peer.0)
                    .await;
                if let Err(e) = send_result {
                    self.pending.cancel(request_id);
                    if let Some(m) = &self.metrics {
                        m.active_forwards.dec();
                        m.record_outcome("send_failed");
                    }
                    self.active_forwards
                        .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    return Err(RouterNodeError::Transport(e.to_string()));
                }
                let outcome =
                    tokio::time::timeout(self.config.forwarding.forward_timeout, rx).await;
                // Every exit path releases the entry. `complete` and `reject`
                // already removed theirs, so this is a no-op on the two
                // resolved branches; the timeout branch is the one that used
                // to leave the entry — and its oneshot sender — in the map
                // for the life of the process.
                self.pending.cancel(request_id);
                if let Some(m) = &self.metrics {
                    m.active_forwards.dec();
                }
                self.active_forwards
                    .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                match outcome {
                    Ok(Ok(ForwardOutcome::Completed(bytes))) => {
                        outcome_label = "remote_success";
                        Ok(bytes)
                    }
                    Ok(Ok(ForwardOutcome::Rejected(_))) => {
                        outcome_label = "rejected";
                        Err(RouterNodeError::ForwardRejected(
                            forward::ForwardRejectReason::NoProvider,
                        ))
                    }
                    Ok(Ok(ForwardOutcome::Timeout)) | Ok(Err(_)) | Err(_) => {
                        outcome_label = "timeout";
                        Err(RouterNodeError::ForwardTimeout)
                    }
                }
            }
        };

        if let Some(m) = &self.metrics {
            m.observe_forwarding_latency(started.elapsed().as_secs_f64());
            m.record_outcome(outcome_label);
        }
        result
    }

    pub async fn build_with_bootstrap(
        config: RouterNodeConfig,
        bootstrap: QuotaRouterBootstrap,
    ) -> Result<Arc<QuotaRouterNode>, RouterNodeError> {
        let mut builder = QuotaRouterNode::builder()
            .node_id(config.node_id)
            .network_id(config.network_id)
            .network_secret(config.network_secret)
            .policy(config.policy)
            .forwarding(config.forwarding)
            .gossip_interval(config.gossip_interval);
        for p in &config.providers {
            builder = builder.provider(p.clone());
        }

        // Stage peers on the builder before invoking `build()`. The
        // builder returns an `Arc<QuotaRouterNode>` whose inner value
        // is shared with the handler's Weak back-pointer, so we cannot
        // mutate fields via `Arc::get_mut` (the Weak blocks it). All
        // peer additions therefore happen up-front here.
        if let Some(seed_path) = bootstrap.seed_list_path.as_ref() {
            if let Ok(seed_envelope) = load_seed_envelope(seed_path) {
                let bootstrap_cfg = octo_transport::bootstrap::BootstrapConfig {
                    node_id: config.node_id.0,
                    node_pubkey: [0u8; 32],
                    bootstrap_timeout: bootstrap.timeout,
                    min_responses: 0,
                    max_retries: 1,
                    ..Default::default()
                };
                let mut orch = octo_transport::bootstrap::BootstrapOrchestrator::new(
                    seed_envelope.clone(),
                    bootstrap_cfg,
                );

                // Run the orchestrator to validate the seed list and
                // attempt to collect responses from bootstrap nodes.
                // On success, use the response peer entries. On failure
                // (e.g. bootstrap nodes unreachable), fall back to the
                // seed list entries directly.
                let peer_configs = match orch.discover_peers(&dummy_transport(), 256).await {
                    Ok(responses) if !responses.is_empty() => {
                        // Build peer configs from bootstrap responses
                        let mut configs = Vec::new();
                        for resp in &responses {
                            for entry in &resp.peer_entries {
                                let hash = blake3::hash(&entry.peer_id);
                                let peer_bytes = hash.as_bytes();
                                let mut node_id = [0u8; 32];
                                node_id.copy_from_slice(&peer_bytes[..32]);
                                if let Ok(endpoint) =
                                    entry.multiaddr.parse::<std::net::SocketAddr>()
                                {
                                    configs.push(PeerConfig {
                                        node_id: RouterNodeId(node_id),
                                        endpoint,
                                        trust_level: PeerTrust::Trusted,
                                    });
                                }
                            }
                        }
                        configs
                    }
                    _ => {
                        // Fallback: parse seed list entries directly
                        let mut configs = Vec::new();
                        for entry in &seed_envelope.peers {
                            if let Ok(endpoint) = entry.multiaddr.parse::<std::net::SocketAddr>() {
                                let hash = blake3::hash(entry.peer_id.as_bytes());
                                let peer_bytes = hash.as_bytes();
                                let mut node_id = [0u8; 32];
                                node_id.copy_from_slice(&peer_bytes[..32]);
                                configs.push(PeerConfig {
                                    node_id: RouterNodeId(node_id),
                                    endpoint,
                                    trust_level: PeerTrust::Trusted,
                                });
                            }
                        }
                        configs
                    }
                };

                for cfg in peer_configs {
                    builder = builder.peer(cfg);
                }
            }
        }

        for peer in &bootstrap.static_peers {
            builder = builder.peer(peer.clone());
        }

        let node = builder.build()?;
        // Promote lifecycle state based on the configured peer count.
        // The `state` field is pub but mutating through Arc would require
        // deref-mut which Rust does not implement; expose a setter that
        // goes through interior mutability instead.
        let next_state = if node.peer_count() >= bootstrap.min_peers {
            RouterNodeLifecycle::Active
        } else {
            RouterNodeLifecycle::Discovering
        };
        node.set_lifecycle(next_state);
        Ok(node)
    }
}

fn load_seed_envelope(
    path: &std::path::Path,
) -> Result<octo_network::mon::bootstrap::SeedListEnvelope, RouterNodeError> {
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes)
        .map_err(|e| RouterNodeError::Serialization(format!("seed list: {e}")))
}

/// Create a minimal `NodeTransport` for bootstrap orchestrator calls.
/// The orchestrator uses direct TCP connections for seed communication
/// and does not route through the transport, so this only needs to
/// satisfy the type signature.
fn dummy_transport() -> octo_transport::node_transport::NodeTransport {
    use octo_transport::sender::NetworkSender;
    struct DummySender;
    #[async_trait::async_trait]
    impl NetworkSender for DummySender {
        async fn send(
            &self,
            _: &[u8],
            _: &octo_transport::sender::SendContext,
        ) -> Result<(), octo_transport::sender::TransportError> {
            Ok(())
        }
        fn name(&self) -> &str {
            "dummy"
        }
        fn is_healthy(&self) -> bool {
            true
        }
    }
    octo_transport::node_transport::NodeTransport::new(vec![std::sync::Arc::new(DummySender)])
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct QuotaRouterBootstrap {
    pub seed_list_path: Option<std::path::PathBuf>,
    pub static_peers: Vec<PeerConfig>,
    pub timeout: std::time::Duration,
    pub min_peers: usize,
}

pub struct QuotaRouterNodeBuilder {
    node_id: Option<RouterNodeId>,
    network_id: Option<NetworkId>,
    /// Shared secret the mesh HMAC key is derived from.
    network_secret: Option<[u8; 32]>,
    providers: Vec<ProviderConfig>,
    peers: Vec<PeerConfig>,
    policy: RoutingPolicy,
    forwarding: ForwardingConfig,
    gossip_interval: std::time::Duration,
    /// Optional `LocalProvider` injected for tests instead of the default
    /// `HttpLocalProvider`. The handler and node both receive this
    /// provider so inbound dispatch reaches it.
    primary_provider_override: Option<Arc<dyn LocalProvider>>,
    /// Optional caller-provided transport. When set, the builder uses
    /// this transport instead of the auto-constructed one wrapping
    /// `LocalProviderSender` placeholders. The handler is registered on
    /// this transport during build, so the caller does not need to
    /// swap transports post-build.
    transport_override: Option<Arc<NodeTransport>>,
    /// Persistent identity key seed (RFC-0981 D4b). When absent the builder
    /// derives a deterministic, persistent seed from the configured `node_id`
    /// and `network_id` rather than drawing a fresh key from `thread_rng` per
    /// process.
    identity_key: Option<[u8; 32]>,
}

impl Default for QuotaRouterNodeBuilder {
    fn default() -> Self {
        Self {
            node_id: None,
            network_id: None,
            network_secret: None,
            providers: Vec::new(),
            peers: Vec::new(),
            policy: RoutingPolicy::Balanced,
            forwarding: ForwardingConfig::default(),
            gossip_interval: std::time::Duration::from_secs(10),
            primary_provider_override: None,
            transport_override: None,
            identity_key: None,
        }
    }
}

impl QuotaRouterNodeBuilder {
    pub fn node_id(mut self, id: RouterNodeId) -> Self {
        self.node_id = Some(id);
        self
    }
    pub fn network_id(mut self, id: NetworkId) -> Self {
        self.network_id = Some(id);
        self
    }
    /// Supply the mesh shared secret.
    ///
    /// The announce + gossip HMAC key is derived from this secret with
    /// HKDF-Expand, bound to the network id. The secret is required: a
    /// node without one cannot build, because a key derived from public
    /// data would let anyone who knew the network id forge announces.
    pub fn network_secret(mut self, secret: [u8; 32]) -> Self {
        self.network_secret = Some(secret);
        self
    }
    pub fn provider(mut self, p: ProviderConfig) -> Self {
        self.providers.push(p);
        self
    }
    pub fn peer(mut self, p: PeerConfig) -> Self {
        self.peers.push(p);
        self
    }
    pub fn policy(mut self, p: RoutingPolicy) -> Self {
        self.policy = p;
        self
    }
    pub fn forwarding(mut self, f: ForwardingConfig) -> Self {
        self.forwarding = f;
        self
    }
    pub fn gossip_interval(mut self, d: std::time::Duration) -> Self {
        self.gossip_interval = d;
        self
    }

    /// Supply the router's persistent 32-byte Ed25519 identity key seed
    /// (RFC-0981 D4b).
    ///
    /// The node id is **derived** from this key (the public key bytes) and
    /// replaces the operator-supplied `node_id` value. When this is not
    /// supplied the builder derives a deterministic persistent seed from
    /// `node_id` and `network_id`, so a restart with the same configuration
    /// presents the same derived node id (TV-0981-13) and no process draws a
    /// fresh key from `thread_rng`.
    pub fn identity_key(mut self, key: [u8; 32]) -> Self {
        self.identity_key = Some(key);
        self
    }

    /// Inject a custom `LocalProvider` (e.g. `MockLocalProvider`) for
    /// tests. Replaces the default `HttpLocalProvider` that the builder
    /// would otherwise construct from `providers[0]`. The override is
    /// passed to both the node's `primary_provider` field and the
    /// internal `QuotaRouterHandler` so local dispatch and inbound
    /// forwarding reach the same provider instance.
    pub fn primary_provider_override(mut self, p: Arc<dyn LocalProvider>) -> Self {
        self.primary_provider_override = Some(p);
        self
    }

    /// Provide the `NodeTransport` the builder should install on the
    /// node. Used by integration tests to swap in transports backed
    /// by `InProcessSender` without post-build mutation. When this is
    /// set, the builder skips constructing the default
    /// `LocalProviderSender`-only transport.
    pub fn transport(mut self, transport: Arc<NodeTransport>) -> Self {
        self.transport_override = Some(transport);
        self
    }

    pub fn build(self) -> Result<Arc<QuotaRouterNode>, RouterNodeError> {
        // RFC-0981 D4b: the node id is derived from the persistent signing
        // key, not operator-supplied. `node_id` supplies the deterministic
        // seed when no explicit persistent identity key was given; the
        // derived public key becomes `config.node_id`.
        let configured_node_id = match (self.node_id, self.identity_key) {
            (None, None) => return Err(RouterNodeError::MissingNodeId),
            (Some(id), _) => Some(id),
            (None, Some(_)) => None,
        };
        let network_id = self.network_id.ok_or(RouterNodeError::MissingNetworkId)?;
        if self.providers.is_empty() {
            return Err(RouterNodeError::NoProviders);
        }

        // Resolve the transport: either the caller's override (tests)
        // or a freshly constructed `LocalProviderSender`-only transport
        // (production). The handler is registered on whichever one
        // we end up using.
        let transport = match self.transport_override {
            Some(t) => t,
            None => {
                let senders: Vec<Arc<dyn NetworkSender>> = self
                    .providers
                    .iter()
                    .map(|_| Arc::new(LocalProviderSender) as Arc<dyn NetworkSender>)
                    .collect();
                Arc::new(NodeTransport::new(senders))
            }
        };

        let identity_key = match self.identity_key {
            Some(key) => key,
            None => derive_identity_key_from_seed(
                &configured_node_id.expect("checked: node_id or identity_key present"),
                &network_id,
            ),
        };
        let derived_node_id = RouterNodeId(
            ed25519_dalek::SigningKey::from_bytes(&identity_key)
                .verifying_key()
                .to_bytes(),
        );

        // RFC-0981 D11: the router's admission dispatcher. Its construction
        // supplies the router's own node id, the eleven dispatched kinds as
        // served kinds, and those same eleven kinds as D3's signature-only set.
        //
        // RFC-0982: the same eleven kinds are the broadcast-admitted set (D2),
        // broadcast admission is enabled on the router (D1c — all gated rules,
        // D7, D8 and D9b, and FW-0981-4's addressed carrier, are enabled and
        // FW-0981-7's two bounds are closed), and the seven discovery kinds
        // are injected into the validation cache's fenced set through its
        // builder (D9b).
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new().with_discovery_kinds(ROUTER_DISCOVERY_PAYLOAD_KINDS.to_vec()),
            Box::new(octo_time::wall::SystemClock),
            DispatcherConfig {
                max_ttl_secs: ROUTER_DISPATCHER_MAX_TTL_SECS,
                served_kinds: ROUTER_DISPATCHED_PAYLOAD_KINDS.to_vec(),
                authorization_signature_only_kinds: ROUTER_DISPATCHED_PAYLOAD_KINDS.to_vec(),
                node_id: Some(derived_node_id.0),
                broadcast_admitted_kinds: ROUTER_DISPATCHED_PAYLOAD_KINDS.to_vec(),
                broadcast_admission_enabled: true,
            },
        );

        let primary_provider: Arc<dyn LocalProvider> = match self.primary_provider_override {
            Some(p) => p,
            None => Arc::new(provider::HttpLocalProvider::new(self.providers[0].clone())),
        };

        // Network key: HKDF-Expand over the configured shared secret,
        // bound to the network id — used to HMAC outbound gossip /
        // forward envelopes and to verify inbound ones. Derived here so
        // handler and node agree on it.
        let network_secret = self
            .network_secret
            .ok_or(RouterNodeError::MissingNetworkSecret)?;
        let network_key = octo_protocol::node::derive_network_key(&network_secret, &network_id)
            .map_err(|e| RouterNodeError::Serialization(format!("network key: {e}")))?;

        // Build the node via `Arc::new_cyclic` so the handler can hold
        // a `Weak` back-pointer to the node. The closure receives the
        // `Weak` already, hands a clone to the handler, and stores the
        // resulting `Arc<QuotaRouterHandler>` on the node.
        //
        // We then RETURN the `Arc<QuotaRouterNode>` directly rather than
        // `Arc::try_unwrap`'ing it. Unwrapping would drop the allocation
        // the handler's `Weak` references, causing inbound dispatch to
        // fail with "node dropped" when `upgrade()` returns None.
        let node = Arc::new_cyclic(|weak: &std::sync::Weak<QuotaRouterNode>| {
            let handler = Arc::new(handler::QuotaRouterHandler::new(
                weak.clone(),
                primary_provider.clone(),
                network_key,
            ));
            QuotaRouterNode {
                config: RouterNodeConfig {
                    node_id: derived_node_id,
                    network_id,
                    network_secret,
                    providers: self.providers,
                    peers: self.peers,
                    policy: self.policy,
                    forwarding: self.forwarding,
                    gossip_interval: self.gossip_interval,
                },
                state: std::sync::Mutex::new(RouterNodeLifecycle::Init),
                transport: transport.clone(),
                gossip_cache: Mutex::new(GossipCache::new()),
                peer_cache: Mutex::new(PeerCache::new()),
                pending: PendingRequests::new(),
                identity_key,
                dispatcher,
                primary_provider: primary_provider.clone(),
                rate_limiter: std::sync::Mutex::new(ratelimit::RateLimiter::new(100, 500)),
                metrics: Some(metrics::QuotaRouterMetrics::new()),
                active_forwards: std::sync::atomic::AtomicUsize::new(0),
                relay_forwards: std::sync::Mutex::new(std::collections::HashMap::new()),
                handler,
            }
        });

        node.transport.register_receiver(
            node.handler.clone() as Arc<dyn octo_transport::receiver::NetworkReceiver>
        );

        Ok(node)
    }
}

#[cfg(test)]
mod tests {
    use super::provider::ProviderAuth;
    use super::*;

    fn test_config() -> RouterNodeConfig {
        RouterNodeConfig {
            node_id: RouterNodeId([1u8; 32]),
            network_id: NetworkId([2u8; 32]),
            network_secret: [9u8; 32],
            providers: vec![ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            }],
            peers: vec![],
            policy: RoutingPolicy::Balanced,
            forwarding: ForwardingConfig::default(),
            gossip_interval: std::time::Duration::from_secs(10),
        }
    }

    /// RFC-0876 Rule G5.19 — a named recipient that names a cached peer
    /// resolves to that peer's node id.
    #[test]
    fn a_named_recipient_resolves_to_the_cached_peer() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let peer = RouterNodeId([7u8; 32]);
        node.peer_cache.lock().unwrap().add_direct(peer, vec![]);
        let named = octo_protocol::node::canonical_did_from_key(peer.as_bytes());

        let resolved = node.resolve_named_recipient(&named).expect("resolves");
        assert_eq!(resolved, peer, "the name resolves to the peer that owns it");

        let via_recipient = node
            .resolve_recipient(&RecipientRef::Named(named.clone()))
            .expect("resolves");
        assert_eq!(via_recipient, Some(peer));
    }

    /// RFC-0876 Rule G5.19 — a named recipient that names no cached peer
    /// REFUSES. The envelope is not delivered to anybody.
    #[test]
    fn a_named_recipient_that_names_no_peer_is_refused() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let known = RouterNodeId([7u8; 32]);
        node.peer_cache.lock().unwrap().add_direct(known, vec![]);
        let unknown = octo_protocol::node::canonical_did_from_key(&[8u8; 32]);

        let refused = node.resolve_named_recipient(&unknown);
        assert!(
            matches!(
                refused,
                Err(RouterNodeError::NamedRecipientUnresolved { .. })
            ),
            "an unresolvable name is refused, not mis-delivered: {refused:?}"
        );
        assert!(node
            .resolve_recipient(&RecipientRef::Named(unknown))
            .is_err());
    }

    /// RFC-0876 — the named slot stays a named slot on the wire: the sender's
    /// resolution of a name to a node id is a delivery decision, not a
    /// re-addressing, and the receiver's own check is what admits it.
    #[test]
    fn an_outbound_envelope_keeps_the_named_recipient_on_the_wire() {
        let identity_key = [3u8; 32];
        let network_id = NetworkId([2u8; 32]);
        let peer = RouterNodeId([7u8; 32]);
        let named = octo_protocol::node::canonical_did_from_key(peer.as_bytes());
        let kind = octo_protocol::payload_kind::PayloadKindId::from_bytes([
            0x00, 0x09, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
        ]);

        let encoded = envelope_v2::wrap_outbound_envelope_to(
            &identity_key,
            &network_id,
            RecipientRef::Named(named.clone()),
            kind,
            b"payload".to_vec(),
            60,
            1_700_000_000_000,
        )
        .expect("the envelope is built");
        let decoded = envelope_v2::decode_node_envelope(&encoded).expect("the envelope decodes");
        assert_eq!(
            decoded.to_node_id,
            RecipientRef::Named(named),
            "the slot stays named, and the receiver decides"
        );
    }

    #[test]
    fn node_has_internal_handler_after_build() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        assert!(
            std::sync::Arc::strong_count(&node.handler) >= 1,
            "QuotaRouterNode must own its handler"
        );
        let handler_as_receiver: Arc<dyn octo_transport::receiver::NetworkReceiver> =
            node.handler.clone();
        assert_eq!(handler_as_receiver.name(), "quota-router-handler");
    }

    #[test]
    fn builder_creates_node() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build();
        assert!(node.is_ok());
        let node = node.unwrap();
        // RFC-0981 D4b: the node id is derived from the persistent signing key.
        let derived = RouterNodeId(
            ed25519_dalek::SigningKey::from_bytes(&node.identity_key)
                .verifying_key()
                .to_bytes(),
        );
        assert_eq!(node.config.node_id, derived);
        assert_eq!(*node.state.lock().unwrap(), RouterNodeLifecycle::Init);
    }

    /// TV-0981-13 — a restarted router with the same configuration presents
    /// the same derived node id and identity key (RFC-0981 D4b).
    #[test]
    fn tv_0981_13_a_restarted_router_presents_the_same_derived_node_id() {
        let build = || {
            QuotaRouterNode::builder()
                .node_id(RouterNodeId([1u8; 32]))
                .network_id(NetworkId([2u8; 32]))
                .network_secret([9u8; 32])
                .provider(ProviderConfig {
                    name: "openai".into(),
                    endpoint: "https://api.openai.com".into(),
                    auth: ProviderAuth::ApiKey("test".into()),
                    models: vec!["gpt-4o".into()],
                })
                .build()
                .unwrap()
        };
        let first = build();
        let restarted = build();
        assert_eq!(
            first.config.node_id, restarted.config.node_id,
            "a restarted router must present the same derived node id"
        );
        assert_eq!(
            first.identity_key, restarted.identity_key,
            "the signing key is persistent, not redrawn per process"
        );
        assert_ne!(
            first.config.node_id,
            RouterNodeId([1u8; 32]),
            "D4b: config.node_id is derived from the signing key, not the seed"
        );

        // An explicit persistent identity key also derives its own node id.
        let explicit_key = [0x5au8; 32];
        let explicit = QuotaRouterNode::builder()
            .identity_key(explicit_key)
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        assert_eq!(
            explicit.config.node_id,
            RouterNodeId(
                ed25519_dalek::SigningKey::from_bytes(&explicit_key)
                    .verifying_key()
                    .to_bytes()
            )
        );
    }

    #[test]
    fn builder_rejects_empty_providers() {
        let result = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .build();
        assert!(matches!(result, Err(RouterNodeError::NoProviders)));
    }

    #[test]
    fn builder_rejects_missing_node_id() {
        let result = QuotaRouterNode::builder()
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build();
        assert!(matches!(result, Err(RouterNodeError::MissingNodeId)));
    }

    #[test]
    fn peer_cache_lru_eviction() {
        let mut cache = PeerCache::with_max_peers(3);
        for i in 0..5u8 {
            cache.try_add(RouterNodeId([i; 32]));
        }
        assert_eq!(cache.total(), 3);
    }

    #[test]
    fn peer_cache_resolves_a_domain_to_a_cached_node_id() {
        // RFC-0872 A4: the join runs forward. The cache is keyed on node
        // id, and the canonical DID of a cached peer is derived locally.
        let mut cache = PeerCache::new();
        let node_id = RouterNodeId([0x42; 32]);
        // A current timestamp: an announce more than 24 hours old is dropped
        // against this node's clock, which is TV5's rule. The fixed
        // 2023 stamp this test used to pass only survived because the purge
        // ran against the announce's own timestamp.
        cache.add_announced(node_id, &[], octo_time::wall::SystemClock.unix_millis());

        let domain = octo_protocol::node::canonical_did_from_key(node_id.as_bytes());
        assert_eq!(cache.node_id_for_domain(&domain), Some(node_id));
        assert_eq!(cache.canonical_did_for(&node_id), Some(domain));

        // A domain that names no cached peer resolves to nothing.
        let unknown = octo_protocol::node::canonical_did_from_key(&[0x43; 32]);
        assert_eq!(cache.node_id_for_domain(&unknown), None);
    }

    /// AC1 — an announce carrying a maximal timestamp evicts no peer.
    #[test]
    fn an_announce_with_a_maximal_timestamp_evicts_no_peer() {
        let mut cache = PeerCache::new();
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        let a = RouterNodeId([1u8; 32]);
        let b = RouterNodeId([2u8; 32]);
        cache.add_announced(a, &[], now_ms);
        cache.add_announced(b, &[], now_ms);
        assert_eq!(cache.total(), 2);

        // The sender chooses this value; it must not become this node's
        // clock for the purge.
        cache.add_announced(RouterNodeId([3u8; 32]), &[], u64::MAX);

        let ids = cache.direct_ids();
        assert!(
            ids.contains(&a),
            "peer a was evicted by a sender-chosen clock"
        );
        assert!(
            ids.contains(&b),
            "peer b was evicted by a sender-chosen clock"
        );
    }

    /// AC1 — an announce older than the TTL is dropped against the local
    /// clock, which is TV5's rule and now has the local clock behind it.
    ///
    /// The purge runs *before* an insert, so an already-expired announce is
    /// dropped by the next announce this node processes rather than at the
    /// moment it arrives.
    #[test]
    fn an_announce_older_than_the_ttl_is_dropped() {
        let mut cache = PeerCache::new();
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        let old = RouterNodeId([7u8; 32]);
        cache.add_announced(old, &[], now_ms.saturating_sub(ANNOUNCE_CACHE_TTL_MS + 1));
        cache.add_announced(RouterNodeId([8u8; 32]), &[], now_ms);

        assert!(!cache.direct_ids().contains(&old));
        assert!(cache.direct_ids().contains(&RouterNodeId([8u8; 32])));
    }

    /// AC2 — the freshness window, both halves.
    #[test]
    fn announce_is_fresh_bounds_both_directions() {
        let now_ms = 1_000_000_000_000u64;
        assert!(announce_is_fresh(now_ms, now_ms));
        assert!(announce_is_fresh(now_ms - ANNOUNCE_CACHE_TTL_MS, now_ms));
        assert!(!announce_is_fresh(
            now_ms - ANNOUNCE_CACHE_TTL_MS - 1,
            now_ms
        ));
        assert!(announce_is_fresh(now_ms + ANNOUNCE_MAX_SKEW_MS, now_ms));
        assert!(!announce_is_fresh(
            now_ms + ANNOUNCE_MAX_SKEW_MS + 1,
            now_ms
        ));
        assert!(!announce_is_fresh(u64::MAX, now_ms));
    }

    /// A fifth instance of the same shape, found while fixing AC1: the
    /// announce path grew the cache past its own `max_peers`.
    #[test]
    fn the_announce_path_honours_the_cache_bound() {
        let mut cache = PeerCache::with_max_peers(3);
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        for i in 0..10u8 {
            cache.add_announced(RouterNodeId([i; 32]), &[], now_ms);
        }

        assert_eq!(cache.total(), 3);
    }

    /// A configured peer is never displaced by an announce.
    #[test]
    fn a_configured_peer_survives_an_announce_flood() {
        let mut cache = PeerCache::with_max_peers(2);
        let configured = RouterNodeId([9u8; 32]);
        cache.add_direct(configured, vec![]);
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        for i in 0..10u8 {
            cache.add_announced(RouterNodeId([i; 32]), &[], now_ms);
        }

        assert!(cache.direct_ids().contains(&configured));
        assert_eq!(cache.total(), 2);
    }

    #[test]
    fn peer_cache_add_direct() {
        let mut cache = PeerCache::new();
        cache.add_direct(RouterNodeId([1u8; 32]), vec![]);
        assert_eq!(cache.total(), 1);
        assert_eq!(cache.direct_ids(), vec![RouterNodeId([1u8; 32])]);
    }

    #[test]
    fn gossip_cache_staleness() {
        let cache = GossipCache::new();
        let id = RouterNodeId([1u8; 32]);
        cache.merge(id, vec![]);
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 1);
    }

    #[tokio::test]
    async fn build_with_static_peers() {
        let config = test_config();
        let bootstrap = QuotaRouterBootstrap {
            seed_list_path: None,
            static_peers: vec![PeerConfig {
                node_id: RouterNodeId([3u8; 32]),
                endpoint: "127.0.0.1:9000".parse().unwrap(),
                trust_level: PeerTrust::Trusted,
            }],
            timeout: std::time::Duration::from_secs(5),
            min_peers: 1,
        };
        let node = QuotaRouterNode::build_with_bootstrap(config, bootstrap).await;
        assert!(node.is_ok());
        let node = node.unwrap();
        assert_eq!(*node.state.lock().unwrap(), RouterNodeLifecycle::Active);
        assert_eq!(node.peer_count(), 1);
    }

    #[tokio::test]
    async fn build_with_insufficient_peers() {
        let config = test_config();
        let bootstrap = QuotaRouterBootstrap {
            seed_list_path: None,
            static_peers: vec![],
            timeout: std::time::Duration::from_secs(5),
            min_peers: 3,
        };
        let node = QuotaRouterNode::build_with_bootstrap(config, bootstrap).await;
        assert!(node.is_ok());
        let node = node.unwrap();
        assert_eq!(
            *node.state.lock().unwrap(),
            RouterNodeLifecycle::Discovering
        );
    }

    #[test]
    fn primary_provider_id_deterministic() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let id1 = node.primary_provider_id();
        let id2 = node.primary_provider_id();
        assert_eq!(id1, id2);
    }

    #[test]
    fn add_peer_increases_count() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .peer(PeerConfig {
                node_id: RouterNodeId([3u8; 32]),
                endpoint: "127.0.0.1:9000".parse().unwrap(),
                trust_level: PeerTrust::Trusted,
            })
            .build()
            .unwrap();
        assert_eq!(node.peer_count(), 1);
        assert!(node
            .config
            .peers
            .iter()
            .any(|p| p.node_id == RouterNodeId([3u8; 32])));
    }

    #[test]
    fn local_provider_models() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into(), "gpt-3.5-turbo".into()],
            })
            .build()
            .unwrap();
        let models = node.local_provider_models();
        assert_eq!(models.len(), 2);
        assert!(models.contains(&"gpt-4o".to_string()));
        assert!(models.contains(&"gpt-3.5-turbo".to_string()));
    }

    #[tokio::test]
    async fn route_local_dispatch() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let ctx = RequestContext {
            model: "gpt-4o".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };
        let result = node.route(&ctx, b"test").await;
        // HttpLocalProvider returns b"{}" for any request
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), b"{}".to_vec());
    }

    #[tokio::test]
    async fn route_rate_limited() {
        let arc = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        // Override rate limiter with very small burst. The `rate_limiter`
        // is behind a Mutex so the swap works through the Arc.
        *arc.rate_limiter.lock().unwrap() = ratelimit::RateLimiter::new(0, 1);
        let ctx = RequestContext {
            model: "gpt-4o".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };
        // First request succeeds
        assert!(arc.route(&ctx, b"test").await.is_ok());
        // Second request is rate-limited
        let result = arc.route(&ctx, b"test").await;
        assert!(matches!(result, Err(RouterNodeError::RateLimited)));
    }

    #[tokio::test]
    async fn route_local_only_no_forwarding() {
        let arc = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::LocalOnly)
            .peer(PeerConfig {
                node_id: RouterNodeId([3u8; 32]),
                endpoint: "127.0.0.1:9000".parse().unwrap(),
                trust_level: PeerTrust::Trusted,
            })
            .build()
            .unwrap();
        // Inject gossip data for the peer (gossip_cache is behind a Mutex).
        arc.gossip_cache.lock().unwrap().merge(
            RouterNodeId([3u8; 32]),
            vec![ProviderCapacity {
                provider_id: ProviderId([4u8; 32]),
                provider_name: "anthropic".into(),
                router_node_id: RouterNodeId([3u8; 32]),
                models: vec!["gpt-4o".into()],
                requests_remaining: 100,
                pricing: vec![],
                status: provider::ProviderHealth::Healthy,
                latency_ms: 100,
                success_rate_bps: 9500,
                last_updated: 0,
            }],
        );
        let ctx = RequestContext {
            model: "gpt-4o".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: Some(RoutingPolicy::LocalOnly),
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };
        // LocalOnly with local provider → dispatches locally
        let result = arc.route(&ctx, b"test").await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn receive_delegates_to_transport_dispatch() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let ctx = octo_transport::receiver::ReceiveContext {
            source_transport: "test".into(),
            mission_id: [0u8; 32],
            sender_id: None,
        };
        // Handler is auto-registered by the builder. Unknown
        // discriminator 0xFF should be silently accepted (handler
        // returns Ok for unknown discriminators).
        let r = node.receive(&[0xFF], &ctx).await;
        assert!(r.is_ok(), "expected Ok for unknown discriminator: {:?}", r);
    }

    #[tokio::test]
    async fn broadcast_gossip_does_not_panic() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        // The default builder installs `LocalProviderSender`, which refuses
        // rather than pretending to have sent; this asserts only that the
        // refusal is not a panic.
        let _ = node.broadcast_gossip().await;
    }

    /// A sender that transmits nothing must not be counted as a delivery.
    ///
    /// The default builder installs one `LocalProviderSender` per configured
    /// provider, and that sender puts no byte on the wire. Before it refused,
    /// `broadcast` counted each of them as a success, so a node with no carrier
    /// reported one delivery per provider for gossip it never sent.
    #[tokio::test]
    async fn a_placeholder_sender_does_not_claim_a_delivery_it_did_not_make() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();

        let gossiped = node
            .broadcast_gossip()
            .await
            .expect("the gossip envelope still builds");
        assert_eq!(
            gossiped, 0,
            "a sender that transmits nothing must not be counted as a delivery"
        );

        let announced = node
            .broadcast_announce()
            .await
            .expect("the announce envelope still builds");
        assert_eq!(announced, 0, "the same must hold for an announce");
    }

    #[tokio::test]
    async fn broadcast_announce_does_not_panic() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let _ = node.broadcast_announce().await;
    }

    #[test]
    fn select_destinations_with_state_capacity_exhausted() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        let req = super::request::RequestContext {
            model: "gpt-4o".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };
        // Provider with 0 remaining → CapacityExhausted
        let local = vec![super::provider::ProviderCapacity {
            provider_id: super::provider::ProviderId([1u8; 32]),
            provider_name: "openai".into(),
            router_node_id: RouterNodeId([1u8; 32]),
            models: vec!["gpt-4o".into()],
            requests_remaining: 0,
            pricing: vec![super::provider::ModelPricing {
                model: "gpt-4o".into(),
                price_per_1k_tokens: 3,
            }],
            status: super::provider::ProviderHealth::Healthy,
            latency_ms: 200,
            success_rate_bps: 9500,
            last_updated: 0,
        }];
        let state =
            node.select_destinations_with_state(&req, &local, &[], &RoutingPolicy::Balanced);
        assert!(matches!(
            state,
            super::scorer::SelectionState::CapacityExhausted
        ));
    }

    #[test]
    fn build_capacity_gossip_includes_known_peers() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        // Add a peer so gossip includes it
        node.peer_cache
            .lock()
            .unwrap()
            .add_direct(RouterNodeId([3u8; 32]), vec![]);
        let gossip = node.build_capacity_gossip();
        assert_eq!(gossip.sender_id, node.config.node_id);
        assert!(gossip.known_peers.contains(&RouterNodeId([3u8; 32])));
    }

    #[test]
    fn pending_origin_returns_none_for_unknown() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        assert!(node.pending_origin([99u8; 32]).is_none());
    }

    #[test]
    fn set_lifecycle_transitions() {
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .build()
            .unwrap();
        assert_eq!(*node.state.lock().unwrap(), RouterNodeLifecycle::Init);
        node.set_lifecycle(RouterNodeLifecycle::Active);
        assert_eq!(*node.state.lock().unwrap(), RouterNodeLifecycle::Active);
        node.set_lifecycle(RouterNodeLifecycle::Draining);
        assert_eq!(*node.state.lock().unwrap(), RouterNodeLifecycle::Draining);
    }
    /// FW-0981-2: one authenticated sender cannot occupy more than
    /// `MAX_DISCOVERED_PEERS_PER_SENDER` discovered slots.
    #[test]
    fn fw_0981_2_one_sender_is_bounded_in_the_peer_table() {
        let mut cache = PeerCache::with_max_peers(128);
        let sender = RouterNodeId([0xAAu8; 32]);
        for i in 0u8..(MAX_DISCOVERED_PEERS_PER_SENDER as u8 + 8) {
            let mut id = [0u8; 32];
            id[0] = i;
            id[31] = 0xBB;
            cache.try_add_from(sender, RouterNodeId(id));
        }
        let owned = cache
            .discovered
            .values()
            .filter(|info| info.discovered_by == Some(sender))
            .count();
        assert_eq!(owned, MAX_DISCOVERED_PEERS_PER_SENDER);
    }
}
