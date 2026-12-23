//! Route admission and revocation receipt pipelines (RFC-0856 §8.3, §14.3)
//!
//! These are the enforcement entry points for the ordered admission rules and
//! the revocation receipt steps. They compose the individual guards and commit
//! admission state (the replay accepted-set) only after every step passes.

use crate::drs::domain::RouteDomain;
use crate::drs::error::DrsError;
use crate::drs::mission_routing::{BandwidthClass, GeoRegion, MissionRoutePolicy};
use crate::drs::revocation::{RevocationRegistry, RouteRevocation};
use crate::drs::route::{DeterministicRoute, ReplayGuard};
use crate::drs::trust::TrustState;

/// Relay metadata from an RFC-0851 gateway advertisement used to evaluate a
/// mission policy at one hop (RFC-0856 §13.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelayMetadata {
    /// Normalized relay trust score (`0..=1_000_000`)
    pub trust_score: u64,
    /// Geographic region of the relay
    pub region: GeoRegion,
    /// Relay bandwidth class
    pub bandwidth: BandwidthClass,
    /// Censorship-resistance class
    pub censorship_resistance: u16,
    /// Relay autonomous system number
    pub asn: u32,
}

/// Inputs to the ordered admission pipeline (RFC-0856 §8.3).
#[derive(Debug, Clone, Copy)]
pub struct AdmissionInput<'a> {
    /// Domain receiving the advertisement; step 3 requires equality.
    pub receiving_domain: &'a RouteDomain,
    /// Current logical epoch
    pub current_epoch: u64,
    /// Verifier algorithm identifier
    pub algorithm: &'a octo_ident::AlgorithmId,
    /// Signer public key for `source_gateway`
    pub public_key: &'a [u8],
    /// Committed trust state for the route's `trust_epoch`
    pub trust_state: &'a TrustState,
    /// Current revocation registry
    pub revocations: &'a RevocationRegistry,
    /// Published mission policy (required for a mission-scoped domain)
    pub mission_policy: Option<&'a MissionRoutePolicy>,
    /// Relay metadata per hop in route order (required when a policy is supplied)
    pub relay_metadata: &'a [RelayMetadata],
}

/// A route that passed every admission step (RFC-0856 §8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedRoute {
    route: DeterministicRoute,
}

impl AdmittedRoute {
    /// Borrow the admitted route.
    pub fn route(&self) -> &DeterministicRoute {
        &self.route
    }

    /// Consume the wrapper and return the route.
    pub fn into_route(self) -> DeterministicRoute {
        self.route
    }
}

/// Run the ordered admission pipeline (RFC-0856 §8.3).
///
/// Steps run in order: structure, signature, domain equality, freshness and
/// replay check, expiry, committed trust, revocation and mission policy. The
/// replay accepted-set is committed only after all steps pass, so a route
/// refused at a later step never burns its `route_id`.
pub fn admit_route(
    route: &DeterministicRoute,
    input: &AdmissionInput<'_>,
    replay: &mut ReplayGuard,
) -> Result<AdmittedRoute, DrsError> {
    // 1. Structure
    route.validate_structure()?;
    // 2. Signature
    route.validate_signature(input.algorithm, input.public_key)?;
    // 3. Domain
    if route.domain != *input.receiving_domain {
        return Err(DrsError::DomainMismatch {
            route_domain: route.domain,
            receiving_domain: *input.receiving_domain,
        });
    }
    // 4. Freshness and replay check (commit happens after step 8)
    replay.check(route, input.current_epoch)?;
    // 5. Expiry
    route.check_not_expired(input.current_epoch)?;
    // 6. Committed trust
    input.trust_state.verify_route_trust(route)?;
    // 7. Revocation
    if input.revocations.is_revoked(route) {
        return Err(DrsError::RouteRevoked {
            route_id: route.route_id,
        });
    }
    // 8. Mission policy
    let mission_scoped =
        crate::drs::domain::RouteScopeFlag::Mission.is_set(input.receiving_domain.scope_flags);
    if mission_scoped && input.mission_policy.is_none() {
        return Err(DrsError::MissionPolicyRejected {
            route_id: route.route_id,
            reason: "no published mission policy for a mission-scoped domain".into(),
        });
    }
    if let Some(policy) = input.mission_policy {
        policy.validate()?;
        if !policy.hop_count_permitted(route.hops.len() as u16) {
            return Err(DrsError::MissionPolicyRejected {
                route_id: route.route_id,
                reason: format!(
                    "hop count {} exceeds max_hops {}",
                    route.hops.len(),
                    policy.max_hops
                ),
            });
        }
        if input.relay_metadata.len() != route.hops.len() {
            return Err(DrsError::MissionPolicyRejected {
                route_id: route.route_id,
                reason: "relay metadata count does not match hop count".into(),
            });
        }
        for (index, (hop, meta)) in route.hops.iter().zip(input.relay_metadata).enumerate() {
            if !policy.relay_permitted(
                meta.trust_score,
                meta.region,
                meta.bandwidth,
                meta.censorship_resistance,
                meta.asn,
            ) {
                return Err(DrsError::MissionPolicyRejected {
                    route_id: route.route_id,
                    reason: format!("hop {index} rejected by mission policy"),
                });
            }
            let _ = hop;
        }
    }

    replay.commit(route);
    Ok(AdmittedRoute {
        route: route.clone(),
    })
}

