//! Deterministic Route Selection (DRS) -- RFC-0856
//!
//! Selects optimal routes across deterministic overlay networks
//! using trust-weighted scoring and deterministic eviction.

pub mod admission;
pub mod cache;
pub mod domain;
pub mod error;
pub mod mission_routing;
pub mod multipath;
pub mod revocation;
pub mod route;
pub mod scoring;
pub mod trust;

pub use admission::{admit_route, apply_revocation, AdmissionInput, AdmittedRoute, RelayMetadata};
pub use cache::{RouteCache, RouteCacheEntry};
pub use domain::{route_scope_from_discovery, RouteDomain, RouteScopeFlag};
pub use error::DrsError;
pub use mission_routing::{
    BandwidthClass, GeoRegion, MissionRoutePolicy, PartitionMetrics, PartitionState, StealthConfig,
};
pub use multipath::{MultiPathPolicy, MultiPathRoute, ScoredRoute};
pub use octo_ident::AlgorithmId;
pub use revocation::{RevocationRecord, RevocationRegistry, RouteRevocation};
pub use route::{
    compare_routes, compute_transport_vector_root, select_best_route, DeterministicRoute,
    ReplayGuard, RouteHop, TransportVector, DEFAULT_REPLAY_WINDOW, DRS_PROTOCOL_VERSION, MAX_HOPS,
};
pub use scoring::{active_weights, compute_route_score, ScoringWeights, WEIGHT_SCALE};
pub use trust::{
    compute_trust_root, compute_trust_score, normalize_relay_score, TrustEntry, TrustRoot,
    TrustState, DRS_TRUST_MAX, RELAY_COMPOSITE_MAX,
};

/// Maximum routes per cache
pub const MAX_ROUTES_PER_CACHE: u32 = 10_000;

/// Default route cache max age in epochs (RFC-0856 §15.2)
pub const DEFAULT_ROUTE_CACHE_MAX_AGE: u64 = 100;

/// Sentinel value for `valid_until_epoch` meaning the route has no expiry.
/// Routes with `valid_until_epoch == 0` are not expired by the expiry field;
/// they remain subject to cache max-age eviction and revocation.
pub const ROUTE_NO_EXPIRY: u64 = 0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::route::{compute_transport_vector_root, RouteHop, TransportVector};

    fn sample_route() -> DeterministicRoute {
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
            source_gateway: [0x01; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 500_000,
            trust_epoch: 7,
            bandwidth_class: 100,
            latency_class: 50,
            censorship_resistance_class: 200,
            route_cost: 1000,
            route_epoch: 100,
            valid_until_epoch: 0,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: vec![0u8; 64],
        };
        route.transport_vector_root = compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        route
    }

    #[test]
    fn test_drs_constants() {
        assert_eq!(DRS_PROTOCOL_VERSION, 1u8);
        assert_eq!(MAX_ROUTES_PER_CACHE, 10_000);
        assert_eq!(ROUTE_NO_EXPIRY, 0);
        assert_eq!(DEFAULT_ROUTE_CACHE_MAX_AGE, 100);
    }

    #[test]
    fn test_full_route_pipeline() {
        let route = sample_route();
        assert!(route.validate_structure().is_ok());

        let weights = ScoringWeights::balanced();
        let score = compute_route_score(&route, &weights).unwrap();
        assert!(score > 0);

        let mut cache = RouteCache::new(1000);
        assert!(cache.insert(route.clone(), score, 100).unwrap());
        assert_eq!(cache.len(), 1);

        let cached = cache.get(&route.route_id, 100).unwrap();
        assert_eq!(cached.route_score, score);
        assert_eq!(cached.route.route_id, route.route_id);
    }

    #[test]
    fn test_trust_score_integration() {
        let composite = 4_750_000;
        let trust = compute_trust_score(composite).unwrap();
        assert_eq!(trust, 500_000);
        assert!(trust <= DRS_TRUST_MAX);
    }

    #[test]
    fn test_route_domain_and_scope() {
        let domain = RouteDomain::mission(1, [0xBB; 32]);
        assert_eq!(domain.scope_flags, RouteScopeFlag::Mission as u64);
        assert!(RouteScopeFlag::Mission.is_set(domain.scope_flags));
        assert!(!RouteScopeFlag::Global.is_set(domain.scope_flags));
        assert!(domain.validate().is_ok());
    }
}
