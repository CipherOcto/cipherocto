//! End-to-end harness for the quota-router network.
//!
//! Tests exercise the REAL production code paths:
//!   * `QuotaRouterNode::builder().build()` constructs the node exactly as
//!     production does — gossip caches, peer cache, rate limiter, metrics,
//!     the internal `QuotaRouterHandler`, and the `register_receiver` call
//!     that wires inbound dispatch. No manual handler wiring required.
//!   * The default `NodeTransport` from the builder is built with
//!     `LocalProviderSender` placeholders that discard payloads. For the
//!     in-process mesh we need messages to actually flow between nodes,
//!     so we *swap* `node.transport` for one wrapping an `InProcessSender`
//!     that broadcasts to peer inboxes. The `NetworkSender` trait is the
//!     production seam for this swap.
//!   * `MockLocalProvider` replaces the default `HttpLocalProvider` via
//!     `builder.primary_provider_override(...)` so tests can capture
//!     completion payloads and override responses without hitting a
//!     real HTTP endpoint. The override flows into both the node's
//!     `primary_provider` field and the internal handler.
//!   * `node.receive()` is the public inbound API — the harness's
//!     background driver calls it on every inbound payload. It
//!     delegates to `NodeTransport::dispatch()` internally, so the
//!     production path is preserved end-to-end.
//!   * ALL inbound discriminators (0xC3..0xCB) are dispatched through
//!     the builder-installed handler. HMAC checks, model-overlap gates,
//!     TTL handling, pending-request resolution, and capacity-cache
//!     updates happen exactly as in production.
//!
//! A background driver task drains each node's inbox and feeds payloads
//! into `node.receive()`, so the full production inbound path is
//! exercised. `route()`'s `oneshot::Receiver` gets fulfilled by the
//! real handler running on the peer side via the same dispatch path.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use octo_transport::node_transport::NodeTransport;
use octo_transport::receiver::ReceiveContext;
use octo_transport::sender::{NetworkSender, SendContext, TransportError};
use quota_router_core::node::provider::{
    LocalProvider, NetworkId, ProviderAuth, ProviderCapacity, ProviderConfig, ProviderError,
    ProviderHealth, RouterNodeId,
};
use quota_router_core::node::request::{ForwardingConfig, RequestContext, RoutingPolicy};
use quota_router_core::node::QuotaRouterNode;

pub type PeerMap =
    Arc<Mutex<BTreeMap<RouterNodeId, tokio::sync::mpsc::Sender<(RouterNodeId, Vec<u8>)>>>>;

/// Deterministic Ed25519 identity key for a test sender/peer.
pub fn test_identity_key(seed: u8) -> [u8; 32] {
    [seed; 32]
}

/// Node id derived from an identity key (RFC-0981 D4b).
pub fn node_id_for_key(identity_key: &[u8; 32]) -> RouterNodeId {
    let did = quota_router_core::node::envelope_v2::node_signature_did(identity_key);
    RouterNodeId(
        octo_protocol::node::node_id_from_signature_did(&did)
            .expect("signature DID derived from a key is valid")
            .0,
    )
}

/// Wall-clock milliseconds since the Unix epoch.
pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis() as u64
}

/// Wrap a bincode-serialized payload body in a signed v2 `NodeEnvelope`
/// (RFC-0871 / RFC-0981 D10).
pub fn wrap_envelope(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    payload_kind: octo_protocol::payload_kind::PayloadKindId,
    body: Vec<u8>,
    ttl_secs: u64,
) -> Vec<u8> {
    quota_router_core::node::envelope_v2::wrap_outbound_envelope(
        identity_key,
        network_id,
        payload_kind,
        body,
        ttl_secs,
        now_unix_ms(),
    )
    .expect("wrap envelope")
}

