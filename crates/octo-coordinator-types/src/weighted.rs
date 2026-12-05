//! Reputation-weighted election — a vote among bound candidates, weighted by
//! each **voter's** reputation.
//!
//! # Why this is a separate entry point
//!
//! `elect_coordinator` routes on `GovernanceModel` and takes `StakeEntry`,
//! which is keyed by **candidate**. A stake-weighted *vote* needs the **voter's**
//! stake, and that input does not exist in `elect_coordinator`'s signature, so
//! no threshold over its inputs can express one. This module supplies the
//! missing shape rather than stretching the existing one: the weight is
//! per-voter, and the tally it produces is in weight units.
//!
//! That distinction is the whole point of the module. A tally whose
//! `votes_received` mixes ballot counts with stake amounts is a tally no
//! consumer can interpret; here both fields are weight, always, and the
//! discriminant below is what tells a consumer to read them that way.
//!
//! # The substrate binds the weight, it does not source it
//!
//! `octo-coordinator-types` has no `octo-reputation` dependency and must not
//! grow one — reputation is a Layer B concern and this crate is the shared
//! canonical reference that specialized elections build on. So the caller
//! supplies weights, and this module's job is to apply them deterministically,
//! not to decide what reputation means.
//!
//! # No silent drops
//!
//! Every ballot is either counted or the election is refused, with a reason.
//! An unbound candidate, a duplicate ballot, a voter with no weight entry —
//! each is an error rather than a skipped element, because a silently skipped
//! ballot is an election that two replicas can disagree about without either
//! of them noticing.
//!
//! # Layer discipline
//!
//! Layer B: pure types plus deterministic tallying. No I/O, no storage, no
//! clock, no floats.

use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::candidacy::{CandidateSet, ScopeId};
use crate::election::{compute_election_id, tie_break};
use crate::state::{CoordinatorId, ElectionBallot, ElectionTally};

/// The governance-model discriminant a reputation-weighted tally carries.
///
/// In the extension namespace, beside [`crate::root::ROOT_AUTHORITY_MODEL`] and
/// outside the canonical `0x0001..=0x0005` range, so it cannot be mistaken for
/// one of RFC-0855 §11.1's models.
///
/// A tally carrying this discriminant reports `votes_received` and
/// `votes_total` in **weight units**, not ballot counts. A consumer that reads
/// them as ballot counts is reading the wrong unit; the discriminant is the
/// signal.
pub const REPUTATION_WEIGHTED_MODEL: u16 = 0x0101;

/// One voter's reputation weight.
///
/// The weight is the caller's to define: the substrate neither sources it nor
/// checks what it represents. Only integers — a float weight would make the
/// tally's rounding a consensus question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize)]
pub struct ReputationWeight {
    /// The voter this weight belongs to.
    pub voter: CoordinatorId,
    /// The voter's weight. Zero is allowed and contributes nothing; the
    /// *absence* of an entry is refused, because an absent weight and a zero
    /// weight mean different things and collapsing them hides a caller bug.
    pub weight: u64,
}

impl ReputationWeight {
    /// Construct a weight entry.
    #[must_use]
    pub const fn new(voter: CoordinatorId, weight: u64) -> Self {
        Self { voter, weight }
    }
}

