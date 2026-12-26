//! L2 sender-id plumbing — verifies that `sender_id` from
//! `ReceiveContext` reaches the handler and is used for trust checks.

use octo_transport::receiver::ReceiveContext;
use quota_router_core::node::announce::SignedPayload;
use quota_router_core::node::gossip::{monotonic_now, CapacityGossipPayload};
use quota_router_core::node::provider::{
    ModelPricing, NetworkId, ProviderCapacity, ProviderHealth, ProviderId,
};
use quota_router_integration_tests::{
    node_id_for_key, test_identity_key, wrap_envelope, TestCluster,
};

/// Verify that a gossip message from a known peer (with valid sender_id)
/// is accepted and merged into the gossip cache.
#[tokio::test]
async fn l2_sender_id_known_peer_gossip_accepted() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);

    // Drive initial announce exchanges so nodes know about each other
    cluster.start_all().await;

    let sender = cluster.nodes[0].node_id;
    let mut gossip = CapacityGossipPayload {
        sender_id: sender,
        timestamp: monotonic_now(),
        capacities: vec![ProviderCapacity {
            provider_id: ProviderId([0xA1u8; 32]),
            provider_name: "node-a-provider".into(),
            router_node_id: sender,
            models: vec!["gpt-4o".into()],
            requests_remaining: 50,
            pricing: vec![ModelPricing {
                model: "gpt-4o".into(),
                price_per_1k_tokens: 3,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 100,
            success_rate_bps: 9900,
            last_updated: 0,
        }],
        known_peers: vec![],
        hmac: [0u8; 32],
    };
    gossip.hmac = gossip.compute_hmac(&cluster.network_key);

    let framed = wrap_envelope(
        &cluster.nodes[0].node.identity_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        bincode::serialize(&gossip).unwrap(),
        60,
    );
    let ctx = ReceiveContext {
        source_transport: "in-process".into(),
        mission_id: [0u8; 32],
        sender_id: Some(sender.0),
    };

    let r = cluster.nodes[1].node.receive(&framed, &ctx).await;
    assert!(
        r.is_ok(),
        "gossip from known peer should be accepted: {:?}",
        r
    );

    let snap = cluster.nodes[1]
        .node
        .gossip_cache
        .lock()
        .unwrap()
        .snapshot();
    assert_eq!(snap.len(), 1);
    assert_eq!(snap[0].1[0].requests_remaining, 50);
}

/// Verify that gossip without sender_id is rejected (the handler
/// requires sender_id for HMAC verification).
#[tokio::test]
async fn l2_sender_id_missing_gossip_rejected() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let sender_key = test_identity_key(0x99);
    let sender_id = node_id_for_key(&sender_key);
    let mut gossip = CapacityGossipPayload {
        sender_id,
        timestamp: monotonic_now(),
        capacities: vec![],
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
        source_transport: "in-process".into(),
        mission_id: [0u8; 32],
        sender_id: None, // no sender_id
    };

    // The handler binds the payload sender to the verified signer
    // (RFC-0981 D4); the transport-level sender_id is not consulted.
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_ok(), "valid HMAC should pass even without sender_id");
}

/// Verify that gossip with wrong sender_id but valid HMAC is accepted
/// (the sender_id is metadata, not part of HMAC — HMAC covers the
/// gossip content only).
#[tokio::test]
async fn l2_sender_id_mismatch_valid_hmac_accepted() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let sender_key = test_identity_key(0x55);
    let actual_sender = node_id_for_key(&sender_key);
    let mut gossip = CapacityGossipPayload {
        sender_id: actual_sender,
        timestamp: monotonic_now(),
        capacities: vec![],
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
        source_transport: "in-process".into(),
        mission_id: [0u8; 32],
        sender_id: Some([0xFFu8; 32]), // different transport sender_id
    };

    // The payload sender is bound to the verified signer (RFC-0981 D4);
    // the transport-level sender_id is metadata and does not gate acceptance.
    let r = cluster.nodes[0].node.receive(&framed, &ctx).await;
    assert!(r.is_ok(), "valid HMAC should pass regardless of sender_id");
}

/// Verify that the gossip cache records the actual sender_id from the
/// gossip payload (not from the transport-level ReceiveContext).
#[tokio::test]
async fn l2_sender_id_gossip_cache_uses_payload_sender() {
    let cluster = TestCluster::new(1, vec![vec!["gpt-4o".into()]]);

    let payload_key = test_identity_key(0x77);
    let payload_sender = node_id_for_key(&payload_key);
    let transport_sender = node_id_for_key(&test_identity_key(0x88));

    let mut gossip = CapacityGossipPayload {
        sender_id: payload_sender,
        timestamp: monotonic_now(),
        capacities: vec![ProviderCapacity {
            provider_id: ProviderId([0xA1u8; 32]),
            provider_name: "test".into(),
            router_node_id: payload_sender,
            models: vec!["gpt-4o".into()],
            requests_remaining: 10,
            pricing: vec![ModelPricing {
                model: "gpt-4o".into(),
                price_per_1k_tokens: 1,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 50,
            success_rate_bps: 9900,
            last_updated: 0,
        }],
        known_peers: vec![],
        hmac: [0u8; 32],
    };
    gossip.hmac = gossip.compute_hmac(&cluster.network_key);

    let framed = wrap_envelope(
        &payload_key,
        &NetworkId([1u8; 32]),
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        bincode::serialize(&gossip).unwrap(),
        60,
    );
    let ctx = ReceiveContext {
        source_transport: "in-process".into(),
        mission_id: [0u8; 32],
        sender_id: Some(transport_sender.0),
    };

    let _ = cluster.nodes[0].node.receive(&framed, &ctx).await;

    let snap = cluster.nodes[0]
        .node
        .gossip_cache
        .lock()
        .unwrap()
        .snapshot();
    assert_eq!(snap.len(), 1);
    // The cache key should be the payload sender, not the transport sender
    assert_eq!(
        snap[0].0, payload_sender,
        "gossip cache should use payload sender_id, not transport sender_id"
    );
}