// ── InProcessSender ────────────────────────────────────────────────
//
// `NetworkSender` implementation backed by the shared peer map. Every
// node has exactly one of these in its `NodeTransport`. Delivery is
// broadcast (fan-out to all peers except self). `try_send` is used so
// the call is non-blocking — messages sit in each peer's mpsc inbox
// until the background driver drains them.
//
// Each message is tagged with the sender's `RouterNodeId` so the
// receiver can set `ReceiveContext.sender_id` — enabling production
// trust-level checks and per-peer rate limiting.

pub struct InProcessSender {
    peers: PeerMap,
    self_id: RouterNodeId,
}

impl InProcessSender {
    pub fn new(peers: PeerMap, self_id: RouterNodeId) -> Self {
        Self { peers, self_id }
    }
}

#[async_trait::async_trait]
impl NetworkSender for InProcessSender {
    async fn send(&self, payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
        let senders: Vec<_> = {
            let peers = self.peers.lock().unwrap();
            peers
                .iter()
                .filter(|(id, _)| **id != self.self_id)
                .map(|(_, s)| s.clone())
                .collect()
        };
        for sender in senders {
            let _ = sender.try_send((self.self_id, payload.to_vec()));
        }
        Ok(())
    }

    /// Deliver to **one** peer (RFC-0876 Rule G5.19).
    ///
    /// The in-process mesh knows which peer is which, so the peer-targeted
    /// send is exact: the payload goes to the named peer and to no other.
    async fn send_to_peer(
        &self,
        peer: [u8; 32],
        payload: &[u8],
        _ctx: &SendContext,
    ) -> Result<(), TransportError> {
        let target = {
            let peers = self.peers.lock().unwrap();
            peers
                .iter()
                .find(|(id, _)| id.0 == peer)
                .map(|(_, s)| s.clone())
        };
        let Some(target) = target else {
            return Err(TransportError::PeerUnbound);
        };
        let _ = target.try_send((self.self_id, payload.to_vec()));
        Ok(())
    }

    fn name(&self) -> &str {
        "in-process"
    }

    fn is_healthy(&self) -> bool {
        true
    }
}

// ── MockLocalProvider ──────────────────────────────────────────────

#[allow(clippy::type_complexity)]
pub struct MockLocalProvider {
    models: Vec<String>,
    health: ProviderHealth,
    captured: Arc<Mutex<Vec<(String, Vec<u8>)>>>,
    responses: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    /// How long the provider waits before it answers. The default is
    /// zero; a fixture sets it to model a slow provider, which is how a
    /// forward reaches its timeout with the peer still addressable.
    delay: Arc<Mutex<std::time::Duration>>,
}

impl MockLocalProvider {
    pub fn new(models: Vec<String>) -> Self {
        Self {
            models,
            health: ProviderHealth::Healthy,
            captured: Arc::new(Mutex::new(Vec::new())),
            responses: Arc::new(Mutex::new(BTreeMap::new())),
            delay: Arc::new(Mutex::new(std::time::Duration::ZERO)),
        }
    }

    /// Make the provider answer after `delay`.
    pub fn set_delay(&self, delay: std::time::Duration) {
        *self.delay.lock().unwrap() = delay;
    }

    pub fn with_health(mut self, health: ProviderHealth) -> Self {
        self.health = health;
        self
    }

    pub fn set_response(&self, model: &str, bytes: Vec<u8>) {
        self.responses
            .lock()
            .unwrap()
            .insert(model.to_string(), bytes);
    }

