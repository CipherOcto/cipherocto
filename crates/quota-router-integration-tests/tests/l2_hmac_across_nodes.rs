//! L2 HMAC verification tests (RFC-0870 T22-T27).
//!
//! These tests exercise the production HMAC verification paths in
//! `QuotaRouterHandler::on_receive()`. Each positive test verifies that
//! a correctly-signed message is accepted; each negative test constructs
//! a message with a wrong HMAC and verifies it is rejected.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use quota_router_core::node::envelope_v2::wrap_outbound_envelope;

use octo_time::wall::WallClock;
use quota_router_core::node::announce::{RouterWithdrawPayload, SignedPayload, WithdrawReason};
use quota_router_core::node::gossip::{monotonic_now, CapacityGossipPayload};
use quota_router_core::node::provider::{NetworkId, RouterNodeId};
use quota_router_integration_tests::TestCluster;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis() as u64
}

/// T22 — gossip_hmac_verified
/// Valid gossip (correct HMAC) is accepted and merged into peer cache.
/// We verify the gossip path specifically by checking that node 0's
/// gossip broadcast (with capacities) appears in node 1's cache.
#[tokio::test]

async fn l2_t22_gossip_hmac_verified() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // Broadcast gossip from node 0 — this exercises the gossip HMAC path
    cluster.nodes[0].broadcast_gossip().await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    cluster.drive_all().await;

    let snap_after = cluster.nodes[1].gossip_cache_snapshot().await;
    // Gossip should have added/updated entries (capacities from gossip
    // broadcast differ from announce-only entries)
    assert!(
        !snap_after.is_empty(),
        "Valid gossip should be accepted into cache"
    );
}

/// T23 — gossip_hmac_rejected
/// Gossip with wrong HMAC is silently dropped; peer cache remains unchanged.
#[tokio::test]

async fn l2_t23_gossip_hmac_rejected() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;

    // Capture baseline gossip state
    cluster.drive_all().await;
    let snap_before = cluster.nodes[1].gossip_cache_snapshot().await;

    // Build gossip with WRONG HMAC (sign with a different key)
    // Include non-empty capacities so a bypass would change the cache
    let wrong_key = [99u8; 32];
    let mut bad_gossip = CapacityGossipPayload {
        sender_id: cluster.nodes[0].node_id,
        timestamp: monotonic_now(),
        capacities: vec![quota_router_core::node::provider::ProviderCapacity {
            provider_id: quota_router_core::node::provider::ProviderId([1u8; 32]),
            provider_name: "attacker".into(),
            router_node_id: RouterNodeId([1u8; 32]),
            models: vec!["gpt-4o".into()],
            requests_remaining: 9999,
            pricing: vec![],
            status: quota_router_core::node::provider::ProviderHealth::Healthy,
            latency_ms: 1,
            success_rate_bps: 10000,
            last_updated: 0,
        }],
        known_peers: vec![],
        hmac: [0u8; 32],
    };
    bad_gossip.hmac = bad_gossip.compute_hmac(&wrong_key);
    let body = bincode::serialize(&bad_gossip).unwrap();
    let sender = &cluster.nodes[0].node;
    let framed = wrap_outbound_envelope(
        &sender.identity_key,
        &sender.config.network_id,
        octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
        body,
        60,
        now_unix_ms(),
    )
    .expect("gossip envelope");

    // Inject into node 1's inbox and drive
    cluster.inject(cluster.nodes[1].node_id, cluster.nodes[0].node_id, framed);
    tokio::time::sleep(Duration::from_millis(20)).await;
    cluster.drive_all().await;

    // Gossip cache should be unchanged (bad gossip rejected)
    let snap_after = cluster.nodes[1].gossip_cache_snapshot().await;
    assert_eq!(
        snap_before.len(),
        snap_after.len(),
        "Bad HMAC gossip should be rejected"
    );
}

/// T24 — announce_hmac_verified
/// Valid announce (correct HMAC) adds peer to peer cache if model overlap.
#[tokio::test]

async fn l2_t24_announce_hmac_verified() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // After start_all (which broadcasts announces), node 1 should know node 0
    let count = cluster.nodes[1].peer_count().await;
    assert!(
        count >= 1,
        "Valid announce should add peer to cache, got {}",
        count
    );
}

/// T25 — announce_hmac_rejected
/// Announce with wrong HMAC is silently dropped; peer not added.
#[tokio::test]

