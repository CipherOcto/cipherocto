//! Deep coverage tests for DRS — route computation, signing, mission routing,
//! relay policy evaluation, partition diagnostics, stealth config, trust
//! verification, and deterministic cache eviction.

use octo_network::drs::cache::RouteCache;
use octo_network::drs::domain::{RouteDomain, RouteScopeFlag};
use octo_network::drs::mission_routing::{
    relay_satisfies_constraints, BandwidthClass, GeoRegion, MissionRoutePolicy, PartitionMetrics,
    PartitionState, StealthConfig,
};
use octo_network::drs::revocation::RouteRevocation;
use octo_network::drs::route::{
    compare_routes, compute_transport_vector_root, DeterministicRoute, ReplayGuard, RouteHop,
    TransportVector,
};
use octo_network::drs::scoring::{compute_route_score, ScoringWeights};
use octo_network::drs::trust::{compute_trust_root, compute_trust_score, TrustEntry, TrustState};

fn make_route(
    id_byte: u8,
    trust: u64,
    bw: u16,
    lat: u16,
    censor: u16,
    cost: u64,
    epoch: u64,
) -> DeterministicRoute {
    let hops = vec![RouteHop {
        hop_index: 0,
        gateway_id: [0x02; 32],
        transport: TransportVector {
            transport_type: 1,
            transport_class: 1,
            reliability_score: 900_000,
            censorship_score: 800_000,
            cost_class: 100,
        },
    }];
    let mut route = DeterministicRoute {
        route_id: [0u8; 32],
        domain: RouteDomain::global(1),
        source_gateway: [id_byte; 32],
        destination_gateway: [0x02; 32],
        hop_count: 1,
        hops,
        transport_vector_root: [0u8; 32],
        trust_score: trust,
        trust_epoch: 1,
        bandwidth_class: bw,
        latency_class: lat,
        censorship_resistance_class: censor,
        route_cost: cost,
        route_epoch: epoch,
        valid_until_epoch: 0,
        signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
        signature: vec![0u8; 64],
    };
    route.transport_vector_root = compute_transport_vector_root(&route.hops);
    route.route_id = route.compute_route_id();
    route
}

fn policy() -> MissionRoutePolicy {
    MissionRoutePolicy {
        domain: RouteDomain::mission(1, [0xAA; 32]),
        allowed_regions: vec![GeoRegion::Global],
        min_trust_score: 0,
        min_bandwidth: BandwidthClass::Low,
        max_hops: 5,
        stealth: None,
    }
}

// ── Route computation ──

#[test]
fn test_compute_route_id_deterministic() {
    let route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    let id1 = route.compute_route_id();
    let id2 = route.compute_route_id();
    assert_eq!(id1, id2);
    assert_ne!(id1, [0u8; 32]);
    assert_eq!(route.route_id, id1);
}

#[test]
fn test_compute_route_id_different_for_different_routes() {
    let r1 = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    let mut r2 = r1.clone();
    r2.route_epoch = 200;
    assert_ne!(r1.compute_route_id(), r2.compute_route_id());
}

#[test]
fn test_to_signing_bytes_deterministic() {
    let route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    let b1 = route.to_signing_bytes();
    let b2 = route.to_signing_bytes();
    assert_eq!(b1, b2);
    assert!(!b1.is_empty());
}

#[test]
fn test_to_signing_bytes_excludes_signature() {
    let mut route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    let b1 = route.to_signing_bytes();
    route.signature = vec![0xFF; 64];
    let b2 = route.to_signing_bytes();
    assert_eq!(b1, b2);
}

#[test]
fn test_verify_signature_invalid_key() {
    let route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    assert!(!route.verify_signature(&octo_algo_ed25519::ed25519_algorithm_id(), &[0x42; 32]));
}

#[test]
fn test_validate_structure() {
    let route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    assert!(route.validate_structure().is_ok());

    let mut bad = route.clone();
    bad.route_id[0] ^= 1;
    assert!(bad.validate_structure().is_err());
}

#[test]
fn test_replay_guard() {
    let mut guard = ReplayGuard::new(100);
    let route = make_route(0xAA, 500, 100, 50, 200, 100, 100);
    assert!(guard.admit(&route, 100).is_ok());
    assert!(guard.admit(&route, 100).is_err());
    let stale = make_route(0xBB, 500, 100, 50, 200, 100, 1);
    assert!(guard.admit(&stale, 200).is_err());
}