    pub fn captured(&self) -> Vec<(String, Vec<u8>)> {
        self.captured.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl LocalProvider for MockLocalProvider {
    async fn completion(
        &self,
        model: &str,
        messages: &[u8],
        _params: &ProviderCapacity,
    ) -> Result<Vec<u8>, ProviderError> {
        let delay = *self.delay.lock().unwrap();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        self.captured
            .lock()
            .unwrap()
            .push((model.to_string(), messages.to_vec()));
        let response = self
            .responses
            .lock()
            .unwrap()
            .get(model)
            .cloned()
            .unwrap_or_else(|| b"{}".to_vec());
        Ok(response)
    }

    async fn health_check(&self) -> ProviderHealth {
        self.health.clone()
    }

    fn supported_models(&self) -> Vec<String> {
        self.models.clone()
    }
}

// ── TestNode ───────────────────────────────────────────────────────

pub struct TestNode {
    pub node_id: RouterNodeId,
    pub node: Arc<QuotaRouterNode>,
    pub provider: Arc<MockLocalProvider>,
    inbox_rx: tokio::sync::Mutex<tokio::sync::mpsc::Receiver<(RouterNodeId, Vec<u8>)>>,
    dispatch_call_count: std::sync::atomic::AtomicUsize,
}

impl TestNode {
    pub fn new(
        node_id: RouterNodeId,
        identity_key: [u8; 32],
        models: Vec<String>,
        peer_map: PeerMap,
        network_secret: [u8; 32],
    ) -> Self {
        let (inbox_tx, inbox_rx) = tokio::sync::mpsc::channel(256);
        peer_map.lock().unwrap().insert(node_id, inbox_tx);

        let sender = Arc::new(InProcessSender::new(peer_map.clone(), node_id));
        let transport = Arc::new(NodeTransport::new(vec![sender]));

        let provider = Arc::new(MockLocalProvider::new(models.clone()));
        let provider_for_builder: Arc<dyn LocalProvider> = provider.clone();

        let mut builder = QuotaRouterNode::builder()
            .node_id(node_id)
            .identity_key(identity_key)
            .network_id(NetworkId([1u8; 32]))
            .network_secret(network_secret)
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig::default())
            .gossip_interval(std::time::Duration::from_secs(10))
            .primary_provider_override(provider_for_builder)
            .transport(transport);
        for model in &models {
            builder = builder.provider(ProviderConfig {
                name: model.clone(),
                endpoint: "http://localhost".into(),
                auth: ProviderAuth::Local,
                models: vec![model.clone()],
            });
        }
        let node = builder.build().expect("failed to build QuotaRouterNode");

        Self {
            node_id,
            node,
            provider,
            inbox_rx: tokio::sync::Mutex::new(inbox_rx),
            dispatch_call_count: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub async fn drive(&self) {
        loop {
            let (sender_id, payload) = {
                let mut rx = self.inbox_rx.lock().await;
                match rx.try_recv() {
                    Ok(item) => item,
                    Err(_) => return,
                }
            };
            self.dispatch_with_sender(&sender_id, &payload).await;
        }
    }

    async fn dispatch_with_sender(&self, sender_id: &RouterNodeId, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        let ctx = ReceiveContext {
            source_transport: "in-process".into(),
            mission_id: [0u8; 32],
            sender_id: Some(sender_id.0),
        };
        self.dispatch_call_count
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Err(e) = self.node.receive(payload, &ctx).await {
            eprintln!(
                "node {:?}: handler error on disc 0x{:02X}: {}",
                self.node_id, payload[0], e
            );
        }
    }

    pub fn dispatch_call_count(&self) -> usize {
        self.dispatch_call_count
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    pub async fn broadcast_announce(&self) {
        if let Err(e) = self.node.broadcast_announce().await {
            eprintln!("node {:?}: broadcast_announce failed: {}", self.node_id, e);
        }
    }

    pub async fn broadcast_gossip(&self) {
        if let Err(e) = self.node.broadcast_gossip().await {
            eprintln!("node {:?}: broadcast_gossip failed: {}", self.node_id, e);
        }
    }

    pub async fn route(
        &self,
        ctx: &RequestContext,
        payload: &[u8],
    ) -> Result<Vec<u8>, quota_router_core::node::RouterNodeError> {
        self.node.route(ctx, payload).await
    }

    pub async fn gossip_cache_snapshot(&self) -> Vec<(RouterNodeId, Vec<ProviderCapacity>)> {
        self.node.gossip_cache.lock().unwrap().snapshot()
    }

    pub async fn peer_count(&self) -> usize {
        self.node.peer_count()
    }
}

// ── TestCluster ────────────────────────────────────────────────────

pub struct TestCluster {
    pub nodes: Vec<Arc<TestNode>>,
    pub network_key: [u8; 32],
    _peer_map: PeerMap,
    driver_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
    driver_cancel: Arc<AtomicBool>,
    driver_paused: Arc<AtomicBool>,
    driver_ack: Arc<tokio::sync::Notify>,
    driver_resume: Arc<tokio::sync::Notify>,
    driver_nodes: Arc<Mutex<Vec<std::sync::Weak<TestNode>>>>,
}

pub struct NodeMutGuard<'a> {
    node: &'a mut QuotaRouterNode,
    driver_paused: Arc<AtomicBool>,
    driver_resume: Arc<tokio::sync::Notify>,
    driver_nodes: Arc<Mutex<Vec<std::sync::Weak<TestNode>>>>,
    cluster_nodes_ptr: *const Vec<Arc<TestNode>>,
}

impl Deref for NodeMutGuard<'_> {
    type Target = QuotaRouterNode;
    fn deref(&self) -> &QuotaRouterNode {
        self.node
    }
}

impl DerefMut for NodeMutGuard<'_> {
    fn deref_mut(&mut self) -> &mut QuotaRouterNode {
        self.node
    }
}

impl Drop for NodeMutGuard<'_> {
    fn drop(&mut self) {
        let cluster_nodes = unsafe { &*self.cluster_nodes_ptr };
        let weaks: Vec<std::sync::Weak<TestNode>> = cluster_nodes
            .iter()
            .map(std::sync::Arc::downgrade)
            .collect();
        if let Ok(mut guard) = self.driver_nodes.lock() {
            *guard = weaks;
        }
        self.driver_paused.store(false, Ordering::SeqCst);
        self.driver_resume.notify_one();
    }
}

