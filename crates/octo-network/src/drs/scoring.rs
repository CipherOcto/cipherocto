//! Route scoring (RFC-0856 §6)

use crate::drs::error::DrsError;
use crate::drs::route::DeterministicRoute;

/// Fixed-point scale for scoring weights: 1_000_000 = 1.0.
/// Each weight is in 0..=1_000_000 and the five weights sum to this scale.
pub const WEIGHT_SCALE: u64 = 1_000_000;

/// Scoring weights for route selection (RFC-0856 §6.1).
///
/// Each weight is in 0..=1_000_000 and the five weights MUST sum to
/// 1_000_000. `activation_epoch` is the first epoch at which the set is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoringWeights {
    pub trust_weight: u64,
    pub bandwidth_weight: u64,
    pub latency_weight: u64,
    pub censorship_weight: u64,
    pub cost_weight: u64,
    /// Epoch at which these weights become active (RFC-0856 §6.1)
    pub activation_epoch: u64,
}

impl ScoringWeights {
    /// Create balanced default weights (sum = 1_000_000).
    pub fn balanced() -> Self {
        Self {
            trust_weight: 300_000,
            bandwidth_weight: 250_000,
            latency_weight: 200_000,
            censorship_weight: 150_000,
            cost_weight: 100_000,
            activation_epoch: 0,
        }
    }

    /// Verify every weight is in range and the five weights sum to 1_000_000.
    pub fn validate(&self) -> Result<(), DrsError> {
        let weights = [
            ("trust_weight", self.trust_weight),
            ("bandwidth_weight", self.bandwidth_weight),
            ("latency_weight", self.latency_weight),
            ("censorship_weight", self.censorship_weight),
            ("cost_weight", self.cost_weight),
        ];
        for (name, w) in &weights {
            if *w > WEIGHT_SCALE {
                return Err(DrsError::InvalidWeights {
                    field: format!("{name} exceeds {WEIGHT_SCALE}"),
                });
            }
        }
        let sum = self
            .trust_weight
            .saturating_add(self.bandwidth_weight)
            .saturating_add(self.latency_weight)
            .saturating_add(self.censorship_weight)
            .saturating_add(self.cost_weight);
        if sum != WEIGHT_SCALE {
            return Err(DrsError::InvalidWeights {
                field: format!("weights sum to {sum} (expected {WEIGHT_SCALE})"),
            });
        }
        Ok(())
    }
}

/// Select the scoring weights active at `epoch`.
///
/// The schedule MUST contain one entry with `activation_epoch == 0`, MUST NOT
/// contain duplicate activation epochs, and every entry MUST validate. The
/// active entry is the one with the greatest `activation_epoch <= epoch`.
pub fn active_weights(
    schedule: &[ScoringWeights],
    epoch: u64,
) -> Result<&ScoringWeights, DrsError> {
    let mut sorted: Vec<&ScoringWeights> = schedule.iter().collect();
    sorted.sort_by_key(|w| w.activation_epoch);
    for pair in sorted.windows(2) {
        if pair[0].activation_epoch == pair[1].activation_epoch {
            return Err(DrsError::InvalidWeightSchedule {
                reason: format!("duplicate activation epoch {}", pair[0].activation_epoch),
            });
        }
    }
    if sorted.first().map(|w| w.activation_epoch) != Some(0) {
        return Err(DrsError::InvalidWeightSchedule {
            reason: "no genesis weights at activation_epoch 0".into(),
        });
    }
    for weights in &sorted {
        weights.validate()?;
    }
    sorted
        .iter()
        .rev()
        .find(|w| w.activation_epoch <= epoch)
        .copied()
        .ok_or_else(|| DrsError::InvalidWeightSchedule {
            reason: "no active weights for epoch".into(),
        })
}

