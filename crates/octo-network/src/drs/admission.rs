//! Route admission and revocation receipt pipelines (RFC-0856 §8.3, §14.3)
//!
//! These are the enforcement entry points for the ordered admission rules and
//! the revocation receipt steps. They compose the individual guards and commit
//! admission state (the replay accepted-set) only after every step passes.

use crate::dot::gateway::GatewayIdentity;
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
    /// Gateway the metadata describes; MUST equal the hop's `gateway_id`
    pub gateway_id: [u8; 32],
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
    /// Signer public key; step 2 binds it to `source_gateway`
    pub public_key: &'a [u8],
    /// Creation epoch of the gateway identity whose id the public key derives
    pub signing_identity_creation_epoch: u64,
    /// Committed trust state for the route's `trust_epoch`
    pub trust_state: &'a TrustState,
    /// Current revocation registry
    pub revocations: &'a RevocationRegistry,
    /// Published mission policy (required for, and bound to, a mission-scoped domain)
    pub mission_policy: Option<&'a MissionRoutePolicy>,
    /// Relay metadata per hop in route order, each carrying its hop gateway id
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
/// Steps run in order: structure, signature and signer identity binding,
/// domain equality, freshness and replay check, expiry, committed trust,
/// revocation and mission policy. The replay accepted-set is committed only
/// after all steps pass, so a route refused at a later step never burns its
/// `route_id`.
pub fn admit_route(
    route: &DeterministicRoute,
    input: &AdmissionInput<'_>,
    replay: &mut ReplayGuard,
) -> Result<AdmittedRoute, DrsError> {
    // 1. Structure
    route.validate_structure()?;
    // 2. Signature and signer identity binding
    route.validate_signature(input.algorithm, input.public_key)?;
    let derived = GatewayIdentity::derive_gateway_id(
        input.public_key,
        route.domain.network_id,
        input.signing_identity_creation_epoch,
    );
    if derived != route.source_gateway {
        return Err(DrsError::GatewayIdMismatch {
            expected: route.source_gateway,
            derived,
        });
    }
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
    if route.trust_epoch > input.current_epoch
        || input.current_epoch.saturating_sub(route.trust_epoch) > replay.window()
    {
        return Err(DrsError::TrustStateStale {
            trust_epoch: route.trust_epoch,
            current_epoch: input.current_epoch,
        });
    }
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
    if !mission_scoped && input.mission_policy.is_some() {
        return Err(DrsError::MissionPolicyRejected {
            route_id: route.route_id,
            reason: "mission policy supplied for a non-mission domain".into(),
        });
    }
    if let Some(policy) = input.mission_policy {
        policy.validate()?;
        if policy.domain != route.domain {
            return Err(DrsError::MissionPolicyRejected {
                route_id: route.route_id,
                reason: "mission policy domain does not match route domain".into(),
            });
        }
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
            if meta.gateway_id != hop.gateway_id {
                return Err(DrsError::MissionPolicyRejected {
                    route_id: route.route_id,
                    reason: format!(
                        "hop {index} relay metadata gateway {} does not match hop gateway {}",
                        hex::encode(meta.gateway_id),
                        hex::encode(hop.gateway_id)
                    ),
                });
            }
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
        }
    }

    replay.commit(route);
    Ok(AdmittedRoute {
        route: route.clone(),
    })
}

