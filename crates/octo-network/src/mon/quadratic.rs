//! Stake-weighted quadratic-cost voting (mission 0855p-b-stake-weighted-quadratic).
//!
//! `voting_weight = sqrt(stake) * cosigners`
//!
//! - `stake`: the candidate's OCTO-O stake in the mission
//!   (per RFC-0855 §13 "Token Economics Integration")
//! - `cosigners`: the count of distinct `CosignEnvelope` signatures
//!   on the candidate's `CoordinatorRecord` (excluding the
//!   candidate's own self-attestation)
//!
//! The square root dampens the influence of large stakeholders:
//! a candidate with 4× the stake has only 2× the voting weight.
//! The `cosigners` multiplier rewards social trust.
//!
//! ## Per-model application
//!
//! - **Centralized**: voting weight is irrelevant (the designator
//!   picks). This module's `voting_weight` returns None for
//!   Centralized, and `elect` **refuses** — see §Centralized.
//! - **DAO / Federated**: use the formula.
//! - **AiAssisted / Autonomous**: depends on deployment; default
//!   to using the formula.
//!
//! # Why `elect` returns a `Result`
//!
//! It used to return `Option<ElectionResult>`, which could not distinguish
//! "no candidates" from "this model does not elect by weight". Three
//! refusals are distinct and each is reachable, so each gets its own variant:
//!
//! - [`ElectError::NoCandidates`] — the candidate set is empty.
//! - [`ElectError::DesignatorRequired`] — Centralized. The spec says the
//!   designator picks; this function receives no designator, so it must not
//!   invent one.
//! - [`ElectError::NoWeightCast`] — every candidate's weight is zero, which
//!   would leave the lexicographic tie-break electing by byte order alone.
//!
//! # The Centralized fabrication
//!
//! `elect` under Centralized used to return `candidates[0]` as the winner,
//! with a comment conceding "The actual choice is external; this module just
//! respects the contract." That is not a contract: an election result whose
//! winner is the first element of a caller-supplied slice is decided by slice
//! order, so two replicas given the same candidates in a different order
//! elected different coordinators. It also reported `voting_weight: 0`, which
//! is indistinguishable from a measured zero.
//!
//! RFC-0855p-b's F4 spec and this mission both say "Centralized uses
//! designator". There is no designator input, so the honest answer is to
//! refuse. A designator election is a different call with a different input.

use serde::{Deserialize, Serialize};

use super::governance::GovernanceModel;

/// A candidate for coordinator election.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatorCandidate {
    /// The candidate's pubkey.
    pub pubkey: String,
    /// The candidate's stake (OCTO-O tokens).
    pub stake: u64,
    /// The number of distinct cosigners on the candidate's
    /// `CoordinatorRecord` (excluding self).
    ///
    /// **Caller-supplied and unverified.** The mission's acceptance criteria
    /// ask for this to be counted from a `CoordinatorRecord::cosignatures`
    /// field, and no such field exists anywhere in the tree. So the anti-Sybil
    /// property the multiplier is there to provide rests on the caller
    /// computing the count honestly — see the mission.
    pub cosigners: u32,
}

impl CoordinatorCandidate {
    /// Compute the raw voting weight: `sqrt(stake) * cosigners`.
    /// We use integer arithmetic to avoid floating point: the
    /// square root is computed using a Babylon-style integer
    /// approximation (Newton's method on u128).
    ///
    /// # Why this cannot overflow
    ///
    /// `isqrt(u64::MAX) = 2^32 - 1` and `cosigners <= u32::MAX = 2^32 - 1`, so
    /// the product is at most `(2^32 - 1)^2 = 2^64 - 2^33 + 1`, which is below
    /// `u64::MAX`. An earlier revision saturated with `.min(u64::MAX)`; that
    /// branch was unreachable, and a saturating total silently changes which
    /// candidate wins. The bound is pinned by a test at the maximum instead.
    pub fn raw_voting_weight(&self) -> u64 {
        // u128 intermediate so the multiplication itself is total; the `as u64`
        // cannot truncate, per the bound above.
        let sqrt_stake = isqrt(u128::from(self.stake));
        (sqrt_stake * u128::from(self.cosigners)) as u64
    }
}

