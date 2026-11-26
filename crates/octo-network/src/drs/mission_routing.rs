//! Mission-Aware Routing (RFC-0856 §13, §16, §17)
//!
//! Extends DRS with:
//! - Mission-aware routing (geographic isolation, trust gating, bandwidth modes)
//! - Partition resilience (automatic route recomputation)
//! - Token economics integration (route cost calculation)
//!
//! **What this module does not provide.** The onion route's key material is
//! **not** derived here: RFC-0858 §4.1's family is the single source of the
//! protocol's derived values, and this module holds a second, parallel
//! derivation beside it, which is a defect the RFC records and which the
//! canonical [`crate::orr::session`] replaces.
//!
//! **The diversity objective ranks; it does not require.** RFC-0858 §8's
//! diversity objective **ranks** candidate routes and nothing **requires**
//! diversity, and `censorship_score` is **source-local** with no published
//! provenance (RFC-0858 §5.2.1). "Metadata minimization" appears in neither
//! RFC and is not a property of this module.

use serde::{Deserialize, Serialize};

// ── Mission-Aware Routing (RFC-0856 §13) ──

/// Geographic region identifiers for route isolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

/// Mission routing constraints (RFC-0856 §13).
///
/// Defines constraints that route selection must satisfy
/// for mission-scoped routing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MissionRouteConstraints {
    /// Geographic isolation: restrict relays to these regions
    pub allowed_regions: Vec<GeoRegion>,
    /// Minimum trust score for relay eligibility
    pub min_trust_score: u64,
    /// Minimum bandwidth class
    pub min_bandwidth: BandwidthClass,
    /// Stealth mode: prefer censorship-resistant carriers
    pub stealth_mode: bool,
    /// Maximum number of hops (used during route construction, not per-relay filtering)
    pub max_hops: u16,
    /// Mission ID for scoped routing
    pub mission_id: [u8; 32],
}

impl Default for MissionRouteConstraints {
    fn default() -> Self {
        Self {
            allowed_regions: vec![GeoRegion::Global],
            min_trust_score: 0,
            min_bandwidth: BandwidthClass::Medium,
            stealth_mode: false,
            max_hops: 5,
            mission_id: [0u8; 32],
        }
    }
}

/// Stealth routing configuration (RFC-0856 §13).
///
/// **What this configures.** A censorship-resistance **floor** on the
/// relays a mission-scoped route may use, and the ASN prefixes the route
/// selection must avoid.
///
/// **What it does not configure.** It has **no** randomness knob: RFC-0858
/// §8 lists **local randomness** among the forbidden dependencies of route
/// construction, and a "prefer random hop selection" flag would offer exactly
/// that dependency. It has **no** cover-traffic knob either: RFC-0856 has no
/// cover traffic at all, and RFC-0858 §6.2's `COVER_RATIO` is a **`u16` in
/// basis points** (10000 = 1.0x) living in
/// [`crate::orr::cover_traffic::CoverPolicy`], which a percent-valued `u8`
/// here could not have held.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StealthConfig {
    /// Minimum censorship-resistance class, in RFC-0856 §4's
    /// `censorship_resistance_class` scale: **0 to 65535** inclusive.
    ///
    /// The default is **0**, not 500: every shipped relay carries the class
    /// 200, so a default of 500 rejected every one of them.
    pub min_censorship_resistance: u16,
    /// Avoid known surveillance ASNs (list of ASN prefixes)
    pub blocked_asn_prefixes: Vec<u32>,
}



/// Check if a relay satisfies mission route constraints.
pub fn relay_satisfies_constraints(
    relay_trust: u64,
    relay_region: GeoRegion,
    relay_bandwidth: BandwidthClass,
    relay_censorship_resistance: u16,
    constraints: &MissionRouteConstraints,
    stealth: Option<&StealthConfig>,
) -> bool {
    // Trust gate
    if relay_trust < constraints.min_trust_score {
        return false;
    }

    // Geographic isolation
    if !constraints.allowed_regions.contains(&GeoRegion::Global)
        & !constraints.allowed_regions.contains(&relay_region)
    {
        return false;
    }

    // Bandwidth gate
    if relay_bandwidth < constraints.min_bandwidth {
        return false;
    }

    // Stealth mode: censorship resistance gate
    if constraints.stealth_mode {
        match stealth {
            Some(stealth) => {
                if relay_censorship_resistance < stealth.min_censorship_resistance {
                    return false;
                }
            }
            None => {
                // Stealth required but no config — reject relay
                return false;
            }
        }
    }

    true
}

