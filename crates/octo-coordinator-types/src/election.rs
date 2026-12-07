//! Mission coordinator election — the mission-shaped surface over
//! [`crate::governance`].
//!
//! # What this module no longer contains
//!
//! It used to hold `GovernanceModel` (a five-variant `#[repr(u16)]` enum),
//! `StakeEntry`, and three hand-written branches — `elect_centralized`,
//! `elect_federated` and `elect_dao` — behind `elect_coordinator`.
//!
//! **All of that is gone**, replaced by [`crate::governance`]:
//!
//! | Was | Now |
//! | --- | --- |
//! | `GovernanceModel` enum | [`GovernanceModelId`](crate::governance::GovernanceModelId) — open `u16`, canonical constants + extension namespace |
//! | `elect_coordinator(model, …)` | [`GovernanceRegistry::elect`](crate::governance::GovernanceRegistry::elect) |
//! | `StakeEntry` (per-**candidate** stake) | [`VoterWeight`](crate::weighted::VoterWeight) (per-**voter** weight) |
//! | `elect_dao` comparing ballots to stake | [`StakeWeightedPolicy`](crate::governance::StakeWeightedPolicy) — a weighted vote |
//! | `GovernanceModelNotImplemented` | [`ElectionError::UnregisteredModel`](crate::governance::ElectionError::UnregisteredModel) — a registry state, not a core limitation |
//!
//! Two of the old branches were defective and the replacement fixes them by
//! construction: `elect_dao` compared a **ballot count** against half the
//! **total stake**, and `elect_federated` called a **ballot-count** majority
//! "Byzantine FT consensus". Both now weigh the vote.
//!
//! # `election_id` changed
//!
//! The tally's `election_id` used to be `BLAKE3(mission_id || epoch || nonce)`,
//! which covers the subject but **not the scope kind** — so a mission scope and
//! a shard scope over the same 32-byte subject produced the same id.
//! [`ScopeId::election_id`] covers the kind and is what every path now uses.
//! This is a wire change; see RFC-0855p-b.
//!
//! # Layer discipline
//!
//! Layer B: pure types plus deterministic helpers. No I/O, no storage, no clock.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::candidacy::{CandidateSet, ScopeId};
use crate::governance::{ElectionError, ElectionInput, GovernanceModelId, GovernanceRegistry};
use crate::state::{CoordinatorId, ElectionBallot, ElectionTally, GenesisState};
use crate::weighted::VoterWeight;

/// Default election timeout (epochs) per RFC-0855p-b §Election Algorithm
/// L290. Election closes on `epoch + ELECTION_TIMEOUT` if quorum not
/// reached; on timeout, a new `election_id` is initiated (no slash).
pub const ELECTION_TIMEOUT: u64 = 1000;

/// Maximum accumulated slashes before a coordinator is banned from
/// re-election eligibility per RFC §Election Algorithm. Coordinators
/// with `slash_count >= MAX_SLASHES_BEFORE_BAN` are filtered out by the
/// eligibility check.
pub const MAX_SLASHES_BEFORE_BAN: u32 = 5;

/// Trust-score eligibility threshold for voters + candidates (RFC §Election
/// Algorithm L260-275 trust gate).
pub const TRUST_SCORE_THRESHOLD: u32 = 500;

/// Voter eligibility check result per RFC-0855p-b §Election Algorithm
/// L282-289.
///
/// Eligibility filter runs BEFORE ballot tally per RFC. A voter is
/// eligible iff:
/// - `is_mission_participant` (out-of-band check; passed in precomputed)
/// - `trust_score >= TRUST_SCORE_THRESHOLD`
/// - `slash_count < MAX_SLASHES_BEFORE_BAN`
/// - `attestation_within_window` (ballot `ballot_epoch` is recent;
///   enforce `epoch_fresh = current_epoch - ballot_epoch <= grace` in
///   the caller)
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct VoterEligibility {
    /// Voter coordinator id.
    pub voter: CoordinatorId,
    /// Trust score (mission-scoped).
    pub trust_score: u32,
    /// Accumulated slash count.
    pub slash_count: u32,
    /// True iff voter is currently a mission participant.
    pub is_mission_participant: bool,
}