impl TestCluster {
    pub async fn node_mut(&mut self, idx: usize) -> NodeMutGuard<'_> {
        self.driver_paused.store(true, Ordering::SeqCst);
        self.driver_ack.notified().await;

        {
            let mut guard = self.driver_nodes.lock().unwrap();
            let drained: Vec<std::sync::Weak<TestNode>> = std::mem::take(&mut *guard);
            drop(drained);
        }

        let cluster_nodes_ptr: *const Vec<Arc<TestNode>> = &self.nodes;

        let test_node = Arc::get_mut(&mut self.nodes[idx]).expect(
            "TestCluster::node_mut: another Arc<TestNode> exists; \
             tests must not clone node before tweaking config",
        );
        drop(test_node.node.release_handler_back_ref());
        let raw: *mut QuotaRouterNode = std::sync::Arc::as_ptr(&test_node.node)
            .cast_mut()
            .cast::<QuotaRouterNode>();
        let inner: &mut QuotaRouterNode = unsafe { &mut *raw };
        let restore_weak = std::sync::Arc::downgrade(&test_node.node);
        inner.restore_handler_back_ref(restore_weak);
        NodeMutGuard {
            node: inner,
            driver_paused: self.driver_paused.clone(),
            driver_resume: self.driver_resume.clone(),
            driver_nodes: self.driver_nodes.clone(),
            cluster_nodes_ptr,
        }
    }
}

