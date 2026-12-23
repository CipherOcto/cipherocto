//! Mission-Aware Routing (RFC-0856 §13, §16, §17)
//!
//! Extends DRS with:
//! - Mission route policies bound to a mission-scoped [`RouteDomain`], with an
//!   explicit validation and relay-evaluation algorithm (§13)
//! - Local partition diagnostics (§16) — local operational state, never a
//!   consensus input
//! - A non-consensus route-pricing helper (§17)
//!
//! **What this module does not provide.** The onion route's key material is
//! **not** derived here: RFC-0858 §4.1's family is the single source of the
//! protocol's derived values. Mission policies do **not** override the
//! network's scoring weights: the scoring schedule is network-level and
//! epoch-activated (§6); policies only accept or reject candidate routes and
//! relays. Partition state is computed from local reachability observations
//! and is Class C; it MUST NOT change signed routes, the trust state or
//! consensus route selection.

use serde::{Deserialize, Serialize};

use crate::drs::domain::RouteDomain;
use crate::drs::error::DrsError;
use crate::drs::route::MAX_HOPS;

/// Geographic region identifiers for route isolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum GeoRegion {
    NorthAmerica = 0x0001,
    Europe = 0x0002,
    Asia = 0x0003,
    SouthAmerica = 0x0004,
    Africa = 0x0005,
    Oceania = 0x0006,
    MiddleEast = 0x0007,
    Global = 0x0008,
}

/// Bandwidth class for route selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum BandwidthClass {
    /// LoRa: < 1 kbps, duty-cycle aware
    VeryLow = 0x0001,
    /// Bluetooth: < 100 kbps
    Low = 0x0002,
    /// Standard internet
    Medium = 0x0003,
    /// High bandwidth (QUIC, fiber)
    High = 0x0004,
    /// Very high bandwidth (dedicated links)
    VeryHigh = 0x0005,
}

// ── Mission-Aware Routing (RFC-0856 §13) ──

/// Stealth configuration for a mission policy (RFC-0856 §13.1).
///
/// It configures a censorship-resistance **floor** and an exact-ASN block list
/// on relays a mission-scoped route may use. It does **not** randomize hop
/// selection and does **not** conceal topology: RFC-0858 §8 forbids local
/// randomness as a route-selection dependency.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StealthConfig {
    /// Minimum censorship-resistance class (0..=65535)
    pub min_censorship_resistance: u16,
    /// Exact ASNs that MUST NOT be used, strictly ascending and unique
    pub blocked_asns: Vec<u32>,
}

/// Mission route policy (RFC-0856 §13.1).
///
/// A policy is bound to one mission-scoped [`RouteDomain`]. `allowed_regions`
/// and `blocked_asns` are required to be strictly ascending and unique so a
/// policy has one canonical encoding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionRoutePolicy {
    /// Mission-scoped route domain (`Mission` flag set, non-zero mission id)
    pub domain: RouteDomain,
    /// Allowed geographic regions; `Global` allows every region
    pub allowed_regions: Vec<GeoRegion>,
    /// Minimum normalized DRS trust score (0..=1_000_000)
    pub min_trust_score: u64,
    /// Minimum relay bandwidth class
    pub min_bandwidth: BandwidthClass,
    /// Maximum route hops (1..=8)
    pub max_hops: u16,
    /// Optional stealth floor (censorship resistance + blocked ASNs)
    pub stealth: Option<StealthConfig>,
}