// ── Compare routes ──

#[test]
fn test_compare_routes_higher_score_wins() {
    let r1 = make_route(0x01, 900, 100, 50, 200, 100, 100);
    let r2 = make_route(0x02, 500, 100, 50, 200, 100, 100);
    let weights = ScoringWeights::balanced();
    let s1 = compute_route_score(&r1, &weights).unwrap();
    let s2 = compute_route_score(&r2, &weights).unwrap();

    let ord = compare_routes(&r1, &r2, s1, s2);
    assert_eq!(ord, std::cmp::Ordering::Less);
}

#[test]
fn test_compare_routes_same_score_later_epoch_wins() {
    let r1 = make_route(0x01, 500, 100, 50, 200, 100, 50);
    let r2 = make_route(0x02, 500, 100, 50, 200, 100, 100);
    let ord = compare_routes(&r1, &r2, 1000, 1000);
    // Same score, higher (later) route_epoch sorts first.
    assert_eq!(ord, std::cmp::Ordering::Greater);
}

// ── Route cache eviction ──

#[test]
fn test_cache_evict_expired() {
    let mut cache = RouteCache::new(100);

    let r1 = make_route(0x01, 500, 100, 50, 200, 100, 1);
    let r2 = make_route(0x02, 500, 100, 50, 200, 100, 1);

    cache.insert(r1, 500, 1).unwrap();
    cache.insert(r2, 500, 1).unwrap();
    assert_eq!(cache.len(), 2);

    let removed = cache.evict_expired(100, 50); // max_age=50, current=100, first_seen=1 → 99 > 50
    assert_eq!(removed, 2);
    assert!(cache.is_empty());
}

#[test]
fn test_cache_update_existing() {
    let mut cache = RouteCache::new(100);

    let r1 = make_route(0x01, 500, 100, 50, 200, 100, 1);
    let is_new = cache.insert(r1.clone(), 500, 1).unwrap();
    assert!(is_new);

    let is_new = cache.insert(r1, 600, 2).unwrap(); // update
    assert!(!is_new);
    assert_eq!(cache.len(), 1);
}

// ── Mission routing policies ──

#[test]
fn test_relay_satisfies_policy_basic() {
    let mut p = policy();
    p.min_trust_score = 100;
    assert!(relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Medium,
        500,
        64500,
        &p,
    ));
}

#[test]
fn test_relay_satisfies_policy_trust_gate() {
    let mut p = policy();
    p.min_trust_score = 1000;
    assert!(!relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Medium,
        500,
        64500,
        &p,
    ));
}

#[test]
fn test_relay_satisfies_policy_geo_isolation() {
    let mut p = policy();
    p.allowed_regions = vec![GeoRegion::Europe];
    assert!(relay_satisfies_constraints(
        500,
        GeoRegion::Europe,
        BandwidthClass::Medium,
        500,
        64500,
        &p,
    ));
    assert!(!relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Medium,
        500,
        64500,
        &p,
    ));
}

#[test]
fn test_relay_satisfies_policy_bandwidth_gate() {
    let mut p = policy();
    p.min_bandwidth = BandwidthClass::High;
    assert!(!relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Low,
        500,
        64500,
        &p,
    ));
}

#[test]
fn test_relay_satisfies_policy_stealth() {
    let mut p = policy();
    p.stealth = Some(StealthConfig {
        min_censorship_resistance: 800,
        blocked_asns: vec![],
    });

    assert!(!relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Medium,
        300,
        64500,
        &p,
    ));
    assert!(relay_satisfies_constraints(
        500,
        GeoRegion::NorthAmerica,
        BandwidthClass::Medium,
        900,
        64500,
        &p,
    ));
}

#[test]
fn test_mission_policy_validation() {
    let p = policy();
    assert_eq!(p.allowed_regions, vec![GeoRegion::Global]);
    assert_eq!(p.min_trust_score, 0);
    assert_eq!(p.max_hops, 5);
    assert!(p.stealth.is_none());
    assert!(p.validate().is_ok());

    let mut global = p.clone();
    global.domain = RouteDomain::global(1);
    assert!(global.validate().is_err());
}