// ── Partition Resilience (RFC-0856 §16) ──

/// Partition detection state.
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

/// Partition detection metrics.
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
        let reachable = reachable.min(total); // clamp to avoid underflow
        let unreachable_pct = ((total - reachable) * 100) / total;
        if unreachable_pct >= 50 {
            PartitionState::Partitioned
        } else if unreachable_pct >= 20 {
            PartitionState::Degraded
        } else {
            PartitionState::Healthy
        }
    }

    /// Check if route recomputation is needed.
    pub fn needs_recomputation(&self) -> bool {
        matches!(
            self.state,
            PartitionState::Partitioned | PartitionState::Recovering
        )
    }
}

// ── Token Economics (RFC-0856 §17) ──

/// Route cost calculation (RFC-0856 §17).
///
/// Route cost = sum of per-relay costs, where each relay cost
/// is based on bandwidth class, geographic distance, and trust tier.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouteCostBreakdown {
    /// Base cost per relay hop (OCTO units)
    pub base_cost_per_hop: u64,
    /// Bandwidth multiplier (1.0 = 1000)
    pub bandwidth_multiplier: u32,
    /// Geographic distance penalty (0 = same region, 1000 = cross-continent)
    pub geo_distance_penalty: u32,
    /// Trust tier discount (higher trust = lower cost)
    pub trust_discount_bps: u16,
    /// Total computed cost
    pub total_cost: u64,
}

impl RouteCostBreakdown {
    /// Compute route cost and return full breakdown.
    pub fn compute(
        hop_count: u16,
        bandwidth_class: BandwidthClass,
        geo_distance_penalty: u32,
        trust_discount_bps: u16,
    ) -> Self {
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

/// Compute route cost per RFC-0856 §17.
///
/// Convenience wrapper around `RouteCostBreakdown::compute()`.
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

    // ── Mission-Aware Routing Tests ──

    #[test]
    fn test_relay_satisfies_constraints_global() {
        let constraints = MissionRouteConstraints::default();
        assert!(relay_satisfies_constraints(
            100,
            GeoRegion::NorthAmerica,
            BandwidthClass::High,
            500,
            &constraints,
            None,
        ));
    }

    #[test]
    fn test_relay_fails_trust_gate() {
        let constraints = MissionRouteConstraints {
            min_trust_score: 500,
            ..Default::default()
        };
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            500,
            &constraints,
            None,
        ));
    }

    #[test]
    fn test_relay_fails_geographic_isolation() {
        let constraints = MissionRouteConstraints {
            allowed_regions: vec![GeoRegion::Europe],
            ..Default::default()
        };
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::NorthAmerica,
            BandwidthClass::High,
            500,
            &constraints,
            None,
        ));
    }

    #[test]
    fn test_relay_fails_bandwidth_gate() {
        let constraints = MissionRouteConstraints {
            min_bandwidth: BandwidthClass::High,
            ..Default::default()
        };
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::Low,
            500,
            &constraints,
            None,
        ));
    }

    #[test]
    fn test_stealth_mode_censorship_gate() {
        let constraints = MissionRouteConstraints {
            stealth_mode: true,
            ..Default::default()
        };
        let stealth = StealthConfig {
            min_censorship_resistance: 800,
            ..Default::default()
        };
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            500,
            &constraints,
            Some(&stealth),
        ));
        assert!(relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            900,
            &constraints,
            Some(&stealth),
        ));
    }

    #[test]
    fn test_stealth_mode_no_config_rejects() {
        let constraints = MissionRouteConstraints {
            stealth_mode: true,
            ..Default::default()
        };
        // stealth_mode=true but stealth=None → reject
        assert!(!relay_satisfies_constraints(
            100,
            GeoRegion::Global,
            BandwidthClass::High,
            900,
            &constraints,
            None,
        ));
    }

    // ── Partition Resilience Tests ──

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
        // Should clamp and not underflow
        assert_eq!(
            PartitionMetrics::compute_state(10, 15),
            PartitionState::Healthy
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

    // ── Token Economics Tests ──

    #[test]
    fn test_route_cost_basic() {
        let cost = compute_route_cost(3, BandwidthClass::Medium, 0, 0);
        assert_eq!(cost, 300); // 3 hops × 100 base × 1.0 bw_mult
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
