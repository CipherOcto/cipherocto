//! Multi-path route selection (RFC-0856 §12)
//!
//! The mapping functions here are pure: given the same ordered candidate set,
//! policy, packet sequence number and `primary_failed` input they return the
//! same route(s). `primary_failed` is a local observation (Class C); once it
//! is passed in, the mapping itself is deterministic (Class A).

use crate::drs::error::DrsError;
use crate::drs::route::{compare_routes, DeterministicRoute};

/// A route with its precomputed score (RFC-0856 §7.1, §12.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoredRoute {
    pub route: DeterministicRoute,
    pub route_score: u64,
}

/// Multi-path policy (RFC-0856 §12.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum MultiPathPolicy {
    /// Use primary only; fail over to the first secondary when primary fails.
    Failover = 0x0001,
    /// Propagate on all paths simultaneously.
    Redundant = 0x0002,
    /// Deterministic round-robin split across all routes.
    LoadBalance = 0x0003,
}

/// A canonical multi-path route set (RFC-0856 §12.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiPathRoute {
    /// Best route under §7.1
    pub primary: ScoredRoute,
    /// Secondary routes, strictly ordered by §7.1 (best first)
    pub secondaries: Vec<ScoredRoute>,
    /// Multi-path policy
    pub policy: MultiPathPolicy,
}

impl MultiPathRoute {
    /// Validate that `primary` is canonical-best and `secondaries` are strictly
    /// ordered by §7.1 with no duplicate route id.
    pub fn validate(&self) -> Result<(), DrsError> {
        let mut seen = std::collections::BTreeSet::new();
        if !seen.insert(self.primary.route.route_id) {
            return Err(DrsError::InvalidRoute {
                field: "duplicate route_id in multipath set".into(),
            });
        }
        for pair in self.secondaries.windows(2) {
            if pair[0].route.route_id == pair[1].route.route_id {
                return Err(DrsError::InvalidRoute {
                    field: "duplicate route_id in multipath secondaries".into(),
                });
            }
            if compare_routes(
                &pair[0].route,
                &pair[1].route,
                pair[0].route_score,
                pair[1].route_score,
            ) != std::cmp::Ordering::Less
            {
                return Err(DrsError::InvalidRoute {
                    field: "multipath secondaries are not in canonical order".into(),
                });
            }
        }
        for secondary in &self.secondaries {
            if !seen.insert(secondary.route.route_id) {
                return Err(DrsError::InvalidRoute {
                    field: "duplicate route_id in multipath set".into(),
                });
            }
            if compare_routes(
                &self.primary.route,
                &secondary.route,
                self.primary.route_score,
                secondary.route_score,
            ) != std::cmp::Ordering::Less
            {
                return Err(DrsError::InvalidRoute {
                    field: "multipath primary is not canonical-best".into(),
                });
            }
        }
        Ok(())
    }

    /// Select the packet's single target route (RFC-0856 §12.2).
    ///
    /// - `Failover`: primary when `primary_failed == false`, else the first
    ///   secondary (or primary when no secondary exists).
    /// - `Redundant`: the primary; use [`Self::routes_for_packet`] for all.
    /// - `LoadBalance`: round robin `packet_sequence_number % route_count`
    ///   over `[primary, secondaries...]`.
    pub fn select_route_for_packet(
        &self,
        packet_sequence_number: u64,
        primary_failed: bool,
    ) -> &DeterministicRoute {
        match self.policy {
            MultiPathPolicy::Failover => {
                if primary_failed {
                    self.secondaries
                        .first()
                        .map(|scored| &scored.route)
                        .unwrap_or(&self.primary.route)
                } else {
                    &self.primary.route
                }
            }
            MultiPathPolicy::Redundant => &self.primary.route,
            MultiPathPolicy::LoadBalance => {
                let total = 1 + self.secondaries.len();
                let index = (packet_sequence_number % total as u64) as usize;
                if index == 0 {
                    &self.primary.route
                } else {
                    &self.secondaries[index - 1].route
                }
            }
        }
    }