// ── StealthConfig default ──

#[test]
fn test_stealth_config_default() {
    let s = StealthConfig::default();
    assert_eq!(s.min_censorship_resistance, 0);
    assert!(s.blocked_asns.is_empty());
}

// ── Partition resilience ──

#[test]
fn test_partition_state_computation() {
    assert_eq!(
        PartitionMetrics::compute_state(10, 10),
        PartitionState::Healthy
    );
    assert_eq!(
        PartitionMetrics::compute_state(10, 9),
        PartitionState::Healthy
    );
    assert_eq!(
        PartitionMetrics::compute_state(10, 8),
        PartitionState::Degraded
    );
    assert_eq!(
        PartitionMetrics::compute_state(10, 7),
        PartitionState::Degraded
    );
    assert_eq!(
        PartitionMetrics::compute_state(10, 5),
        PartitionState::Partitioned
    );
    assert_eq!(
        PartitionMetrics::compute_state(10, 0),
        PartitionState::Partitioned
    );
    assert_eq!(
        PartitionMetrics::compute_state(0, 0),
        PartitionState::Healthy
    );
}

// ── GeoRegion enum ──

#[test]
fn test_geo_region_variants() {
    assert_eq!(GeoRegion::NorthAmerica as u16, 0x0001);
    assert_eq!(GeoRegion::Europe as u16, 0x0002);
    assert_eq!(GeoRegion::Asia as u16, 0x0003);
    assert_eq!(GeoRegion::SouthAmerica as u16, 0x0004);
    assert_eq!(GeoRegion::Africa as u16, 0x0005);
    assert_eq!(GeoRegion::Oceania as u16, 0x0006);
    assert_eq!(GeoRegion::MiddleEast as u16, 0x0007);
    assert_eq!(GeoRegion::Global as u16, 0x0008);
}

// ── BandwidthClass ──

#[test]
fn test_bandwidth_class_ordering() {
    assert!(BandwidthClass::Low < BandwidthClass::Medium);
    assert!(BandwidthClass::Medium < BandwidthClass::High);
}

// ── Trust score edge cases ──

#[test]
fn test_trust_score_normalizes_composite() {
    assert_eq!(compute_trust_score(0).unwrap(), 0);
    assert_eq!(compute_trust_score(4_750_000).unwrap(), 500_000);
    assert_eq!(compute_trust_score(9_500_000).unwrap(), 1_000_000);
    assert!(compute_trust_score(9_500_001).is_err());
}

#[test]
fn test_trust_state_rejects_forged_score_and_missing_entry() {
    let mut state = TrustState::from_entries(
        vec![TrustEntry {
            gateway_id: [0x01; 32],
            composite: 1_000_000,
        }],
        1,
    )
    .unwrap();
    let root = state.root();
    state.verify_commitment(&root).unwrap();
    let route = make_route(
        0x01,
        compute_trust_score(1_000_000).unwrap(),
        100,
        50,
        200,
        100,
        1,
    );
    assert!(state.verify_route_trust(&route).is_ok());

    let mut forged = route.clone();
    forged.trust_score += 1;
    forged.route_id = forged.compute_route_id();
    assert!(state.verify_route_trust(&forged).is_err());

    let missing = make_route(
        0x02,
        compute_trust_score(1_000_000).unwrap(),
        100,
        50,
        200,
        100,
        1,
    );
    assert!(state.verify_route_trust(&missing).is_err());
}

// ── RouteScopeFlag ──

#[test]
fn test_route_scope_flag_to_u64() {
    assert_eq!(RouteScopeFlag::Global.to_u64(), 0x0001);
    assert_eq!(RouteScopeFlag::Consensus.to_u64(), 0x0020);
}

// ── RouteDomain ──

#[test]
fn test_route_domain_hash_different_networks() {
    let d1 = RouteDomain::global(1);
    let d2 = RouteDomain::global(2);
    assert_ne!(d1.domain_hash(), d2.domain_hash());
}

// ── Independent wire vectors (RFC-0856 §Test Vectors) ──