/// Why a reputation-weighted election was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WeightedElectionError {
    /// The scope has no bound candidates, so there is nobody to elect.
    #[error("no candidate is bound to this scope")]
    NoCandidates,
    /// Two weight entries name the same voter. Which one applies is ambiguous,
    /// and resolving it silently would make the tally depend on slice order.
    #[error("voter has more than one reputation weight entry")]
    DuplicateWeight {
        /// The voter with conflicting entries.
        voter: CoordinatorId,
    },
    /// A voter cast more than one ballot. Under weighting a duplicate is not
    /// idempotent — it double-counts — so it cannot be resolved by keeping the
    /// last one.
    #[error("voter cast more than one ballot")]
    DuplicateBallot {
        /// The voter with conflicting ballots.
        voter: CoordinatorId,
    },
    /// A ballot's voter has no weight entry. Treating the missing weight as
    /// zero would drop the ballot without saying so.
    #[error("ballot's voter has no reputation weight entry")]
    UnweightedVoter {
        /// The voter with no weight.
        voter: CoordinatorId,
    },
    /// A ballot names a candidate that is not bound to the scope.
    ///
    /// Refused rather than ignored: a ballot for a non-candidate means this
    /// node's candidate set differs from the voter's, and running the election
    /// anyway produces a winner another replica would not reproduce.
    #[error("ballot names a candidate that is not bound to this scope")]
    UnboundCandidate {
        /// The candidate the ballot named.
        candidate: CoordinatorId,
    },
    /// No ballots were cast.
    #[error("no ballots were cast")]
    NoBallots,
    /// Every counted weight was zero, so there is no tally to compare against
    /// a quorum and the lex tie-break would be electing by byte order alone.
    #[error("no weight was cast: the tally is empty")]
    NoWeightCast,
    /// The weights sum past `u64::MAX`. Refused rather than saturating: a
    /// saturated total silently changes which candidate meets quorum.
    #[error("total weight overflows u64")]
    WeightOverflow,
    /// The quorum is outside `1..=10_000` basis points. Zero would let any
    /// winner through and above 10_000 could never be met; both are
    /// configuration errors rather than elections that fail.
    #[error("quorum of {bps} bps is outside 1..=10000")]
    InvalidQuorum {
        /// The rejected basis-point value.
        bps: u32,
    },
    /// No candidate reached the quorum.
    #[error(
        "quorum not met: winner weight {winner_weight} of {total_weight} is under {quorum_bps} bps"
    )]
    QuorumNotMet {
        /// The leading candidate's weight.
        winner_weight: u64,
        /// The total weight counted.
        total_weight: u64,
        /// The required share, in basis points.
        quorum_bps: u32,
    },
}

/// Index the weights by voter, refusing a voter with two entries.
fn index_weights(
    weights: &[ReputationWeight],
) -> Result<BTreeMap<CoordinatorId, u64>, WeightedElectionError> {
    let mut by_voter: BTreeMap<CoordinatorId, u64> = BTreeMap::new();
    for entry in weights {
        if by_voter.insert(entry.voter, entry.weight).is_some() {
            return Err(WeightedElectionError::DuplicateWeight { voter: entry.voter });
        }
    }
    Ok(by_voter)
}

/// Validate every ballot and return them in canonical order.
///
/// Canonical order is `(voter_peer_id, ballot_epoch)`, matching
/// [`ElectionTally`]'s documented ordering. Validation is total: every ballot
/// is checked against the candidate set, the weight index, and the other
/// ballots, and the first refusal ends the election.
fn validate_ballots(
    scope: &ScopeId,
    ballots: &[ElectionBallot],
    by_voter: &BTreeMap<CoordinatorId, u64>,
    candidates: &CandidateSet,
) -> Result<Vec<ElectionBallot>, WeightedElectionError> {
    let mut seen: BTreeMap<CoordinatorId, ()> = BTreeMap::new();
    let mut ordered: Vec<ElectionBallot> = Vec::with_capacity(ballots.len());
    for ballot in ballots {
        if seen.insert(ballot.voter_peer_id, ()).is_some() {
            return Err(WeightedElectionError::DuplicateBallot {
                voter: ballot.voter_peer_id,
            });
        }
        if !by_voter.contains_key(&ballot.voter_peer_id) {
            return Err(WeightedElectionError::UnweightedVoter {
                voter: ballot.voter_peer_id,
            });
        }
        if !candidates.contains(scope, &ballot.candidate_peer_id) {
            return Err(WeightedElectionError::UnboundCandidate {
                candidate: ballot.candidate_peer_id,
            });
        }
        ordered.push(ballot.clone());
    }
    ordered.sort_by(|a, b| {
        a.voter_peer_id
            .cmp(&b.voter_peer_id)
            .then(a.ballot_epoch.cmp(&b.ballot_epoch))
    });
    Ok(ordered)
}