/// Why an election was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ElectError {
    /// The candidate set is empty, so there is nobody to elect.
    #[error("no candidates")]
    NoCandidates,
    /// Two rows name the same candidate. Which row applies is ambiguous, and
    /// resolving it silently would make the outcome depend on slice order.
    #[error("candidate {pubkey} appears more than once")]
    DuplicateCandidate {
        /// The candidate that appears twice.
        pubkey: String,
    },
    /// This model does not elect by weight, and no designator was supplied.
    ///
    /// Centralized governance is the case: the designator picks, and this
    /// function has no designator. Refused rather than fabricated.
    #[error("governance model {model:?} does not elect by weight: a designator is required")]
    DesignatorRequired {
        /// The model that cannot be decided by weight.
        model: GovernanceModel,
    },
    /// Every candidate's weight is zero.
    ///
    /// Refused for the same reason `octo_coordinator_types::weighted` refuses
    /// an all-zero tally: the lexicographic tie-break would be electing by
    /// byte order alone, which is not a decision any voter made.
    #[error("every candidate's voting weight is zero: the tie-break would decide the election")]
    NoWeightCast,
}

/// Election result (one candidate wins).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElectionResult {
    pub winner: CoordinatorCandidate,
    pub voting_weight: u64,
    pub model: GovernanceModel,
}

/// Compute the voting weight for a candidate under a given
/// governance model.
///
/// - `Centralized`: returns `None` (the designator picks; weight
///   is irrelevant).
/// - `Dao` / `Federated` / `AiAssisted` / `Autonomous`: returns
///   the raw `sqrt(stake) * cosigners` value.
pub fn voting_weight(candidate: &CoordinatorCandidate, model: GovernanceModel) -> Option<u64> {
    match model {
        GovernanceModel::Centralized => None,
        _ => Some(candidate.raw_voting_weight()),
    }
}

/// Hold an election: select the candidate with the highest
/// voting weight.
///
/// The outcome is a function of the candidate **set**, not of slice order: the
/// only tie-break is on the pubkey, which is order-independent, and duplicate
/// candidates are refused rather than resolved by position.
///
/// # Errors
/// [`ElectError::NoCandidates`] when the set is empty,
/// [`ElectError::DuplicateCandidate`] when a pubkey appears twice,
/// [`ElectError::DesignatorRequired`] under Centralized, and
/// [`ElectError::NoWeightCast`] when every weight is zero.
pub fn elect(
    candidates: &[CoordinatorCandidate],
    model: GovernanceModel,
) -> Result<ElectionResult, ElectError> {
    if candidates.is_empty() {
        return Err(ElectError::NoCandidates);
    }
    if model == GovernanceModel::Centralized {
        return Err(ElectError::DesignatorRequired { model });
    }

    let mut best: Option<(&CoordinatorCandidate, u64)> = None;
    for (i, c) in candidates.iter().enumerate() {
        if candidates[..i]
            .iter()
            .any(|earlier| earlier.pubkey == c.pubkey)
        {
            return Err(ElectError::DuplicateCandidate {
                pubkey: c.pubkey.clone(),
            });
        }
        let w = c.raw_voting_weight();
        best = match best {
            None => Some((c, w)),
            Some((_, bw)) if w > bw => Some((c, w)),
            // Tie-break: lower pubkey wins. Order-independent — it keeps the
            // minimum, not the first seen.
            Some((bc, bw)) if w == bw => {
                if c.pubkey < bc.pubkey {
                    Some((c, w))
                } else {
                    Some((bc, bw))
                }
            }
            Some(other) => Some(other),
        };
    }
    let (winner, voting_weight) = best.expect("non-empty, checked above");
    if voting_weight == 0 {
        return Err(ElectError::NoWeightCast);
    }
    Ok(ElectionResult {
        winner: winner.clone(),
        voting_weight,
        model,
    })
}