impl TestCluster {
    pub fn new(n: usize, model_sets: Vec<Vec<String>>) -> Self {
        let network_id = NetworkId([1u8; 32]);
        // The mesh HMAC key is derived from a shared secret, bound to the
        // network id (RFC-0871 §Wallet Node Lifecycle). Deriving it from
        // the public network id would let anyone who knew the network id
        // forge announces.
        let network_secret = [0xABu8; 32];
        let network_key = quota_router_core::node::derive_network_key(&network_secret, &network_id)
            .expect("network key");
        let peer_map: PeerMap = Arc::new(Mutex::new(BTreeMap::new()));

        let mut nodes = Vec::with_capacity(n);
        for i in 0..n {
            let identity_key = [(i + 1) as u8; 32];
            let node_id = node_id_for_key(&identity_key);
            let models = model_sets
                .get(i)
                .cloned()
                .unwrap_or_else(|| vec!["gpt-4o".into()]);
            nodes.push(Arc::new(TestNode::new(
                node_id,
                identity_key,
                models,
                peer_map.clone(),
                network_secret,
            )));
        }

        let driver_cancel = Arc::new(AtomicBool::new(false));
        let driver_paused = Arc::new(AtomicBool::new(false));
        let driver_ack = Arc::new(tokio::sync::Notify::new());
        let driver_resume = Arc::new(tokio::sync::Notify::new());
        let driver_nodes: Arc<Mutex<Vec<std::sync::Weak<TestNode>>>> = Arc::new(Mutex::new(
            nodes.iter().map(std::sync::Arc::downgrade).collect(),
        ));
        let driver_handle = {
            let driver_nodes = driver_nodes.clone();
            let cancel = driver_cancel.clone();
            let paused = driver_paused.clone();
            let ack = driver_ack.clone();
            let resume = driver_resume.clone();
            tokio::spawn(async move {
                while !cancel.load(Ordering::Relaxed) {
                    if paused.load(Ordering::SeqCst) {
                        ack.notify_one();
                        resume.notified().await;
                        continue;
                    }
                    let snapshot: Vec<std::sync::Weak<TestNode>> = {
                        let guard = driver_nodes.lock().unwrap();
                        guard.iter().cloned().collect()
                    };
                    let mut saw_pause = false;
                    for weak_node in &snapshot {
                        if paused.load(Ordering::SeqCst) {
                            saw_pause = true;
                            break;
                        }
                        if let Some(node) = weak_node.upgrade() {
                            node.drive().await;
                        }
                    }
                    drop(snapshot);
                    if saw_pause {
                        ack.notify_one();
                        resume.notified().await;
                    }
                    tokio::task::yield_now().await;
                }
            })
        };

        Self {
            nodes,
            network_key,
            _peer_map: peer_map,
            driver_handle: Mutex::new(Some(driver_handle)),
            driver_cancel,
            driver_paused,
            driver_ack,
            driver_resume,
            driver_nodes,
        }
    }

    pub async fn start_all(&self) {
        for node in &self.nodes {
            node.broadcast_announce().await;
        }
        for _ in 0..5 {
            for node in &self.nodes {
                node.drive().await;
            }
            tokio::task::yield_now().await;
        }
    }

    /// Derived node id of the cluster node at `index` (RFC-0981 D4b).
    pub fn node_id(&self, index: usize) -> RouterNodeId {
        self.nodes[index].node.config.node_id
    }

    pub async fn drive_all(&self) {
        for node in &self.nodes {
            node.drive().await;
        }
    }

    pub async fn broadcast_all_gossip(&self) {
        for node in &self.nodes {
            node.broadcast_gossip().await;
        }
    }

    pub async fn wait_converged(&self, timeout: std::time::Duration) {
        let start = tokio::time::Instant::now();
        while start.elapsed() < timeout {
            self.drive_all().await;
            self.broadcast_all_gossip().await;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    pub fn sever_peer(&self, node_id: RouterNodeId) {
        self._peer_map.lock().unwrap().remove(&node_id);
    }

    pub fn inject(&self, target: RouterNodeId, sender: RouterNodeId, envelope: Vec<u8>) {
        let map = self._peer_map.lock().unwrap();
        let tx = map
            .get(&target)
            .expect("target node not present in peer_map")
            .clone();
        tx.try_send((sender, envelope))
            .expect("inbox channel full or closed");
    }
}

impl Drop for TestCluster {
    fn drop(&mut self) {
        self.driver_cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.driver_handle.lock().unwrap().take() {
            handle.abort();
        }
    }
}

// ── helpers ────────────────────────────────────────────────────────

pub fn make_request(model: &str) -> RequestContext {
    RequestContext {
        model: model.to_string(),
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
    }
}