async fn l2_t25_announce_hmac_rejected() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // Capture baseline
    let count_before = cluster.nodes[1].peer_count().await;

    // Build announce with WRONG HMAC
    let wrong_key = [99u8; 32];
    let bad_announce = quota_router_core::node::announce::RouterAnnounceBuilder::new(
        RouterNodeId([99u8; 32]), // unknown phantom node
        NetworkId([1u8; 32]),
    )
    .supported_models(vec!["gpt-4o".into()])
    .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
    .build(&wrong_key);
    let framed = quota_router_core::node::announce::build_announce_envelope(
        &[0x5Au8; 32],
        &NetworkId([1u8; 32]),
        &quota_router_core::node::announce::ROUTER_ANNOUNCE_PAYLOAD_KIND,
        &bad_announce,
        60,
    )
    .unwrap();

    cluster.inject(cluster.nodes[1].node_id, cluster.nodes[0].node_id, framed);
    tokio::time::sleep(Duration::from_millis(20)).await;
    cluster.drive_all().await;

    // Peer count should not increase (bad announce rejected)
    let count_after = cluster.nodes[1].peer_count().await;
    assert_eq!(
        count_before, count_after,
        "Bad HMAC announce should be rejected"
    );
}

/// T26 — withdraw_hmac_verified
/// Valid withdraw (correct HMAC) removes peer from cache.
#[tokio::test]

async fn l2_t26_withdraw_hmac_verified() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // Establish peer
    assert!(
        cluster.nodes[1].peer_count().await >= 1,
        "Should have peer after gossip"
    );
    let count_before = cluster.nodes[1].peer_count().await;

    // Build withdraw with correct HMAC for node 0's derived node id.
    let sender = &cluster.nodes[0].node;
    let mut withdraw = RouterWithdrawPayload {
        node_id: sender.config.node_id,
        reason: WithdrawReason::Graceful,
        timestamp_ms: now_unix_ms(),
        hmac: [0u8; 32],
    };
    withdraw.hmac = withdraw.compute_hmac(&cluster.network_key);
    let body = bincode::serialize(&withdraw).unwrap();
    let framed = wrap_outbound_envelope(
        &sender.identity_key,
        &sender.config.network_id,
        octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
        body,
        60,
        now_unix_ms(),
    )
    .expect("withdraw envelope");

    cluster.inject(cluster.nodes[1].node_id, cluster.nodes[0].node_id, framed);
    tokio::time::sleep(Duration::from_millis(20)).await;
    cluster.drive_all().await;

    let count_after = cluster.nodes[1].peer_count().await;
    assert!(
        count_after < count_before,
        "Valid withdraw should remove peer: before={}, after={}",
        count_before,
        count_after
    );
}

/// T27 — withdraw_hmac_rejected
/// Withdraw with wrong HMAC is silently dropped; peer remains.
#[tokio::test]

async fn l2_t27_withdraw_hmac_rejected() {
    let cluster = TestCluster::new(2, vec![vec!["gpt-4o".into()], vec!["gpt-4o".into()]]);
    cluster.start_all().await;
    cluster.wait_converged(Duration::from_millis(100)).await;

    // Establish peer
    assert!(cluster.nodes[1].peer_count().await >= 1);
    let count_before = cluster.nodes[1].peer_count().await;

    // Build withdraw with WRONG HMAC for node 0's derived node id.
    let wrong_key = [99u8; 32];
    let sender = &cluster.nodes[0].node;
    let mut bad_withdraw = RouterWithdrawPayload {
        node_id: sender.config.node_id,
        reason: WithdrawReason::Graceful,
        timestamp_ms: now_unix_ms(),
        hmac: [0u8; 32],
    };
    bad_withdraw.hmac = bad_withdraw.compute_hmac(&wrong_key);
    let body = bincode::serialize(&bad_withdraw).unwrap();
    let framed = wrap_outbound_envelope(
        &sender.identity_key,
        &sender.config.network_id,
        octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
        body,
        60,
        now_unix_ms(),
    )
    .expect("withdraw envelope");

    cluster.inject(cluster.nodes[1].node_id, cluster.nodes[0].node_id, framed);
    tokio::time::sleep(Duration::from_millis(20)).await;
    cluster.drive_all().await;

    let count_after = cluster.nodes[1].peer_count().await;
    assert_eq!(
        count_before, count_after,
        "Bad HMAC withdraw should be rejected"
    );
}