    /// All routes a packet is sent on (RFC-0856 §12.2).
    ///
    /// `Redundant` returns the primary followed by every secondary in canonical
    /// order; the other policies return the single route chosen by
    /// [`Self::select_route_for_packet`].
    pub fn routes_for_packet(
        &self,
        packet_sequence_number: u64,
        primary_failed: bool,
    ) -> Vec<&DeterministicRoute> {
        match self.policy {
            MultiPathPolicy::Redundant => {
                let mut routes = Vec::with_capacity(1 + self.secondaries.len());
                routes.push(&self.primary.route);
                routes.extend(self.secondaries.iter().map(|scored| &scored.route));
                routes
            }
            _ => vec![self.select_route_for_packet(packet_sequence_number, primary_failed)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::domain::RouteDomain;
    use crate::drs::route::{compute_transport_vector_root, RouteHop, TransportVector};

    fn route(id: u8, epoch: u64) -> DeterministicRoute {
        let hops = vec![RouteHop {
            hop_index: 0,
            gateway_id: [0x02; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 1,
                censorship_score: 1,
                cost_class: 1,
            },
        }];
        let mut r = DeterministicRoute {
            route_id: [0u8; 32],
            domain: RouteDomain::global(1),
            source_gateway: [id; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 0,
            trust_epoch: 0,
            bandwidth_class: 0,
            latency_class: 0,
            censorship_resistance_class: 0,
            route_cost: 0,
            route_epoch: epoch,
            valid_until_epoch: 0,
            signing_algorithm: [0u8; 16],
            signature: vec![],
        };
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        r
    }

    fn scored(id: u8, epoch: u64, score: u64) -> ScoredRoute {
        ScoredRoute {
            route: route(id, epoch),
            route_score: score,
        }
    }

    fn multipath(policy: MultiPathPolicy) -> MultiPathRoute {
        MultiPathRoute {
            primary: scored(1, 10, 300),
            secondaries: vec![scored(2, 10, 200), scored(3, 9, 200)],
            policy,
        }
    }

    #[test]
    fn test_multipath_validate_accepts_canonical_set() {
        assert!(multipath(MultiPathPolicy::Failover).validate().is_ok());
    }

    #[test]
    fn test_multipath_validate_rejects_unsorted_secondaries() {
        let mut mp = multipath(MultiPathPolicy::LoadBalance);
        mp.secondaries.swap(0, 1);
        assert!(mp.validate().is_err());
    }

    #[test]
    fn test_multipath_validate_rejects_non_best_primary() {
        let mut mp = multipath(MultiPathPolicy::Failover);
        mp.primary = scored(4, 10, 100);
        assert!(mp.validate().is_err());
    }

    #[test]
    fn test_failover_packet_zero_and_one_use_primary() {
        let mp = multipath(MultiPathPolicy::Failover);
        let primary_id = mp.primary.route.route_id;
        assert_eq!(mp.select_route_for_packet(0, false).route_id, primary_id);
        assert_eq!(mp.select_route_for_packet(1, false).route_id, primary_id);
        assert_eq!(
            mp.select_route_for_packet(1, true).route_id,
            mp.secondaries[0].route.route_id
        );
    }

    #[test]
    fn test_redundant_returns_all_routes() {
        let mp = multipath(MultiPathPolicy::Redundant);
        let routes = mp.routes_for_packet(1, false);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].route_id, mp.primary.route.route_id);
        assert_eq!(routes[1].route_id, mp.secondaries[0].route.route_id);
        assert_eq!(routes[2].route_id, mp.secondaries[1].route.route_id);
    }

    #[test]
    fn test_load_balance_round_robin() {
        let mp = multipath(MultiPathPolicy::LoadBalance);
        assert_eq!(
            mp.select_route_for_packet(0, false).route_id,
            mp.primary.route.route_id
        );
        assert_eq!(
            mp.select_route_for_packet(1, false).route_id,
            mp.secondaries[0].route.route_id
        );
        assert_eq!(
            mp.select_route_for_packet(2, false).route_id,
            mp.secondaries[1].route.route_id
        );
        assert_eq!(
            mp.select_route_for_packet(3, false).route_id,
            mp.primary.route.route_id
        );
    }
}