#[test]
fn test_independent_wire_vectors() {
    use octo_network::drs::route::compute_transport_vector_root;

    let alg = *octo_algo_ed25519::ed25519_algorithm_id().as_bytes();
    assert_eq!(hex::encode(alg), "ca2694013a675a39986f60270097d5b9");

    let domain = RouteDomain::global(1);
    let mut encoded = Vec::new();
    domain.encode(&mut encoded);
    assert_eq!(encoded.len(), 44);
    assert_eq!(
        blake3::hash(&{
            let mut b = Vec::new();
            b.extend_from_slice(b"octo:drs:domain:v1");
            b.extend_from_slice(&encoded);
            b
        })
        .to_hex()
        .to_string(),
        "0c29b80157b54e895531e407fc1ce9231bcd24513796f982d533ff4834df5d75"
    );

    let transport = TransportVector {
        transport_type: 1,
        transport_class: 1,
        reliability_score: 900_000,
        censorship_score: 700_000,
        cost_class: 3,
    };
    let hops = vec![
        RouteHop {
            hop_index: 0,
            gateway_id: [0x21; 32],
            transport: transport.clone(),
        },
        RouteHop {
            hop_index: 1,
            gateway_id: [0x22; 32],
            transport: transport.clone(),
        },
        RouteHop {
            hop_index: 2,
            gateway_id: [0x23; 32],
            transport,
        },
    ];
    let mut route = DeterministicRoute {
        route_id: [0u8; 32],
        domain,
        source_gateway: [0x11; 32],
        destination_gateway: [0x33; 32],
        hop_count: 3,
        hops,
        transport_vector_root: [0u8; 32],
        trust_score: 500_000,
        trust_epoch: 7,
        bandwidth_class: 50_000,
        latency_class: 30_000,
        censorship_resistance_class: 60_000,
        route_cost: 1_500,
        route_epoch: 42,
        valid_until_epoch: 100,
        signing_algorithm: alg,
        signature: vec![],
    };
    route.transport_vector_root = compute_transport_vector_root(&route.hops);
    assert_eq!(
        hex::encode(route.transport_vector_root),
        "00ef8a2deecd9057b238c3a7b66ca0f372857ecc8eff8c2d144fec6488cd3ab7"
    );
    assert_eq!(
        hex::encode(compute_transport_vector_root(&[])),
        "788e5c9decd6def5ab75a3e5e89160f2ca0092503ecd01c2fc5925af2b2b74b6"
    );

    route.route_id = route.compute_route_id();
    assert_eq!(
        hex::encode(route.route_id),
        "faa532b87a924ed6f1f70afdfc4f3fc24333c8358cfb0fe3aee80a42f7619697"
    );
    let signing = route.to_signing_bytes();
    assert_eq!(signing.len(), 412);
    assert_eq!(
        blake3::hash(&signing).to_hex().to_string(),
        "c61563f4d954a6bbb1fdc73830861fccac8387e8816f5eeab3a5e6fe18a42815"
    );

    let entries = vec![
        TrustEntry {
            gateway_id: [0x21; 32],
            composite: 4_750_000,
        },
        TrustEntry {
            gateway_id: [0x22; 32],
            composite: 1_000_000,
        },
        TrustEntry {
            gateway_id: [0x23; 32],
            composite: 9_500_000,
        },
    ];
    let root = compute_trust_root(&entries, 7).unwrap();
    assert_eq!(
        hex::encode(root.trust_root),
        "135b59d0e5304f1635e98b6c3df02b0856724f63641508e90a1d16605e95ea20"
    );
    assert_eq!(
        hex::encode(compute_trust_root(&[], 7).unwrap().trust_root),
        "b71a8b8f95791d3ed3cf497cf6a2a28bc47f8afa782770836bf520a1f5fc2649"
    );

    let revocation = RouteRevocation {
        version: 1,
        gateway_id: [0x11; 32],
        domain,
        route_ids: vec![[0x01; 32], [0x02; 32]],
        revocation_epoch: 50,
        signing_algorithm: alg,
        signature: vec![],
    };
    let rev_signing = revocation.to_signing_bytes();
    assert_eq!(rev_signing.len(), 196);
    assert_eq!(
        blake3::hash(&rev_signing).to_hex().to_string(),
        "010ecea1c906e06acf83825284b7ab3ae26f6627d8bec7bf1fd20bafe100da31"
    );
}