/// Sum each candidate's weight and the total, refusing on overflow.
fn accumulate(
    ballots: &[ElectionBallot],
    by_voter: &BTreeMap<CoordinatorId, u64>,
) -> Result<(BTreeMap<CoordinatorId, u64>, u64), WeightedElectionError> {
    let mut by_candidate: BTreeMap<CoordinatorId, u64> = BTreeMap::new();
    let mut total: u64 = 0;
    for ballot in ballots {
        // Validated already: every ballot's voter has a weight entry.
        let weight = by_voter.get(&ballot.voter_peer_id).copied().unwrap_or(0);
        total = total
            .checked_add(weight)
            .ok_or(WeightedElectionError::WeightOverflow)?;
        let slot = by_candidate.entry(ballot.candidate_peer_id).or_insert(0);
        *slot = slot
            .checked_add(weight)
            .ok_or(WeightedElectionError::WeightOverflow)?;
    }
    Ok((by_candidate, total))
}

/// Run a reputation-weighted election among the scope's bound candidates.
///
/// Produces an [`ElectionTally`] so the result composes with the same registry
/// and persistence path a root designation or a voted election takes — how the
/// winner was chosen differs, what a consumer does with the outcome does not.
///
/// The winner is the candidate with the greatest weight, tie-broken by
/// lexicographic byte order on the coordinator id via
/// [`crate::election::tie_break`]. Quorum is expressed in basis points of the
/// total weight and compared in `u128`, so the comparison itself cannot
/// overflow.
///
/// # Errors
/// Every ballot is validated: see [`WeightedElectionError`]. In short, the
/// election is refused rather than run with a ballot silently dropped, a weight
/// silently treated as zero, or a total silently saturated.
///
/// # Signature verification
///
/// As with [`ElectionBallot`], ballot signatures are **not** verified here.
/// Verification is the consumer's obligation; this module is pure tallying over
/// ballots the caller has already decided to trust.
pub fn elect_weighted(
    scope: &ScopeId,
    election_epoch: u64,
    ballots: &[ElectionBallot],
    weights: &[ReputationWeight],
    quorum_bps: u32,
    candidates: &CandidateSet,
) -> Result<ElectionTally, WeightedElectionError> {
    if candidates.candidates_for(scope).is_empty() {
        return Err(WeightedElectionError::NoCandidates);
    }
    if !(1..=10_000).contains(&quorum_bps) {
        return Err(WeightedElectionError::InvalidQuorum { bps: quorum_bps });
    }
    if ballots.is_empty() {
        return Err(WeightedElectionError::NoBallots);
    }

    let by_voter = index_weights(weights)?;
    let ordered = validate_ballots(scope, ballots, &by_voter, candidates)?;
    let (by_candidate, total_weight) = accumulate(&ordered, &by_voter)?;
    if total_weight == 0 {
        return Err(WeightedElectionError::NoWeightCast);
    }

    let best = by_candidate.values().copied().max().unwrap_or(0);
    let tied: Vec<CoordinatorId> = by_candidate
        .iter()
        .filter(|(_, weight)| **weight == best)
        .map(|(candidate, _)| *candidate)
        .collect();
    let winner = tie_break(&tied);

    // `u128` so the cross-multiplication cannot overflow at any u64 weight.
    let reached = u128::from(best) * 10_000 >= u128::from(total_weight) * u128::from(quorum_bps);
    if !reached {
        return Err(WeightedElectionError::QuorumNotMet {
            winner_weight: best,
            total_weight,
            quorum_bps,
        });
    }

    Ok(ElectionTally {
        // Same convention as the rest of the substrate: the id identifies
        // (scope subject, epoch), not the mechanism. The discriminant below is
        // what distinguishes a weighted tally from a root designation or a
        // canonical-model tally at the same scope and epoch.
        election_id: compute_election_id(&scope.subject, election_epoch, 0x00),
        election_epoch,
        // Closes when the tally is taken: quorum is evaluated here, so there
        // is no timeout window to reach.
        closed_epoch: election_epoch,
        governance_model: REPUTATION_WEIGHTED_MODEL,
        ballots: ordered,
        winner,
        // Weight, not ballot counts. See `REPUTATION_WEIGHTED_MODEL`.
        votes_received: best,
        votes_total: total_weight,
    })
}