/// Integer square root (floor). Uses Newton's method on u128.
/// Result fits in u64 for inputs up to 2^126.
///
/// Note: callers should only pass values that fit in u64 (e.g.,
/// a `u64` stake cast to `u128`). The function panics on
/// `n + 1` overflow when `n == u128::MAX`; this is acceptable
/// since the public API takes a u64 stake and the maximum
/// input is therefore `u64::MAX as u128`.
fn isqrt(n: u128) -> u128 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(pubkey: &str, stake: u64, cosigners: u32) -> CoordinatorCandidate {
        CoordinatorCandidate {
            pubkey: pubkey.into(),
            stake,
            cosigners,
        }
    }

    #[test]
    fn raw_voting_weight_basic() {
        // sqrt(100) = 10; * 1 = 10
        let c = cand("a", 100, 1);
        assert_eq!(c.raw_voting_weight(), 10);
    }

    #[test]
    fn raw_voting_weight_quadratic_dampening() {
        // 4x stake gives 2x weight, not 4x.
        let c1 = cand("a", 100, 1); // sqrt(100) = 10
        let c2 = cand("b", 400, 1); // sqrt(400) = 20
        assert_eq!(c1.raw_voting_weight(), 10);
        assert_eq!(c2.raw_voting_weight(), 20);
    }

    #[test]
    fn raw_voting_weight_cosigners_multiplier() {
        // Same stake, 10x cosigners → 10x weight.
        let c1 = cand("a", 100, 1);
        let c2 = cand("b", 100, 10);
        assert_eq!(c1.raw_voting_weight(), 10);
        assert_eq!(c2.raw_voting_weight(), 100);
    }

    #[test]
    fn voting_weight_dao_uses_formula() {
        let c = cand("a", 100, 2);
        assert_eq!(voting_weight(&c, GovernanceModel::Dao), Some(20));
    }

    #[test]
    fn voting_weight_centralized_returns_none() {
        let c = cand("a", 100, 2);
        assert_eq!(voting_weight(&c, GovernanceModel::Centralized), None);
    }

    #[test]
    fn voting_weight_federated_uses_formula() {
        let c = cand("a", 100, 2);
        assert_eq!(voting_weight(&c, GovernanceModel::Federated), Some(20));
    }

    #[test]
    fn elect_picks_highest_weight() {
        let cands = vec![cand("a", 100, 1), cand("b", 100, 5), cand("c", 400, 1)];
        let r = elect(&cands, GovernanceModel::Dao).unwrap();
        // b: sqrt(100)*5 = 50, c: sqrt(400)*1 = 20, a: 10
        assert_eq!(r.winner.pubkey, "b");
        assert_eq!(r.voting_weight, 50);
    }

    #[test]
    fn elect_tie_break_lower_pubkey() {
        let cands = vec![cand("z", 100, 1), cand("a", 100, 1)];
        let r = elect(&cands, GovernanceModel::Dao).unwrap();
        assert_eq!(r.winner.pubkey, "a");
    }

    /// The outcome is a function of the candidate set, not of slice order.
    ///
    /// This is the property the deleted Centralized branch violated: it
    /// returned `candidates[0]`, so the same candidates in a different order
    /// elected a different coordinator.
    ///
    /// The set deliberately has a **tie at the highest weight** (`b` and `y`
    /// both weigh 30), because order-independence under a tie is what the
    /// pubkey tie-break is for. An earlier revision of this test had a unique
    /// maximum, so it never reached the tie-break and a mutation that broke it
    /// survived.
    #[test]
    fn elect_is_independent_of_input_order() {
        let cands = vec![
            cand("z", 100, 1), // 10
            cand("b", 100, 3), // 30  <- tied highest
            cand("y", 900, 1), // 30  <- tied highest
            cand("a", 100, 1), // 10
        ];
        let forward = elect(&cands, GovernanceModel::Dao).unwrap();
        assert_eq!(forward.winner.pubkey, "b", "the lower pubkey wins the tie");

        let mut reversed_input = cands.clone();
        reversed_input.reverse();
        let reversed = elect(&reversed_input, GovernanceModel::Dao).unwrap();
        assert_eq!(
            forward.winner.pubkey, reversed.winner.pubkey,
            "the winner must not depend on slice order"
        );
        assert_eq!(forward.voting_weight, reversed.voting_weight);
    }

    #[test]
    fn elect_centralized_is_refused_not_fabricated() {
        let cands = vec![cand("a", 1, 100), cand("b", 1000000, 100)];
        let err = elect(&cands, GovernanceModel::Centralized).expect_err("no designator");
        assert_eq!(
            err,
            ElectError::DesignatorRequired {
                model: GovernanceModel::Centralized
            },
            "the designator picks, and this function has no designator"
        );
    }

    #[test]
    fn elect_empty_is_refused() {
        assert_eq!(
            elect(&[], GovernanceModel::Dao).expect_err("no candidates"),
            ElectError::NoCandidates
        );
    }

    #[test]
    fn elect_refuses_a_duplicate_candidate() {
        let cands = vec![cand("a", 100, 1), cand("a", 900, 9)];
        let err = elect(&cands, GovernanceModel::Dao).expect_err("ambiguous");
        assert_eq!(
            err,
            ElectError::DuplicateCandidate {
                pubkey: "a".to_string()
            }
        );
    }

    /// An all-zero tally must not be decided by byte order.
    ///
    /// A candidate with no cosigners has weight zero whatever its stake, so a
    /// set where every candidate is unendorsed has no signal at all.
    #[test]
    fn elect_refuses_an_all_zero_tally() {
        let cands = vec![cand("z", 1_000_000, 0), cand("a", 1, 0)];
        let err = elect(&cands, GovernanceModel::Dao).expect_err("no weight");
        assert_eq!(err, ElectError::NoWeightCast);
    }

    /// The bound that makes the saturating multiply unnecessary.
    ///
    /// `isqrt(u64::MAX) * u32::MAX = (2^32 - 1)^2`, which is below `u64::MAX`.
    /// A regression that widened `stake` past `u64` would truncate here and
    /// fail this test.
    #[test]
    fn raw_voting_weight_at_the_maximum_does_not_overflow() {
        let c = cand("a", u64::MAX, u32::MAX);
        let w = c.raw_voting_weight();
        // (2^32 - 1)^2 = 2^64 - 2^33 + 1
        assert_eq!(w, 18_446_744_065_119_617_025);
        assert!(
            w < u64::MAX,
            "the product is below u64::MAX, so no saturation"
        );
    }

    #[test]
    fn isqrt_correctness() {
        assert_eq!(isqrt(0), 0);
        assert_eq!(isqrt(1), 1);
        assert_eq!(isqrt(4), 2);
        assert_eq!(isqrt(9), 3);
        assert_eq!(isqrt(16), 4);
        assert_eq!(isqrt(100), 10);
        assert_eq!(isqrt(99), 9);
        assert_eq!(isqrt(1000000), 1000);
    }

    #[test]
    fn isqrt_u64_max_no_overflow() {
        // isqrt(u64::MAX) must not panic. Property: r*r <= n < (r+1)^2.
        let n = u64::MAX as u128;
        let r = isqrt(n);
        assert!(r * r <= n);
        // The exact value: sqrt(2^64 - 1) ≈ 2^32.
        assert_eq!(r, (1u128 << 32) - 1);
    }

    #[test]
    fn isqrt_property_square_and_plus_one() {
        // For any k, isqrt(k*k) = k and isqrt(k*k+1) = k
        // (or = k+1 if k*k+1 is itself a perfect square,
        // which only happens for k=0).
        for k in [0u128, 1, 2, 3, 7, 10, 100, 1000, 1 << 32, 1 << 60] {
            let sq = k * k;
            assert_eq!(isqrt(sq), k, "isqrt({sq}) should be {k}");
            // k*k + 1: not a perfect square for k > 0.
            if k > 0 {
                assert_eq!(isqrt(sq + 1), k, "isqrt({}) should be {k}", sq + 1);
            }
        }
    }
}
