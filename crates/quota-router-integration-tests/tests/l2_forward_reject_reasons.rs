//! L2 forward reject reasons — exercises every `ForwardRejectReason`
//! variant through the production `node.receive()` → handler path.

use octo_time::wall::WallClock;
use octo_transport::receiver::ReceiveContext;
use quota_router_core::node::announce::SignedPayload;
use quota_router_core::node::forward::ForwardRequestPayload;
use quota_router_core::node::gossip::{monotonic_now, CapacityGossipPayload};
use quota_router_core::node::provider::{
    ModelPricing, NetworkId, ProviderCapacity, ProviderHealth, ProviderId, RouterNodeId,
};

use quota_router_integration_tests::{
    make_request, node_id_for_key, test_identity_key, wrap_envelope, TestCluster,
};

fn make_fwd_request(request_id: [u8; 32], model: &str, ttl: u8) -> ForwardRequestPayload {
    ForwardRequestPayload {
        request_id,
        network_id: NetworkId([1u8; 32]),
        context: make_request(model),
        payload: b"test-payload".to_vec(),
        ttl,
        origin_node: RouterNodeId([0xAAu8; 32]),
        hop_count: 0,
        created_at: monotonic_now(),
        hmac: [0u8; 32],
    }
}

/// ForwardRequest with TTL=0 → handler rejects with TtlExpired.
#[tokio::test]
async fn l2_reject_ttl_expired() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let mut req = make_fwd_request([1u8; 32], "gpt-4o", 0);
    // `ff0ea7293` made HMAC verification the default: a sender the transport
    // did not identify must present a valid HMAC. With a zeroed `hmac` this
    // request is refused at authentication and never reaches the TTL check,
    // which is not what this test is about.
    req.hmac = req.compute_hmac(&cluster.network_key);
    let sender_key = test_identity_key(0xAA);
    let framed = wrap_envelope(
        &sender_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
        bincode::serialize(&req).unwrap(),
        60,
    );
    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: None,
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(
        r.is_ok(),
        "TTL=0 should be accepted and rejected internally"
    );
}

/// ForwardRequest for unknown model → NoProvider rejection.
#[tokio::test]
async fn l2_reject_no_provider() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let mut req = make_fwd_request([2u8; 32], "nonexistent-model", 3);
    // Same reason as above: authenticate so the request reaches the provider
    // lookup this test is about.
    req.hmac = req.compute_hmac(&cluster.network_key);
    let sender_key = test_identity_key(0xAA);
    let framed = wrap_envelope(
        &sender_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
        bincode::serialize(&req).unwrap(),
        60,
    );
    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: None,
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_ok());
}

/// CapacityGossip with valid HMAC merges into gossip cache.
#[tokio::test]
async fn l2_gossip_valid_hmac_merges() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);

    let sender_key = test_identity_key(0x55);
    let sender = node_id_for_key(&sender_key);
    let mut gossip = CapacityGossipPayload {
        sender_id: sender,
        timestamp: monotonic_now(),
        capacities: vec![ProviderCapacity {
            provider_id: ProviderId([0xA1u8; 32]),
            provider_name: "remote-provider".into(),
            router_node_id: sender,
            models: vec!["gpt-4o".into()],
            requests_remaining: 100,
            pricing: vec![ModelPricing {
                model: "gpt-4o".into(),
                price_per_1k_tokens: 5,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 150,
            success_rate_bps: 9800,
            last_updated: 0,
        }],
        known_peers: vec![],
        hmac: [0u8; 32],
    };
    gossip.hmac = gossip.compute_hmac(&cluster.network_key);
    let framed = wrap_envelope(
        &sender_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        bincode::serialize(&gossip).unwrap(),
        60,
    );

    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(sender.0),
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_ok());

    let snap = cluster.nodes[0]
        .node
        .gossip_cache
        .lock()
        .unwrap()
        .snapshot();
    assert_eq!(snap.len(), 1, "gossip should have 1 entry after merge");
    assert_eq!(snap[0].0, sender);
    assert_eq!(snap[0].1[0].requests_remaining, 100);
}

/// CapacityGossip with invalid HMAC is rejected.
#[tokio::test]
async fn l2_gossip_invalid_hmac_rejected() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let sender_key = test_identity_key(0x66);
    let sender_id = node_id_for_key(&sender_key);
    let gossip = CapacityGossipPayload {
        sender_id,
        timestamp: monotonic_now(),
        capacities: vec![],
        known_peers: vec![],
        hmac: [0u8; 32], // wrong HMAC
    };
    let framed = wrap_envelope(
        &sender_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        bincode::serialize(&gossip).unwrap(),
        60,
    );

    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(sender_id.0),
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_err(), "invalid HMAC should be rejected");
}

