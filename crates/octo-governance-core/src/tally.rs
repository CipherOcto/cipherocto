//! Pure tally helpers per RFC-0013 §Cross-Replica Tally Equivalence.
//!
//! These helpers are **pure functions** — no IO, no clock, no randomness.
//! Given identical inputs, all replicas MUST produce identical outputs
//! (this is what makes the cross-replica tally invariant hold).

use std::collections::BTreeMap;

use crate::error::GovernanceError;

/// The maximum representable share or weight, in basis points (100%).
pub const MAX_BPS: u32 = 10_000;

/// The sanity bound on a summed tally, in basis points.
///
/// This is **not** a 100% ceiling. The pinned vectors total 15_000 and
/// 18_000 bps, so a tally above 100% is an accepted input — the per-voter
/// weights are shares of a caller-chosen base, not necessarily of a fixed
/// electorate. What this bound catches is a tally that has run away, which is
/// why it sits an order of magnitude above the nominal maximum.
///
/// An earlier revision's comment claimed "Total votes cannot exceed 100%",
/// which the bound never enforced and the vectors contradict.
pub const TALLY_SANITY_BOUND_BPS: u32 = 100_000;

// Compile-time proof that the accumulators cannot overflow, so the arithmetic
// below is plain `+` rather than a saturating or checked guard whose error
// branch can never fire.
//
// The sanity bound is checked after **every** addition and each weight is at
// most `MAX_BPS`, so at the top of any iteration `approval + rejection` is at
// most `TALLY_SANITY_BOUND_BPS`, and after one addition neither accumulator
// exceeds `TALLY_SANITY_BOUND_BPS + MAX_BPS`. If a future change raises the
// bound past that, this assertion stops the build instead of letting a tally
// wrap silently.
const _: () = assert!(
    (TALLY_SANITY_BOUND_BPS as u64) + (MAX_BPS as u64) <= u32::MAX as u64,
    "the tally accumulators must not be able to overflow: lower TALLY_SANITY_BOUND_BPS"
);

/// Compute the voting weight assigned to a single voter given its
/// stake weight and any pre-applied multipliers. Returns the
/// post-multiplier weight in basis points (0..=10000).
///
/// # The cap is policy; the input check is validation
///
/// The product is capped at [`MAX_BPS`] because no single voter may exceed
/// 100% — that is the documented policy. But a `stake_bps` above
/// [`MAX_BPS`] is not a weight a caller can hold, and capping it would hand an
/// impossible input the **maximum** weight. So it is refused.
///
/// # Determinism
///
/// Pure function — no ordering, no clock, no randomness. Integer division
/// floors, which every replica computes identically.
///
/// # Errors
///
/// [`GovernanceError::InvalidStakeShare`] when `stake_bps` exceeds
/// [`MAX_BPS`].
pub fn voting_weight(stake_bps: u32, multiplier_bps: u32) -> Result<u32, GovernanceError> {
    if stake_bps > MAX_BPS {
        return Err(GovernanceError::InvalidStakeShare {
            stake_bps,
            limit_bps: MAX_BPS,
        });
    }
    let product = u64::from(stake_bps) * u64::from(multiplier_bps);
    // Policy cap, not input validation: a single voter cannot exceed 100%.
    Ok((product / 10_000).min(u64::from(MAX_BPS)) as u32)
}

/// Whether a tally meets the quorum threshold (RFC-0985 §C5.2).
///
/// `quorum_bps` is the threshold in force; `approval_bps` and
/// `rejection_bps` are the two tallies. The sum is widened to `u64` so it is
/// exact for any `u32` inputs — a `saturating_add` would clamp a runaway total
/// to `u32::MAX` and report quorum as met for the wrong reason. The single
/// definition is shared by `octo-network::mon::governance::is_quorum_met` and
/// the RFC-0985 §C5 executor, which evaluates it over the proposal's own
/// snapshot rather than a live policy.
#[must_use]
pub fn quorum_bps_met(quorum_bps: u32, approval_bps: u32, rejection_bps: u32) -> bool {
    u64::from(approval_bps) + u64::from(rejection_bps) >= u64::from(quorum_bps)
}

/// Whether a tally meets the approval threshold (RFC-0985 §C5.2).
///
/// `approval_bps` is the tally; `approval_threshold_bps` is the snapshot
/// threshold in force. Shared by `is_approval_met` and the §C5 executor.
#[must_use]
pub fn approval_bps_met(approval_bps: u32, approval_threshold_bps: u32) -> bool {
    approval_bps >= approval_threshold_bps
}