impl VoterEligibility {
    /// Returns `true` iff the voter passes the eligibility filter.
    #[must_use]
    pub fn is_eligible(&self) -> bool {
        self.is_mission_participant
            && self.trust_score >= TRUST_SCORE_THRESHOLD
            && self.slash_count < MAX_SLASHES_BEFORE_BAN
    }
}

/// Lex byte-order tie-break per RFC L812. Returns the lowest byte sequence
/// in `[u8; 32]` ordering (sequential byte comparison).
#[must_use]
pub fn tie_break(candidates: &[CoordinatorId]) -> CoordinatorId {
    assert!(!candidates.is_empty(), "tie_break needs ≥1 candidate");
    let mut iter = candidates.iter();
    let first = *iter.next().expect("non-empty");
    iter.fold(first, |acc, next| -> CoordinatorId {
        if next < &acc {
            *next
        } else {
            acc
        }
    })
}

/// The scope a mission election's tally records.
///
/// A mission id identifies its own scope, so this mapping is lossless: the
/// mission path has always known which seat it was electing for, and the
/// `scope` field records it rather than changing it.
#[must_use]
pub const fn mission_scope(mission_id: &[u8; 32]) -> ScopeId {
    ScopeId::new(crate::candidacy::ScopeKind::MISSION, *mission_id)
}

/// Fold a [`GenesisState`] into the canonical [`CoordinatorLifecycle`] for
/// Layer-C re-export. Per RFC-0855p-b §"Genesis State Machine":
/// - `GenesisDesignated` / `GenesisSelfAttest` → `Designated` (still
///   pre-activation).
/// - `GenesisActive` → `Active` (bootstrap complete).
#[allow(dead_code)]
pub(crate) fn genesis_fold_lifecycle(genesis: GenesisState) -> crate::state::CoordinatorLifecycle {
    use crate::state::CoordinatorLifecycle;
    match genesis {
        GenesisState::GenesisDesignated | GenesisState::GenesisSelfAttest => {
            CoordinatorLifecycle::Designated
        }
        GenesisState::GenesisActive => CoordinatorLifecycle::Active,
    }
}

// ── Mission 0011-h-s-a-writer-election-struct (RFC-0011-n Phase 6 G18) ───

/// A state holder for an election in progress, over a
/// [`GovernanceRegistry`].
///
/// Required by `octo network status` so the CLI can query writer-election
/// state without depending on the registry directly. The struct holds the
/// *inputs*; the *rule* lives in the registry, because which rule applies is a
/// governance decision and not a field of the election's state.
///
/// Deliberately holds a [`GovernanceRegistry`] rather than a model id alone:
/// an id with no registered policy must refuse, and a struct that could hold
/// an id without a registry could not.
///
/// The per-voter weights replaced the old per-candidate `StakeEntry` list.
/// `stake_count` became [`weight_count`](Self::weight_count) because the list
/// is no longer stake — a reputation-weighted election fills the same field
/// with reputation.
#[derive(Debug)]
pub struct WriterElection {
    registry: GovernanceRegistry,
    model: GovernanceModelId,
    ballots: Vec<ElectionBallot>,
    weights: Vec<VoterWeight>,
    voters: Vec<VoterEligibility>,
    candidates: CandidateSet,
    designator: Option<CoordinatorId>,
}

impl Default for WriterElection {
    fn default() -> Self {
        Self::new()
    }
}

impl WriterElection {
    /// Construct an empty writer-election state over the built-in policies.
    #[must_use]
    pub fn new() -> Self {
        Self::with_registry(GovernanceRegistry::with_builtins())
    }

    /// Construct an empty state over a caller-supplied registry.
    #[must_use]
    pub fn with_registry(registry: GovernanceRegistry) -> Self {
        Self {
            registry,
            model: GovernanceModelId::CENTRALIZED,
            ballots: Vec::new(),
            weights: Vec::new(),
            voters: Vec::new(),
            candidates: CandidateSet::new(),
            designator: None,
        }
    }

    /// Fill the seat for `scope` at `election_epoch` under the current model.
    ///
    /// # Errors
    /// Whatever the registered policy refuses with, including
    /// [`ElectionError::UnregisteredModel`] when the model has no policy.
    pub fn elect(
        &self,
        scope: &ScopeId,
        election_epoch: u64,
    ) -> Result<ElectionTally, ElectionError> {
        self.registry.elect(
            self.model,
            &ElectionInput {
                scope,
                election_epoch,
                ballots: &self.ballots,
                voters: &self.voters,
                weights: &self.weights,
                candidates: &self.candidates,
                designator: self.designator,
            },
        )
    }