/// CapacityGossip known_peers populates peer cache.
#[tokio::test]
async fn l2_gossip_known_peers_populates_cache() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let peer_a = RouterNodeId([0xAAu8; 32]);
    let peer_b = RouterNodeId([0xBBu8; 32]);
    let sender_key = test_identity_key(0x77);
    let sender_id = node_id_for_key(&sender_key);
    let mut gossip = CapacityGossipPayload {
        sender_id,
        timestamp: monotonic_now(),
        capacities: vec![],
        known_peers: vec![peer_a, peer_b],
        hmac: [0u8; 32],
    };
    gossip.hmac = gossip.compute_hmac(&cluster.network_key);
    let framed = wrap_envelope(
        &sender_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        bincode::serialize(&gossip).unwrap(),
        60,
    );

    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(sender_id.0),
    };
    let _ = cluster.nodes[0].node.receive(&framed, &ctx).await;

    let peers = cluster.nodes[0].node.peer_count();
    assert!(
        peers >= 2,
        "known_peers should populate cache, got {}",
        peers
    );
}

/// RouterAnnounce with valid HMAC adds peer if model overlap.
#[tokio::test]
async fn l2_announce_valid_adds_peer() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let announce_key = test_identity_key(0x5A);
    let peer_id = node_id_for_key(&announce_key);
    let announce = quota_router_core::node::announce::RouterAnnounceBuilder::new(
        peer_id,
        NetworkId([1u8; 32]),
    )
    .supported_models(vec!["gpt-4o".into()])
    .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
    .build(&cluster.network_key);
    let framed = quota_router_core::node::announce::build_announce_envelope(
        &announce_key,
        &NetworkId([1u8; 32]),
        &quota_router_core::node::announce::ROUTER_ANNOUNCE_PAYLOAD_KIND,
        &announce,
        60,
    )
    .unwrap();

    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(peer_id.0),
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_ok());

    let peers = cluster.nodes[0].node.peer_count();
    assert!(peers >= 1, "announce should add peer, got {}", peers);
}

/// RouterAnnounce with invalid HMAC is rejected.
#[tokio::test]
async fn l2_announce_invalid_hmac_rejected() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let announce_key = test_identity_key(0x5A);
    let peer_id = node_id_for_key(&announce_key);
    let announce = quota_router_core::node::announce::RouterAnnounceBuilder::new(
        peer_id,
        NetworkId([1u8; 32]),
    )
    .supported_models(vec!["gpt-4o".into()])
    .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
    // Signed under the wrong key on purpose.
    .build(&[0xEEu8; 32]);
    let framed = quota_router_core::node::announce::build_announce_envelope(
        &announce_key,
        &NetworkId([1u8; 32]),
        &quota_router_core::node::announce::ROUTER_ANNOUNCE_PAYLOAD_KIND,
        &announce,
        60,
    )
    .unwrap();

    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(peer_id.0),
    };
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_err());
}

/// RouterWithdraw with valid HMAC removes peer.
#[tokio::test]
async fn l2_withdraw_removes_peer() {
    use quota_router_core::node::announce::{RouterWithdrawPayload, WithdrawReason};

    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    // First add the peer via announce
    let announce_key = test_identity_key(0x5A);
    let peer_id = node_id_for_key(&announce_key);
    let announce = quota_router_core::node::announce::RouterAnnounceBuilder::new(
        peer_id,
        NetworkId([1u8; 32]),
    )
    .supported_models(vec!["gpt-4o".into()])
    .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
    .build(&cluster.network_key);
    let ctx = ReceiveContext {
        source_transport: "test".into(),
        mission_id: [0u8; 32],
        sender_id: Some(peer_id.0),
    };
    let framed_announce = quota_router_core::node::announce::build_announce_envelope(
        &announce_key,
        &NetworkId([1u8; 32]),
        &quota_router_core::node::announce::ROUTER_ANNOUNCE_PAYLOAD_KIND,
        &announce,
        60,
    )
    .unwrap();
    let _ = cluster.nodes[0].node.receive(&framed_announce, &ctx).await;
    assert!(cluster.nodes[0].node.peer_count() >= 1);

    // Now withdraw
    let mut withdraw = RouterWithdrawPayload {
        node_id: peer_id,
        reason: WithdrawReason::Graceful,
        timestamp_ms: octo_time::wall::SystemClock.unix_millis(),
        hmac: [0u8; 32],
    };
    withdraw.hmac = withdraw.compute_hmac(&cluster.network_key);
    let framed = wrap_envelope(
        &announce_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
        bincode::serialize(&withdraw).unwrap(),
        60,
    );
    let _ = cluster.nodes[0].node.receive(&framed, &ctx).await;

    // Withdraw removes from peer_cache.direct
    let cache = cluster.nodes[0].node.peer_cache.lock().unwrap();
    assert!(
        !cache.direct_ids().contains(&peer_id),
        "withdrawn peer should not be in peer_cache.direct"
    );
}