impl MissionRoutePolicy {
    /// Validate the policy (RFC-0856 §13.2).
    pub fn validate(&self) -> Result<(), DrsError> {
        self.domain
            .validate()
            .map_err(|_| DrsError::InvalidMissionPolicy {
                field: "policy domain is invalid".into(),
            })?;
        if !crate::drs::domain::RouteScopeFlag::Mission.is_set(self.domain.scope_flags) {
            return Err(DrsError::InvalidMissionPolicy {
                field: "policy domain is not mission-scoped".into(),
            });
        }
        if self.allowed_regions.is_empty() {
            return Err(DrsError::InvalidMissionPolicy {
                field: "allowed_regions is empty".into(),
            });
        }
        for pair in self.allowed_regions.windows(2) {
            if pair[0] >= pair[1] {
                return Err(DrsError::InvalidMissionPolicy {
                    field: "allowed_regions must be strictly ascending and unique".into(),
                });
            }
        }
        if self.min_trust_score > 1_000_000 {
            return Err(DrsError::InvalidMissionPolicy {
                field: format!("min_trust_score {} exceeds 1_000_000", self.min_trust_score),
            });
        }
        if self.max_hops == 0 || self.max_hops > MAX_HOPS {
            return Err(DrsError::InvalidMissionPolicy {
                field: format!("max_hops {} outside 1..={MAX_HOPS}", self.max_hops),
            });
        }
        if let Some(stealth) = &self.stealth {
            for pair in stealth.blocked_asns.windows(2) {
                if pair[0] >= pair[1] {
                    return Err(DrsError::InvalidMissionPolicy {
                        field: "blocked_asns must be strictly ascending and unique".into(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Whether a route hop count fits this policy's `max_hops` (RFC-0856 §13.3).
    pub fn hop_count_permitted(&self, hop_count: u16) -> bool {
        hop_count >= 1 && hop_count <= self.max_hops
    }

    /// Evaluate a relay against this policy (RFC-0856 §13.3).
    ///
    /// An invalid policy returns false. All comparisons are explicit: trust
    /// `>= min_trust_score`; region is allowed when `allowed_regions` contains
    /// `Global` or the relay's region; bandwidth class `>= min_bandwidth`;
    /// when a stealth configuration is present, censorship resistance
    /// `>= min_censorship_resistance` and the relay ASN is not in
    /// `blocked_asns`.
    pub fn relay_permitted(
        &self,
        relay_trust: u64,
        relay_region: GeoRegion,
        relay_bandwidth: BandwidthClass,
        relay_censorship_resistance: u16,
        relay_asn: u32,
    ) -> bool {
        if self.validate().is_err() {
            return false;
        }
        if relay_trust < self.min_trust_score {
            return false;
        }
        if !self.allowed_regions.contains(&GeoRegion::Global)
            && !self.allowed_regions.contains(&relay_region)
        {
            return false;
        }
        if relay_bandwidth < self.min_bandwidth {
            return false;
        }
        if let Some(stealth) = &self.stealth {
            if relay_censorship_resistance < stealth.min_censorship_resistance {
                return false;
            }
            if stealth.blocked_asns.binary_search(&relay_asn).is_ok() {
                return false;
            }
        }
        true
    }
}

/// Check whether a relay satisfies a mission route policy.
///
/// Returns `false` if the policy itself is invalid; callers that need the
/// reason call [`MissionRoutePolicy::validate`] directly.
pub fn relay_satisfies_constraints(
    relay_trust: u64,
    relay_region: GeoRegion,
    relay_bandwidth: BandwidthClass,
    relay_censorship_resistance: u16,
    relay_asn: u32,
    policy: &MissionRoutePolicy,
) -> bool {
    policy.validate().is_ok()
        && policy.relay_permitted(
            relay_trust,
            relay_region,
            relay_bandwidth,
            relay_censorship_resistance,
            relay_asn,
        )
}

// ── Partition Resilience (RFC-0856 §16) ──

/// Local partition detection state (Class C — local observation only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum PartitionState {
    /// Normal operation
    Healthy = 0x0001,
    /// Degraded: at least 20% of known relays unreachable
    Degraded = 0x0002,
    /// Partitioned: at least 50% of known relays unreachable
    Partitioned = 0x0003,
    /// Recovering: partition healed, recomputing routes
    Recovering = 0x0004,
}

/// Local partition detection metrics.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PartitionMetrics {
    /// Total known relays
    pub total_relays: u32,
    /// Currently reachable relays
    pub reachable_relays: u32,
    /// Current partition state
    pub state: PartitionState,
    /// Epoch when partition was detected
    pub detected_at: u64,
    /// Number of route recomputations triggered
    pub recomputation_count: u32,
}

impl PartitionMetrics {
    /// Compute partition state from relay reachability.
    pub fn compute_state(total: u32, reachable: u32) -> PartitionState {
        if total == 0 {
            return PartitionState::Healthy;
        }
        let reachable = reachable.min(total);
        // Compute the percentage in u64: `total - reachable` times 100
        // overflows u32 above 42,949,672 relays.
        let unreachable_pct = (((total - reachable) as u64 * 100) / total as u64) as u32;
        if unreachable_pct >= 50 {
            PartitionState::Partitioned
        } else if unreachable_pct >= 20 {
            PartitionState::Degraded
        } else {
            PartitionState::Healthy
        }
    }

    /// Check whether local operation suggests route recomputation.
    pub fn needs_recomputation(&self) -> bool {
        matches!(
            self.state,
            PartitionState::Partitioned | PartitionState::Recovering
        )
    }
}

// ── Token Economics (RFC-0856 §17) ──

/// Local route-cost helper (RFC-0856 §17.2).
///
/// This formula is **not consensus-critical**: the signed `route_cost` field on
/// a route is authoritative. A gateway MAY use this helper to price its own
/// advertisements.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouteCostBreakdown {
    /// Base cost per relay hop (micro OCTO-B)
    pub base_cost_per_hop: u64,
    /// Bandwidth multiplier (1000 = 1.0)
    pub bandwidth_multiplier: u32,
    /// Geographic distance penalty (0 = same region, 1000 = cross-continent)
    pub geo_distance_penalty: u32,
    /// Trust tier discount (basis points)
    pub trust_discount_bps: u16,
    /// Total computed cost
    pub total_cost: u64,
}

impl RouteCostBreakdown {
    /// Compute a route cost and return the full breakdown.
    pub fn compute(
        hop_count: u16,
        bandwidth_class: BandwidthClass,
        geo_distance_penalty: u32,
        trust_discount_bps: u16,
    ) -> Self {
        // The signed `route_cost` field is a total route cost (RFC-0856 §17.2);
        // this helper returns the total across `hop_count`.
        let base_cost_per_hop: u64 = 100;
        let bw_mult: u64 = match bandwidth_class {
            BandwidthClass::VeryLow => 5000,
            BandwidthClass::Low => 2000,
            BandwidthClass::Medium => 1000,
            BandwidthClass::High => 500,
            BandwidthClass::VeryHigh => 200,
        };
        let bandwidth_multiplier = bw_mult as u32;
        let hop_cost = base_cost_per_hop * bw_mult / 1000;
        let geo_penalty = hop_cost * geo_distance_penalty as u64 / 1000;
        let subtotal = (hop_cost + geo_penalty) * hop_count as u64;
        let discount = subtotal * trust_discount_bps as u64 / 10000;
        let total_cost = subtotal.saturating_sub(discount);
        Self {
            base_cost_per_hop,
            bandwidth_multiplier,
            geo_distance_penalty,
            trust_discount_bps,
            total_cost,
        }
    }
}

/// Convenience wrapper around [`RouteCostBreakdown::compute`].
pub fn compute_route_cost(
    hop_count: u16,
    bandwidth_class: BandwidthClass,
    geo_distance_penalty: u32,
    trust_discount_bps: u16,
) -> u64 {
    RouteCostBreakdown::compute(
        hop_count,
        bandwidth_class,
        geo_distance_penalty,
        trust_discount_bps,
    )
    .total_cost
}

// ── Tests ──

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> MissionRoutePolicy {
        MissionRoutePolicy {
            domain: RouteDomain::mission(1, [0xAA; 32]),
            allowed_regions: vec![GeoRegion::Global],
            min_trust_score: 0,
            min_bandwidth: BandwidthClass::Medium,
            max_hops: 5,
            stealth: None,
        }
    }

    #[test]
    fn test_policy_validate_accepts() {
        assert!(policy().validate().is_ok());
    }

    #[test]
    fn test_hop_count_permitted_and_invalid_policy_relay_false() {
        let p = policy();
        assert!(p.hop_count_permitted(1));
        assert!(p.hop_count_permitted(5));
        assert!(!p.hop_count_permitted(0));
        assert!(!p.hop_count_permitted(6));
        let mut invalid = policy();
        invalid.max_hops = 0;
        assert!(!invalid.relay_permitted(100, GeoRegion::Global, BandwidthClass::High, 500, 64500,));
    }

    #[test]
    fn test_policy_validate_rejects_global_domain() {
        let mut p = policy();
        p.domain = RouteDomain::global(1);
        assert!(p.validate().is_err());
    }

    #[test]
    fn test_policy_validate_rejects_invalid_domain_as_mission_policy_error() {
        let mut p = policy();
        p.domain = RouteDomain {
            network_id: 1,
            mission_id: [0xAA; 32],
            scope_flags: 0,
        };
        assert!(matches!(
            p.validate(),
            Err(DrsError::InvalidMissionPolicy { .. })
        ));
    }

    #[test]
    fn test_policy_validate_rejects_unsorted_regions() {
        let mut p = policy();
        p.allowed_regions = vec![GeoRegion::Europe, GeoRegion::Europe];
        assert!(p.validate().is_err());
    }

    #[test]
    fn test_policy_validate_rejects_bad_bounds() {
        let mut p = policy();
        p.min_trust_score = 1_000_001;
        assert!(p.validate().is_err());
        let mut p = policy();
        p.max_hops = 0;
        assert!(p.validate().is_err());
        let mut p = policy();
        p.max_hops = 9;
        assert!(p.validate().is_err());
    }

    #[test]
    fn test_policy_validate_rejects_unsorted_blocked_asns() {
        let mut p = policy();
        p.stealth = Some(StealthConfig {
            min_censorship_resistance: 100,
            blocked_asns: vec![20, 10],
        });
        assert!(p.validate().is_err());
    }

    #[test]
    fn test_relay_satisfies_policy_global() {
        assert!(relay_satisfies_constraints(
            100,
            GeoRegion::NorthAmerica,
            BandwidthClass::High,
            500,
            64500,
            &policy(),
        ));
    }

    #[test]
    fn test_relay_fails_trust_gate() {
        let mut p = policy();
        p.min_trust_score = 500;
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            500,
            64500,
            &p,
        ));
    }

    #[test]
    fn test_relay_fails_geographic_isolation() {
        let mut p = policy();
        p.allowed_regions = vec![GeoRegion::Europe];
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::NorthAmerica,
            BandwidthClass::High,
            500,
            64500,
            &p,
        ));
        assert!(relay_satisfies_constraints(
            100,
            GeoRegion::Europe,
            BandwidthClass::High,
            500,
            64500,
            &p,
        ));
    }

    #[test]
    fn test_relay_fails_bandwidth_gate() {
        let mut p = policy();
        p.min_bandwidth = BandwidthClass::High;
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::Low,
            500,
            64500,
            &p,
        ));
    }

    #[test]
    fn test_relay_stealth_gate_and_blocked_asn() {
        let mut p = policy();
        p.stealth = Some(StealthConfig {
            min_censorship_resistance: 800,
            blocked_asns: vec![100, 200],
        });
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            500,
            64500,
            &p,
        ));
        assert!(relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            900,
            64500,
            &p,
        ));
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            900,
            100,
            &p,
        ));
    }

    #[test]
    fn test_invalid_policy_rejects_relay() {
        let mut p = policy();
        p.domain = RouteDomain::global(1);
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            500,
            64500,
            &p,
        ));
    }

    #[test]
    fn test_partition_state_healthy() {
        assert_eq!(
            PartitionMetrics::compute_state(10, 9),
            PartitionState::Healthy
        );
    }

    #[test]
    fn test_partition_state_degraded() {
        assert_eq!(
            PartitionMetrics::compute_state(10, 7),
            PartitionState::Degraded
        );
    }

    #[test]
    fn test_partition_state_partitioned() {
        assert_eq!(
            PartitionMetrics::compute_state(10, 4),
            PartitionState::Partitioned
        );
    }

    #[test]
    fn test_partition_state_reachable_exceeds_total() {
        assert_eq!(
            PartitionMetrics::compute_state(10, 15),
            PartitionState::Healthy
        );
    }

    #[test]
    fn test_partition_large_totals_do_not_overflow() {
        assert_eq!(
            PartitionMetrics::compute_state(100_000_000, 99_999_999),
            PartitionState::Healthy
        );
        assert_eq!(
            PartitionMetrics::compute_state(100_000_000, 50_000_000),
            PartitionState::Partitioned
        );
    }

    #[test]
    fn test_partition_needs_recomputation() {
        let metrics = PartitionMetrics {
            total_relays: 10,
            reachable_relays: 4,
            state: PartitionState::Partitioned,
            detected_at: 1000,
            recomputation_count: 0,
        };
        assert!(metrics.needs_recomputation());

        let healthy = PartitionMetrics {
            total_relays: 10,
            reachable_relays: 9,
            state: PartitionState::Healthy,
            detected_at: 1000,
            recomputation_count: 0,
        };
        assert!(!healthy.needs_recomputation());
    }

    #[test]
    fn test_route_cost_basic() {
        let cost = compute_route_cost(3, BandwidthClass::Medium, 0, 0);
        assert_eq!(cost, 300);
    }

    #[test]
    fn test_route_cost_high_bandwidth_cheaper() {
        let cost_high = compute_route_cost(3, BandwidthClass::High, 0, 0);
        let cost_low = compute_route_cost(3, BandwidthClass::Low, 0, 0);
        assert!(cost_high < cost_low);
    }

    #[test]
    fn test_route_cost_trust_discount() {
        let cost_no_discount = compute_route_cost(3, BandwidthClass::Medium, 0, 0);
        let cost_with_discount = compute_route_cost(3, BandwidthClass::Medium, 0, 1000);
        assert!(cost_with_discount < cost_no_discount);
    }
}