    /// Cast a ballot.
    pub fn cast_ballot(&mut self, ballot: ElectionBallot) {
        self.ballots.push(ballot);
    }

    /// Register a voter's weight.
    pub fn add_weight(&mut self, weight: VoterWeight) {
        self.weights.push(weight);
    }

    /// Register a voter eligibility.
    pub fn add_voter(&mut self, voter: VoterEligibility) {
        self.voters.push(voter);
    }

    /// Bind a candidate.
    ///
    /// # Errors
    /// [`crate::candidacy::CandidacyError`] when the record is refused — a
    /// reserved scope kind, an unnamed extension kind, an empty work proof, or
    /// a duplicate candidate.
    pub fn bind_candidate(
        &mut self,
        record: crate::candidacy::CandidateRecord,
    ) -> Result<(), crate::candidacy::CandidacyError> {
        self.candidates.bind(record)
    }

    /// Set the governance model.
    pub fn set_governance_model(&mut self, model: GovernanceModelId) {
        self.model = model;
    }

    /// Set the unilateral designator.
    pub fn set_designator(&mut self, designator: Option<CoordinatorId>) {
        self.designator = designator;
    }

    /// Number of ballots cast (operator-side observability).
    #[must_use]
    pub fn ballot_count(&self) -> usize {
        self.ballots.len()
    }

    /// Number of voter weights registered (operator-side observability).
    #[must_use]
    pub fn weight_count(&self) -> usize {
        self.weights.len()
    }

    /// Number of voters registered (operator-side observability).
    #[must_use]
    pub fn voter_count(&self) -> usize {
        self.voters.len()
    }

    /// Number of bound candidate records (operator-side observability).
    #[must_use]
    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    /// The registry this state elects through.
    #[must_use]
    pub fn registry(&self) -> &GovernanceRegistry {
        &self.registry
    }
}