/// Process a revocation receipt (RFC-0856 §14.3): verify the signature, bind
/// the signing key to `gateway_id`, verify the receiving-domain match, then
/// merge into the registry.
pub fn apply_revocation(
    revocation: &RouteRevocation,
    receiving_domain: &RouteDomain,
    algorithm: &octo_ident::AlgorithmId,
    public_key: &[u8],
    identity_creation_epoch: u64,
    registry: &mut RevocationRegistry,
) -> Result<bool, DrsError> {
    revocation.validate_signature(algorithm, public_key)?;
    let derived = GatewayIdentity::derive_gateway_id(
        public_key,
        revocation.domain.network_id,
        identity_creation_epoch,
    );
    if derived != revocation.gateway_id {
        return Err(DrsError::GatewayIdMismatch {
            expected: revocation.gateway_id,
            derived,
        });
    }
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
    use crate::drs::trust::{compute_trust_root, TrustEntry};
    use ed25519_dalek::{Signer, SigningKey};

    const CREATION_EPOCH: u64 = 0;

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn public_key() -> [u8; 32] {
        signing_key().verifying_key().to_bytes()
    }

    fn source_gateway() -> [u8; 32] {
        GatewayIdentity::derive_gateway_id(&public_key(), 1, CREATION_EPOCH)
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
        let entries = vec![TrustEntry {
            gateway_id: source,
            composite: 4_750_000,
        }];
        let root = compute_trust_root(&entries, epoch).unwrap();
        TrustState::from_entries_with_root(entries, epoch, &root).unwrap()
    }

    fn relay_meta() -> RelayMetadata {
        RelayMetadata {
            gateway_id: [0x22; 32],
            trust_score: 500_000,
            region: GeoRegion::Global,
            bandwidth: BandwidthClass::High,
            censorship_resistance: 800,
            asn: 64500,
        }
    }

    fn base_input<'a>(
        receiving_domain: &'a RouteDomain,
        current_epoch: u64,
        algorithm: &'a octo_ident::AlgorithmId,
        public_key: &'a [u8],
        trust_state: &'a TrustState,
        revocations: &'a RevocationRegistry,
        metadata: &'a [RelayMetadata],
    ) -> AdmissionInput<'a> {
        AdmissionInput {
            receiving_domain,
            current_epoch,
            algorithm,
            public_key,
            signing_identity_creation_epoch: CREATION_EPOCH,
            trust_state,
            revocations,
            mission_policy: None,
            relay_metadata: metadata,
        }
    }

    #[test]
    fn admits_signed_route_and_commits_replay() {
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let trust = trust_state(7, source);
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &metadata,
        );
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
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let good_trust = trust_state(7, source);
        let wrong_trust = trust_state(8, source);
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);

        let bad_input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &wrong_trust,
            &revocations,
            &metadata,
        );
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
    fn rejects_unverified_trust_state() {
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let entries = vec![TrustEntry {
            gateway_id: source,
            composite: 4_750_000,
        }];
        let unverified = TrustState::from_entries(entries.clone(), 7).unwrap();
        assert!(matches!(
            unverified.verify_route_trust(&route),
            Err(DrsError::TrustRootUnverified { epoch: 7 })
        ));
        let root = unverified.root();
        let mut verified = TrustState::from_entries(entries, 7).unwrap();
        verified.verify_commitment(&root).unwrap();
        assert!(verified.verify_route_trust(&route).is_ok());

        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &unverified,
            &revocations,
            &metadata,
        );
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        assert!(matches!(
            admit_route(&route, &input, &mut replay),
            Err(DrsError::TrustRootUnverified { epoch: 7 })
        ));
    }

    #[test]
    fn rejects_stale_trust_epoch() {
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let route = make_route(domain, source, 7);
        let trust = trust_state(7, source);
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &metadata,
        );
        let mut replay = ReplayGuard::new(10);
        assert!(matches!(
            admit_route(&route, &input, &mut replay),
            Err(DrsError::TrustStateStale {
                trust_epoch: 7,
                current_epoch: 100
            })
        ));

        // A future trust epoch is refused by the other disjunct.
        let future_route = make_route(domain, source, 101);
        let future_trust = trust_state(101, source);
        let future_input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &future_trust,
            &revocations,
            &metadata,
        );
        let mut future_replay = ReplayGuard::new(10);
        assert!(matches!(
            admit_route(&future_route, &future_input, &mut future_replay),
            Err(DrsError::TrustStateStale {
                trust_epoch: 101,
                current_epoch: 100
            })
        ));
    }

    #[test]
    fn rejects_signer_key_not_bound_to_source_gateway() {
        let other = [0x11; 32];
        let domain = RouteDomain::global(1);
        let route = make_route(domain, other, 7);
        let trust = trust_state(7, other);
        let revocations = RevocationRegistry::new();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &metadata,
        );
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        assert!(matches!(
            admit_route(&route, &input, &mut replay),
            Err(DrsError::GatewayIdMismatch { expected, .. }) if expected == other
        ));
    }

    #[test]
    fn refuses_cross_domain_expiry_revocation_and_policy() {
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let other = RouteDomain::global(2);
        let route = make_route(domain, source, 7);
        let trust = trust_state(7, source);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
        let metadata = [relay_meta()];
        let revocations = RevocationRegistry::new();
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);

        let cross = base_input(
            &other,
            100,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &metadata,
        );
        assert!(matches!(
            admit_route(&route, &cross, &mut replay),
            Err(DrsError::DomainMismatch { .. })
        ));

        let expired = base_input(
            &domain,
            101,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &metadata,
        );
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
        assert!(apply_revocation(
            &rev,
            &domain,
            &algorithm,
            &key,
            CREATION_EPOCH,
            &mut rev_registry
        )
        .unwrap());
        let revoked_input = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &trust,
            &rev_registry,
            &metadata,
        );
        assert!(matches!(
            admit_route(&route, &revoked_input, &mut replay),
            Err(DrsError::RouteRevoked { .. })
        ));

        // Mission policy: missing policy, wrong domain, hop max_hops,
        // metadata gateway mismatch and policy on a non-mission domain.
        let mission = RouteDomain::mission(1, [0xAA; 32]);
        let mission_route = make_route(mission, source, 7);
        let mission_trust = trust_state(7, source);
        let no_policy = base_input(
            &mission,
            100,
            &algorithm,
            &key,
            &mission_trust,
            &revocations,
            &metadata,
        );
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
            mission_policy: Some(&policy),
            relay_metadata: &bad_meta,
            ..no_policy
        };
        assert!(matches!(
            admit_route(&mission_route, &rejected, &mut replay),
            Err(DrsError::MissionPolicyRejected { .. })
        ));

        // A policy for another mission domain is refused.
        let other_mission = RouteDomain::mission(1, [0xBB; 32]);
        let other_policy = MissionRoutePolicy {
            domain: other_mission,
            ..policy.clone()
        };
        let good_meta = [relay_meta()];
        assert!(matches!(
            admit_route(
                &mission_route,
                &AdmissionInput {
                    mission_policy: Some(&other_policy),
                    relay_metadata: &good_meta,
                    ..no_policy
                },
                &mut replay
            ),
            Err(DrsError::MissionPolicyRejected { .. })
        ));

        // Metadata for a different relay gateway is refused.
        let wrong_gateway_meta = [RelayMetadata {
            gateway_id: [0x99; 32],
            ..relay_meta()
        }];
        assert!(matches!(
            admit_route(
                &mission_route,
                &AdmissionInput {
                    mission_policy: Some(&policy),
                    relay_metadata: &wrong_gateway_meta,
                    ..no_policy
                },
                &mut replay
            ),
            Err(DrsError::MissionPolicyRejected { .. })
        ));

        let accepted = AdmissionInput {
            mission_policy: Some(&policy),
            relay_metadata: &good_meta,
            ..no_policy
        };
        assert!(admit_route(&mission_route, &accepted, &mut replay).is_ok());

        // A mission policy supplied for a non-mission domain is refused.
        let global_again = base_input(
            &domain,
            100,
            &algorithm,
            &key,
            &trust,
            &revocations,
            &good_meta,
        );
        assert!(matches!(
            admit_route(
                &route,
                &AdmissionInput {
                    mission_policy: Some(&policy),
                    ..global_again
                },
                &mut replay
            ),
            Err(DrsError::MissionPolicyRejected { .. })
        ));

        // The non-mission guard is witnessed independently: a policy whose
        // domain equals the global route domain would otherwise reach
        // policy.validate() and return InvalidMissionPolicy.
        let global_policy = MissionRoutePolicy {
            domain: RouteDomain::global(1),
            ..policy.clone()
        };
        assert!(matches!(
            admit_route(
                &route,
                &AdmissionInput {
                    mission_policy: Some(&global_policy),
                    ..global_again
                },
                &mut replay
            ),
            Err(DrsError::MissionPolicyRejected { .. })
        ));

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
    fn revocation_receipt_verifies_signature_domain_and_key_binding() {
        let source = source_gateway();
        let domain = RouteDomain::global(1);
        let other = RouteDomain::global(2);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let key = public_key();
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
            apply_revocation(
                &rev,
                &domain,
                &algorithm,
                &[0x99; 32],
                CREATION_EPOCH,
                &mut registry
            ),
            Err(DrsError::SignatureVerificationFailed)
        ));
        assert!(matches!(
            apply_revocation(
                &rev,
                &other,
                &algorithm,
                &key,
                CREATION_EPOCH,
                &mut registry
            ),
            Err(DrsError::DomainMismatch { .. })
        ));
        let mut forged = rev.clone();
        forged.signature.clear();
        assert!(matches!(
            apply_revocation(
                &forged,
                &domain,
                &algorithm,
                &key,
                CREATION_EPOCH,
                &mut registry
            ),
            Err(DrsError::SignatureVerificationFailed)
        ));
        let mut wrong_gateway = rev.clone();
        wrong_gateway.gateway_id = [0x11; 32];
        wrong_gateway.signature = signing_key()
            .sign(&wrong_gateway.to_signing_bytes())
            .to_bytes()
            .to_vec();
        assert!(matches!(
            apply_revocation(
                &wrong_gateway,
                &domain,
                &algorithm,
                &key,
                CREATION_EPOCH,
                &mut registry
            ),
            Err(DrsError::GatewayIdMismatch { expected, .. }) if expected == [0x11; 32]
        ));
        assert!(apply_revocation(
            &rev,
            &domain,
            &algorithm,
            &key,
            CREATION_EPOCH,
            &mut registry
        )
        .unwrap());
    }
}
