//! L2 inbound TTL exceeded — direct `node.receive()` with ttl=0 triggers
//! a `ForwardReject` with reason `TtlExpired`.
//!
//! Verifies the production inbound reject path:
//!   - `node.receive(...)` → `transport.dispatch(...)` →
//!     `handler.on_receive(...)` → `handle_forward_request(...)`.
//!   - When the inbound `ForwardRequestPayload::ttl == 0`, the handler
//!     calls `send_forward_reject(request_id, TtlExpired)` which
//!     produces a `ForwardRejectPayload` signed v2 envelope
//!     (`QUOTA_FORWARD_REJECT`) and emits it via the transport's
//!     `send_best`.
//!
//! The reject is observed at the sender boundary: the test node is built
//! with a capturing `NetworkSender`, so the outbound reject envelope is
//! inspected directly.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use octo_transport::node_transport::NodeTransport;
use octo_transport::receiver::ReceiveContext;
use octo_transport::sender::{NetworkSender, SendContext, TransportError};
use quota_router_core::node::announce::SignedPayload;
use quota_router_core::node::envelope_v2::decode_node_envelope;
use quota_router_core::node::forward::{
    ForwardRejectPayload, ForwardRejectReason, ForwardRequestPayload,
};
use quota_router_core::node::provider::{NetworkId, ProviderAuth, ProviderConfig, RouterNodeId};
use quota_router_core::node::request::{ForwardingConfig, RequestContext, RoutingPolicy};
use quota_router_core::node::QuotaRouterNode;
use quota_router_integration_tests::{
    node_id_for_key, test_identity_key, wrap_envelope, TestCluster,
};

/// Captures every payload the node emits.
struct CaptureSender {
    sent: Mutex<Vec<Vec<u8>>>,
}