/// Tally all votes and return `(approval_bps, rejection_bps)` totals.
/// `votes` maps voter DID → `(weight_bps, approve_bool)`.
///
/// # This does not compute a quorum
///
/// The name promises a quorum decision; the function returns **totals**. It
/// cannot decide a quorum because it is never given a threshold — comparing
/// these totals against `quorum_bps` is the caller's step. The only quorum-like
/// error it can raise is a sanity bound on the sum, which is why that is a
/// distinct variant rather than
/// [`GovernanceError::QuorumNotReached`](crate::error::GovernanceError::QuorumNotReached).
///
/// # Determinism
///
/// `BTreeMap` over voter DIDs ensures ordered iteration — all replicas
/// produce identical totals byte-for-byte given identical inputs.
///
/// # Errors
///
/// [`GovernanceError::InvalidWeight`] if any individual voter weight exceeds
/// [`MAX_BPS`], and [`GovernanceError::TallyOverflow`] if the running sum
/// exceeds [`TALLY_SANITY_BOUND_BPS`].
pub fn tally_quorum(votes: &BTreeMap<String, (u32, bool)>) -> Result<(u32, u32), GovernanceError> {
    let mut approval = 0u32;
    let mut rejection = 0u32;
    for (did, (weight, approve)) in votes {
        if *weight > MAX_BPS {
            return Err(GovernanceError::InvalidWeight {
                voter: did.clone(),
                weight: *weight,
            });
        }
        // Plain `+`: the const assertion above proves neither accumulator can
        // overflow, so a saturating or checked guard here would carry an error
        // branch that can never fire.
        if *approve {
            approval += *weight;
        } else {
            rejection += *weight;
        }

        // A runaway tally is malformed input, not a proposal that lost.
        if approval + rejection > TALLY_SANITY_BOUND_BPS {
            return Err(GovernanceError::TallyOverflow {
                approval_bps: approval,
                rejection_bps: rejection,
                bound_bps: TALLY_SANITY_BOUND_BPS,
            });
        }
    }
    Ok((approval, rejection))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voting_weight_identity() {
        assert_eq!(voting_weight(5000, 10_000).unwrap(), 5000);
    }

    #[test]
    fn voting_weight_double() {
        assert_eq!(voting_weight(5000, 20_000).unwrap(), 10_000);
    }

    #[test]
    fn voting_weight_capped() {
        // 5000 bps * 50_000 multiplier = 25M bps = 2500% — capped to 100%.
        // The cap is policy: no single voter exceeds 100%.
        assert_eq!(voting_weight(5000, 50_000).unwrap(), 10_000);
    }

    /// A share above 100% is refused, not capped.
    ///
    /// Capping it would hand an impossible input the maximum weight.
    #[test]
    fn voting_weight_refuses_a_share_above_one_hundred_percent() {
        let err = voting_weight(10_001, 10_000).expect_err("a share cannot exceed 100%");
        assert!(
            matches!(
                err,
                GovernanceError::InvalidStakeShare {
                    stake_bps: 10_001,
                    limit_bps: 10_000
                }
            ),
            "got {err:?}"
        );
        // The boundary itself is valid.
        assert_eq!(voting_weight(10_000, 10_000).unwrap(), 10_000);
    }

    #[test]
    fn tally_empty() {
        let votes = BTreeMap::new();
        assert_eq!(tally_quorum(&votes).unwrap(), (0, 0));
    }

    #[test]
    fn tally_majority_approval() {
        let mut votes = BTreeMap::new();
        votes.insert("did:oct:a".to_owned(), (6000, true));
        votes.insert("did:oct:b".to_owned(), (4000, false));
        assert_eq!(tally_quorum(&votes).unwrap(), (6000, 4000));
    }

    #[test]
    fn tally_rejection() {
        let mut votes = BTreeMap::new();
        votes.insert("did:oct:a".to_owned(), (4000, false));
        votes.insert("did:oct:b".to_owned(), (3000, false));
        votes.insert("did:oct:c".to_owned(), (3000, true));
        assert_eq!(tally_quorum(&votes).unwrap(), (3000, 7000));
    }

    #[test]
    fn tally_invalid_weight_rejects() {
        let mut votes = BTreeMap::new();
        votes.insert("did:oct:bad".to_owned(), (15_000, true));
        assert!(matches!(
            tally_quorum(&votes),
            Err(GovernanceError::InvalidWeight { .. })
        ));
    }

    /// A runaway tally is malformed input, and must not be reported as a
    /// proposal that lost.
    #[test]
    fn tally_overflow_is_not_reported_as_quorum_not_reached() {
        let mut votes = BTreeMap::new();
        // 11 voters at the 10_000 bps maximum = 110_000, past the sanity bound.
        for i in 0..11u32 {
            votes.insert(format!("did:oct:v{i:02}"), (10_000, true));
        }
        let err = tally_quorum(&votes).expect_err("past the sanity bound");
        assert!(
            matches!(err, GovernanceError::TallyOverflow { .. }),
            "expected TallyOverflow, got {err:?}"
        );
        assert!(
            !matches!(err, GovernanceError::QuorumNotReached { .. }),
            "malformed input must not read as a failed vote"
        );
    }

    #[test]
    fn tally_deterministic_btreemap_order() {
        // BTreeMap iteration is sorted by key — gives byte-identical
        // results across replicas.
        let mut votes_a = BTreeMap::new();
        votes_a.insert("did:oct:b".to_owned(), (5000, true));
        votes_a.insert("did:oct:a".to_owned(), (5000, false));
        let mut votes_b = BTreeMap::new();
        votes_b.insert("did:oct:a".to_owned(), (5000, false));
        votes_b.insert("did:oct:b".to_owned(), (5000, true));
        assert_eq!(
            tally_quorum(&votes_a).unwrap(),
            tally_quorum(&votes_b).unwrap()
        );
    }
}