/// Process a revocation receipt (RFC-0856 §14.3): verify the signature,
/// verify the receiving-domain match, then merge into the registry.
pub fn apply_revocation(
    revocation: &RouteRevocation,
    receiving_domain: &RouteDomain,
    algorithm: &octo_ident::AlgorithmId,
    public_key: &[u8],
    registry: &mut RevocationRegistry,
) -> Result<bool, DrsError> {
    revocation.validate_signature(algorithm, public_key)?;
    if revocation.domain != *receiving_domain {
        return Err(DrsError::DomainMismatch {
            route_domain: revocation.domain,
            receiving_domain: *receiving_domain,
        });
    }
    registry.apply_verified(revocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::domain::RouteDomain;
    use crate::drs::route::{
        compute_transport_vector_root, RouteHop, TransportVector, DEFAULT_REPLAY_WINDOW,
    };
    use crate::drs::trust::TrustEntry;
    use ed25519_dalek::{Signer, SigningKey};

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn make_route(domain: RouteDomain, source: [u8; 32], trust_epoch: u64) -> DeterministicRoute {
        let hops = vec![RouteHop {
            hop_index: 0,
            gateway_id: [0x22; 32],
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
            domain,
            source_gateway: source,
            destination_gateway: [0x22; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 500_000,
            trust_epoch,
            bandwidth_class: 100,
            latency_class: 50,
            censorship_resistance_class: 200,
            route_cost: 100,
            route_epoch: 100,
            valid_until_epoch: 0,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: Vec::new(),
        };
        route.transport_vector_root = compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        let signature = signing_key().sign(&route.to_signing_bytes());
        route.signature = signature.to_bytes().to_vec();
        route
    }

    fn trust_state(epoch: u64, source: [u8; 32]) -> TrustState {
        TrustState::from_entries(
            vec![TrustEntry {
                gateway_id: source,
                composite: 4_750_000,
            }],
            epoch,
        )
        .unwrap()
    }

    fn relay_meta() -> RelayMetadata {
        RelayMetadata {
            trust_score: 500_000,
            region: GeoRegion::Global,
            bandwidth: BandwidthClass::High,
            censorship_resistance: 800,
            asn: 64500,
        }
    }

    #[test]
    fn admits_signed_route_and_commits_replay() {
        let source = [0x11; 32];
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let trust = trust_state(7, source);
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let public_key = signing_key().verifying_key().to_bytes();
        let metadata = [relay_meta()];
        let input = AdmissionInput {
            receiving_domain: &domain,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &trust,
            revocations: &revocations,
            mission_policy: None,
            relay_metadata: &metadata,
        };
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        let admitted = admit_route(&route, &input, &mut replay).unwrap();
        assert_eq!(admitted.route().route_id, route.route_id);
        assert!(matches!(
            admit_route(&route, &input, &mut replay),
            Err(DrsError::ReplayDetected { .. })
        ));
    }

    #[test]
    fn refused_trust_step_does_not_burn_route_id() {
        let source = [0x11; 32];
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let good_trust = trust_state(7, source);
        let wrong_trust = TrustState::from_entries(Vec::new(), 8).unwrap();
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let public_key = signing_key().verifying_key().to_bytes();
        let metadata = [relay_meta()];
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);

        let bad_input = AdmissionInput {
            receiving_domain: &domain,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &wrong_trust,
            revocations: &revocations,
            mission_policy: None,
            relay_metadata: &metadata,
        };
        assert!(matches!(
            admit_route(&route, &bad_input, &mut replay),
            Err(DrsError::TrustRootUnavailable { .. })
        ));

        let good_input = AdmissionInput {
            trust_state: &good_trust,
            ..bad_input
        };
        assert!(admit_route(&route, &good_input, &mut replay).is_ok());
    }

    #[test]
    fn refuses_cross_domain_expiry_revocation_and_policy() {
        let source = [0x11; 32];
        let domain = RouteDomain::global(1);
        let other = RouteDomain::global(2);
        let route = make_route(domain, source, 7);
        let trust = trust_state(7, source);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let public_key = signing_key().verifying_key().to_bytes();
        let metadata = [relay_meta()];
        let revocations = RevocationRegistry::new();
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);

        let cross = AdmissionInput {
            receiving_domain: &other,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &trust,
            revocations: &revocations,
            mission_policy: None,
            relay_metadata: &metadata,
        };
        assert!(matches!(
            admit_route(&route, &cross, &mut replay),
            Err(DrsError::DomainMismatch { .. })
        ));

        let expired = AdmissionInput {
            current_epoch: 101,
            ..cross
        };
        // Reset the receiving domain to the route's domain.
        let expired = AdmissionInput {
            receiving_domain: &domain,
            ..expired
        };
        // Route has valid_until_epoch = 0; set a different expiry by using a
        // route with valid_until_epoch set.
        let mut expiring = route.clone();
        expiring.valid_until_epoch = 100;
        expiring.route_id = expiring.compute_route_id();
        expiring.signature = signing_key()
            .sign(&expiring.to_signing_bytes())
            .to_bytes()
            .to_vec();
        assert!(matches!(
            admit_route(&expiring, &expired, &mut replay),
            Err(DrsError::RouteExpired)
        ));

        // Revoked route fails at step 7.
        let mut rev_registry = RevocationRegistry::new();
        let mut rev = RouteRevocation {
            version: 1,
            gateway_id: source,
            domain,
            route_ids: vec![route.route_id],
            revocation_epoch: 110,
            signing_algorithm: *algorithm.as_bytes(),
            signature: Vec::new(),
        };
        rev.signature = signing_key()
            .sign(&rev.to_signing_bytes())
            .to_bytes()
            .to_vec();
        assert!(
            apply_revocation(&rev, &domain, &algorithm, &public_key, &mut rev_registry).unwrap()
        );
        let revoked_input = AdmissionInput {
            receiving_domain: &domain,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &trust,
            revocations: &rev_registry,
            mission_policy: None,
            relay_metadata: &metadata,
        };
        assert!(matches!(
            admit_route(&route, &revoked_input, &mut replay),
            Err(DrsError::RouteRevoked { .. })
        ));

        // Mission policy: missing policy and hop max_hops.
        let mission = RouteDomain::mission(1, [0xAA; 32]);
        let mission_route = make_route(mission, source, 7);
        let mission_trust = trust_state(7, source);
        let no_policy = AdmissionInput {
            receiving_domain: &mission,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &mission_trust,
            revocations: &revocations,
            mission_policy: None,
            relay_metadata: &metadata,
        };
        assert!(matches!(
            admit_route(&mission_route, &no_policy, &mut replay),
            Err(DrsError::MissionPolicyRejected { .. })
        ));
        let policy = MissionRoutePolicy {
            domain: mission,
            allowed_regions: vec![GeoRegion::Global],
            min_trust_score: 0,
            min_bandwidth: BandwidthClass::High,
            max_hops: 1,
            stealth: None,
        };
        let bad_meta = [RelayMetadata {
            bandwidth: BandwidthClass::Low,
            ..relay_meta()
        }];
        let rejected = AdmissionInput {
            receiving_domain: &mission,
            current_epoch: 100,
            algorithm: &algorithm,
            public_key: &public_key,
            trust_state: &mission_trust,
            revocations: &revocations,
            mission_policy: Some(&policy),
            relay_metadata: &bad_meta,
        };
        assert!(matches!(
            admit_route(&mission_route, &rejected, &mut replay),
            Err(DrsError::MissionPolicyRejected { .. })
        ));
        let good_meta = [relay_meta()];
        let accepted = AdmissionInput {
            relay_metadata: &good_meta,
            ..rejected
        };
        assert!(admit_route(&mission_route, &accepted, &mut replay).is_ok());
        let policy_two = MissionRoutePolicy {
            domain: mission,
            allowed_regions: vec![GeoRegion::Global],
            min_trust_score: 0,
            min_bandwidth: BandwidthClass::High,
            max_hops: 0,
            stealth: None,
        };
        let mut fresh_replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        assert!(matches!(
            admit_route(
                &mission_route,
                &AdmissionInput {
                    mission_policy: Some(&policy_two),
                    ..accepted
                },
                &mut fresh_replay
            ),
            Err(DrsError::InvalidMissionPolicy { .. })
        ));
    }

    #[test]
    fn revocation_receipt_verifies_signature_and_domain() {
        let source = [0x11; 32];
        let domain = RouteDomain::global(1);
        let other = RouteDomain::global(2);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let public_key = signing_key().verifying_key().to_bytes();
        let mut rev = RouteRevocation {
            version: 1,
            gateway_id: source,
            domain,
            route_ids: vec![[0xAB; 32]],
            revocation_epoch: 110,
            signing_algorithm: *algorithm.as_bytes(),
            signature: Vec::new(),
        };
        rev.signature = signing_key()
            .sign(&rev.to_signing_bytes())
            .to_bytes()
            .to_vec();
        let mut registry = RevocationRegistry::new();
        assert!(matches!(
            apply_revocation(&rev, &domain, &algorithm, &[0x99; 32], &mut registry),
            Err(DrsError::SignatureVerificationFailed)
        ));
        assert!(matches!(
            apply_revocation(&rev, &other, &algorithm, &public_key, &mut registry),
            Err(DrsError::DomainMismatch { .. })
        ));
        let mut forged = rev.clone();
        forged.signature.clear();
        assert!(matches!(
            apply_revocation(&forged, &domain, &algorithm, &public_key, &mut registry),
            Err(DrsError::SignatureVerificationFailed)
        ));
        assert!(apply_revocation(&rev, &domain, &algorithm, &public_key, &mut registry).unwrap());
    }
}