impl CaptureSender {
    fn new() -> Self {
        Self {
            sent: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl NetworkSender for CaptureSender {
    async fn send(&self, payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
        self.sent.lock().unwrap().push(payload.to_vec());
        Ok(())
    }

    async fn send_to_peer(
        &self,
        _peer: [u8; 32],
        payload: &[u8],
        _ctx: &SendContext,
    ) -> Result<(), TransportError> {
        self.sent.lock().unwrap().push(payload.to_vec());
        Ok(())
    }

    fn name(&self) -> &str {
        "capturing-test-sender"
    }

    fn is_healthy(&self) -> bool {
        true
    }
}

fn forward_request_with_ttl(
    network_key: &[u8; 32],
    network_id: NetworkId,
    request_id: [u8; 32],
    model: &str,
    ttl: u8,
    origin_node: RouterNodeId,
) -> ForwardRequestPayload {
    let mut fwd = ForwardRequestPayload {
        request_id,
        network_id,
        context: RequestContext {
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
        },
        payload: b"hello".to_vec(),
        ttl,
        origin_node,
        hop_count: 0,
        created_at: quota_router_core::node::gossip::monotonic_now(),
        hmac: [0u8; 32],
    };
    fwd.hmac = fwd.compute_hmac(network_key);
    fwd
}

/// Direct `node.receive()` with a `ForwardRequest` payload whose
/// `ttl == 0` causes the production handler to emit a signed v2
/// `ForwardReject` envelope with reason `TtlExpired`.
#[tokio::test]
async fn l2_inbound_ttl_exceeded_emits_ttl_reject() {
    let network_id = NetworkId([1u8; 32]);
    let network_secret = [0xABu8; 32];
    let network_key = quota_router_core::node::derive_network_key(&network_secret, &network_id)
        .expect("network key");

    let sender = Arc::new(CaptureSender::new());
    let transport = Arc::new(NodeTransport::new(vec![
        sender.clone() as Arc<dyn NetworkSender>
    ]));
    let node = QuotaRouterNode::builder()
        .node_id(RouterNodeId([1u8; 32]))
        .network_id(network_id)
        .network_secret(network_secret)
        .provider(ProviderConfig {
            name: "test".into(),
            endpoint: "http://localhost".into(),
            auth: ProviderAuth::Local,
            models: vec!["gpt-4o".into()],
        })
        .policy(RoutingPolicy::Balanced)
        .forwarding(ForwardingConfig::default())
        .transport(transport)
        .build()
        .expect("build node");

    let request_id = [0x55u8; 32];
    let origin_key = test_identity_key(0xEE);
    let phantom_origin = node_id_for_key(&origin_key);
    let fwd = forward_request_with_ttl(
        &network_key,
        network_id,
        request_id,
        "gpt-4o",
        0, // ttl=0 — handler must reject
        phantom_origin,
    );
    let framed = wrap_envelope(
        &origin_key,
        &network_id,
        octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
        bincode::serialize(&fwd).expect("forward body"),
        60,
    );

    let ctx = ReceiveContext {
        source_transport: "direct".into(),
        mission_id: [0u8; 32],
        sender_id: Some(phantom_origin.0),
    };
    let result = node.receive(&framed, &ctx).await;
    assert!(result.is_ok(), "ttl=0 frame should be accepted: {result:?}");

    let captured = sender.sent.lock().unwrap().clone();
    assert_eq!(
        captured.len(),
        1,
        "handler must emit exactly one reject envelope"
    );
    let env = decode_node_envelope(&captured[0]).expect("decode reject envelope");
    assert_eq!(
        env.payload_kind,
        octo_protocol::payload_kind::QUOTA_FORWARD_REJECT
    );
    let reject: ForwardRejectPayload =
        bincode::deserialize(&env.payload).expect("deserialize reject body");
    assert_eq!(reject.request_id, request_id);
    assert!(
        matches!(reject.reason, ForwardRejectReason::TtlExpired),
        "expected TtlExpired reason, got {:?}",
        reject.reason
    );
}

/// Integration: with `max_ttl=0` on node 0's forwarding config, a real
/// `route()` from node 0 sends a forward with `ttl=0` to node 1. The
/// handler at node 1 emits a `TtlExpired` reject which is picked up by
/// node 0's `handle_forward_reject`, resolving the pending oneshot.
/// `route()` then returns `ForwardRejected`. (Note: `route()` maps
/// `ForwardOutcome::Rejected(_)` to `RouterNodeError::ForwardRejected(NoProvider)`
/// regardless of the underlying reason — the wire-level reason
/// verification is covered by the test above.)
#[tokio::test]
async fn l2_inbound_ttl_exceeded_via_route() {
    let mut cluster = TestCluster::new(
        2,
        vec![
            vec!["gpt-3.5-turbo".into()],
            vec!["gpt-3.5-turbo".into(), "gpt-4o".into()],
        ],
    );
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // Seed node 0's gossip cache with node 1's gpt-4o capability.
    {
        let peer_id = cluster.nodes[1].node.config.node_id;
        let node = &*cluster.nodes[0].node;
        node.gossip_cache.lock().unwrap().merge(
            peer_id,
            vec![quota_router_core::node::provider::ProviderCapacity {
                provider_id: quota_router_core::node::provider::ProviderId([2u8; 32]),
                provider_name: "peer1".into(),
                router_node_id: peer_id,
                models: vec!["gpt-4o".into()],
                requests_remaining: 100,
                pricing: vec![quota_router_core::node::provider::ModelPricing {
                    model: "gpt-4o".into(),
                    price_per_1k_tokens: 5,
                }],
                status: quota_router_core::node::provider::ProviderHealth::Healthy,
                latency_ms: 200,
                success_rate_bps: 9500,
                last_updated: 0,
            }],
        );
    }

    // Set TTL=0 on node 0 — the forward it sends carries ttl=0 and the
    // receiving handler rejects it with TtlExpired.
    cluster.node_mut(0).await.config.forwarding.max_ttl = 0;
    cluster.node_mut(0).await.config.forwarding.forward_timeout = Duration::from_millis(200);

    let ctx = quota_router_integration_tests::make_request("gpt-4o");
    let result = cluster.nodes[0].route(&ctx, b"hello").await;
    assert!(
        matches!(
            result,
            Err(quota_router_core::node::RouterNodeError::ForwardRejected(_))
        ),
        "expected ForwardRejected from ttl=0 chain, got {:?}",
        result
    );
}