// -----------------------------------------------------------------------------
// Inline unit tests
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidacy::{CandidateRecord, ScopeKind};

    fn ballot(voter: [u8; 32], candidate: [u8; 32], epoch: u64) -> ElectionBallot {
        ElectionBallot {
            voter_peer_id: voter,
            candidate_peer_id: candidate,
            ballot_epoch: epoch,
            signature: [0u8; 64],
        }
    }

    fn voter(v: [u8; 32], trust: u32, slash: u32, participant: bool) -> VoterEligibility {
        VoterEligibility {
            voter: v,
            trust_score: trust,
            slash_count: slash,
            is_mission_participant: participant,
        }
    }

    fn bind(set: &mut CandidateSet, scope: &ScopeId, candidate: [u8; 32]) {
        set.bind(CandidateRecord::new(
            candidate,
            *scope,
            1,
            [0xAA; 32],
            [0u8; 64],
        ))
        .expect("candidate binds");
    }

    #[test]
    fn t_election_tie_break_lex_byte_order() {
        let a = [0x11u8; 32];
        let b = [0x22u8; 32];
        let c = [0x33u8; 32];
        assert_eq!(tie_break(&[c, a, b]), a);
        assert_eq!(tie_break(&[a, b, c]), a);
    }

    #[test]
    fn mission_scope_is_the_mission_kind() {
        let scope = mission_scope(&[0x01; 32]);
        assert_eq!(scope.kind, ScopeKind::MISSION);
        assert_eq!(scope.subject, [0x01; 32]);
    }

    #[test]
    fn a_writer_election_starts_empty() {
        let we = WriterElection::new();
        assert_eq!(we.ballot_count(), 0);
        assert_eq!(we.weight_count(), 0);
        assert_eq!(we.voter_count(), 0);
        assert_eq!(we.candidate_count(), 0);
    }

    #[test]
    fn cast_ballot_increments_count() {
        let mut we = WriterElection::new();
        we.cast_ballot(ballot([0xA1; 32], [0xB1; 32], 100));
        we.cast_ballot(ballot([0xA2; 32], [0xB1; 32], 100));
        assert_eq!(we.ballot_count(), 2);
    }

    #[test]
    fn add_weight_and_voter_increment_counts() {
        let mut we = WriterElection::new();
        we.add_weight(VoterWeight::new([0xC1; 32], 1000));
        we.add_voter(voter([0xD1; 32], 600, 0, true));
        assert_eq!(we.weight_count(), 1);
        assert_eq!(we.voter_count(), 1);
    }

    /// The model must change the *outcome*, not just a label.
    ///
    /// The input is held constant across the calls, so a difference in result
    /// can only come from the model.
    #[test]
    fn set_governance_model_affects_elect() {
        let scope = mission_scope(&[0x01; 32]);
        let designator: CoordinatorId = [0xA7; 32];
        let mut we = WriterElection::new();
        we.bind_candidate(CandidateRecord::new(
            designator,
            scope,
            1,
            [0xAA; 32],
            [0u8; 64],
        ))
        .expect("binds");
        we.set_designator(Some(designator));

        let centralized = we
            .elect(&scope, 100)
            .expect("Centralized with a designator must elect");
        assert_eq!(centralized.winner, designator);
        assert_eq!(centralized.governance_model, 0x0001);

        we.set_governance_model(GovernanceModelId::DAO);
        let dao = we
            .elect(&scope, 100)
            .expect_err("Dao ignores the designator, and with no ballots it cannot elect");
        assert!(
            matches!(dao, ElectionError::NoBallots),
            "Dao must fail for lack of ballots, not by another route: {dao:?}"
        );

        we.set_governance_model(GovernanceModelId::AI_ASSISTED);
        let ai = we
            .elect(&scope, 100)
            .expect_err("AiAssisted has no registered policy");
        assert!(
            matches!(ai, ElectionError::UnregisteredModel { .. }),
            "an unregistered model must say so rather than fall through: {ai:?}"
        );

        we.set_governance_model(GovernanceModelId::CENTRALIZED);
        let back = we
            .elect(&scope, 100)
            .expect("switching back to Centralized must elect again");
        assert_eq!(back.winner, designator);
    }

    #[test]
    fn a_slash_banned_voter_is_excluded_and_the_tally_shows_it() {
        let scope = mission_scope(&[0x01; 32]);
        let candidate = [0xB1; 32];
        let mut we = WriterElection::new();
        we.bind_candidate(CandidateRecord::new(
            candidate,
            scope,
            1,
            [0xAA; 32],
            [0u8; 64],
        ))
        .expect("binds");
        we.set_governance_model(GovernanceModelId::DAO);
        we.cast_ballot(ballot([0xA1; 32], candidate, 100));
        we.cast_ballot(ballot([0xA2; 32], candidate, 100));
        we.add_voter(voter([0xA1; 32], 600, 0, true));
        we.add_voter(voter([0xA2; 32], 600, 6, true)); // banned
        we.add_weight(VoterWeight::new([0xA1; 32], 100));
        we.add_weight(VoterWeight::new([0xA2; 32], 100));

        let tally = we.elect(&scope, 100).expect("elects");
        assert_eq!(tally.ballots.len(), 1, "the banned voter's ballot is excluded");
        assert_eq!(tally.ballots[0].voter_peer_id, [0xA1; 32]);
    }

    #[test]
    fn a_ballot_from_an_unknown_voter_is_refused_not_dropped() {
        let scope = mission_scope(&[0x01; 32]);
        let candidate = [0xB1; 32];
        let mut we = WriterElection::new();
        we.bind_candidate(CandidateRecord::new(
            candidate,
            scope,
            1,
            [0xAA; 32],
            [0u8; 64],
        ))
        .expect("binds");
        we.set_governance_model(GovernanceModelId::DAO);
        we.cast_ballot(ballot([0xA1; 32], candidate, 100));
        // No eligibility entry for A1.
        let err = we.elect(&scope, 100).expect_err("unknown voter must refuse");
        assert!(
            matches!(err, ElectionError::UnknownVoter { voter } if voter == [0xA1; 32]),
            "expected UnknownVoter, got {err:?}"
        );
    }

    #[test]
    fn bind_candidate_refuses_a_duplicate() {
        let scope = mission_scope(&[0x01; 32]);
        let mut set = CandidateSet::new();
        bind(&mut set, &scope, [0xB1; 32]);
        let err = set
            .bind(CandidateRecord::new(
                [0xB1; 32],
                scope,
                1,
                [0xAA; 32],
                [0u8; 64],
            ))
            .expect_err("a duplicate candidate must be refused");
        assert_eq!(err, crate::candidacy::CandidacyError::DuplicateCandidate);
    }
}