/// Compute the deterministic route score (RFC-0856 §6.1).
///
/// `score = trust_score × trust_weight + bandwidth_class × bandwidth_weight +
/// latency_class × latency_weight + censorship_resistance_class ×
/// censorship_weight − route_cost × cost_weight`, computed in `u64` with
/// saturating arithmetic.
pub fn compute_route_score(
    route: &DeterministicRoute,
    weights: &ScoringWeights,
) -> Result<u64, DrsError> {
    weights.validate()?;
    let trust_component = route.trust_score.saturating_mul(weights.trust_weight);
    let bandwidth_component =
        (route.bandwidth_class as u64).saturating_mul(weights.bandwidth_weight);
    let latency_component = (route.latency_class as u64).saturating_mul(weights.latency_weight);
    let censorship_component =
        (route.censorship_resistance_class as u64).saturating_mul(weights.censorship_weight);
    let cost_component = route.route_cost.saturating_mul(weights.cost_weight);

    Ok(trust_component
        .saturating_add(bandwidth_component)
        .saturating_add(latency_component)
        .saturating_add(censorship_component)
        .saturating_sub(cost_component))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::domain::RouteDomain;
    use crate::drs::route::{RouteHop, TransportVector};

    fn make_route(trust: u64, bw: u16, lat: u16, censor: u16, cost: u64) -> DeterministicRoute {
        let hop = RouteHop {
            hop_index: 0,
            gateway_id: [0x03; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 1_000_000,
                censorship_score: 1_000_000,
                cost_class: 1,
            },
        };
        let mut route = DeterministicRoute {
            route_id: [0u8; 32],
            domain: RouteDomain::global(1),
            source_gateway: [0x01; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops: vec![hop],
            transport_vector_root: [0u8; 32],
            trust_score: trust,
            trust_epoch: 0,
            bandwidth_class: bw,
            latency_class: lat,
            censorship_resistance_class: censor,
            route_cost: cost,
            route_epoch: 1,
            valid_until_epoch: 0,
            signing_algorithm: [0u8; 16],
            signature: vec![0u8; 64],
        };
        route.transport_vector_root = crate::drs::route::compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        route
    }

    #[test]
    fn test_scoring_higher_trust_higher_score() {
        let weights = ScoringWeights::balanced();
        let high = compute_route_score(&make_route(900_000, 100, 50, 100, 100), &weights).unwrap();
        let low = compute_route_score(&make_route(100_000, 100, 50, 100, 100), &weights).unwrap();
        assert!(high > low);
    }

    #[test]
    fn test_scoring_higher_cost_lower_score() {
        let weights = ScoringWeights::balanced();
        let cheap = compute_route_score(&make_route(500_000, 100, 50, 100, 100), &weights).unwrap();
        let exp =
            compute_route_score(&make_route(500_000, 100, 50, 100, 10_000), &weights).unwrap();
        assert!(cheap > exp);
    }

    #[test]
    fn test_weight_validation_rules() {
        assert!(ScoringWeights::balanced().validate().is_ok());

        let over = ScoringWeights {
            trust_weight: 1_000_001,
            ..ScoringWeights::balanced()
        };
        assert!(over.validate().is_err());

        let bad_sum = ScoringWeights {
            trust_weight: 100_000,
            bandwidth_weight: 100_000,
            latency_weight: 100_000,
            censorship_weight: 100_000,
            cost_weight: 100_000,
            activation_epoch: 0,
        };
        assert!(bad_sum.validate().is_err());

        let zero_cost = ScoringWeights {
            trust_weight: 400_000,
            cost_weight: 0,
            ..ScoringWeights::balanced()
        };
        // Zero is a legal weight; the remaining weights must still sum to 1_000_000.
        assert!(zero_cost.validate().is_ok());
    }

    #[test]
    fn test_active_weights_schedule() {
        let genesis = ScoringWeights::balanced();
        let mut later = ScoringWeights::balanced();
        later.trust_weight = 200_000;
        later.bandwidth_weight = 350_000;
        later.activation_epoch = 10;

        let schedule = vec![later.clone(), genesis.clone()];
        assert_eq!(active_weights(&schedule, 0).unwrap(), &genesis);
        assert_eq!(active_weights(&schedule, 9).unwrap(), &genesis);
        assert_eq!(active_weights(&schedule, 10).unwrap(), &later);

        let no_genesis = vec![later.clone()];
        assert!(active_weights(&no_genesis, 10).is_err());

        let duplicate = vec![genesis.clone(), genesis];
        assert!(active_weights(&duplicate, 0).is_err());
    }

    #[test]
    fn test_scoring_test_vector() {
        let weights = ScoringWeights {
            trust_weight: 500_000,
            bandwidth_weight: 250_000,
            latency_weight: 100_000,
            censorship_weight: 100_000,
            cost_weight: 50_000,
            activation_epoch: 0,
        };
        let route = make_route(800_000, 50_000, 30_000, 60_000, 1_000);
        assert_eq!(
            compute_route_score(&route, &weights).unwrap(),
            421_450_000_000
        );
    }
}
