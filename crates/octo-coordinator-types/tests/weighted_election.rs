//! Reputation-weighted election test vectors.
//!
//! The property that matters most here is the one the DAO branch of
//! `elect_coordinator` gets wrong: a weighted tally must be in weight units,
//! and the weight must change the outcome when the ballot counts disagree with
//! it. A vector that elects the ballot leader while claiming a weighted result
//! would pass every count-only assertion, so the first vector below is
//! deliberately one where counts and weights point at different candidates.

use octo_coordinator_types::candidacy::{CandidateRecord, CandidateSet, ScopeId, ScopeKind};
use octo_coordinator_types::state::ElectionBallot;
use octo_coordinator_types::weighted::{
    elect_weighted, ReputationWeight, WeightedElectionError, REPUTATION_WEIGHTED_MODEL,
};

fn id(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn scope() -> ScopeId {
    ScopeId::new(ScopeKind::SHARD, [0x11; 32])
}

fn record(byte: u8, scope: ScopeId) -> CandidateRecord {
    CandidateRecord::new(id(byte), scope, 100, [byte; 32], [byte; 64])
}

fn set_with(bytes: &[u8]) -> CandidateSet {
    let mut set = CandidateSet::new();
    for b in bytes {
        set.bind(record(*b, scope())).expect("binds");
    }
    set
}

fn ballot(voter: u8, candidate: u8) -> ElectionBallot {
    ElectionBallot {
        voter_peer_id: id(voter),
        candidate_peer_id: id(candidate),
        ballot_epoch: 100,
        signature: [0u8; 64],
    }
}

/// Weight beats ballot count — the inverse of the DAO defect.
///
/// Three voters back `0xAA` and one backs `0xBB`, but the single `0xBB` voter
/// carries more weight than all three `0xAA` voters together. `0xBB` must win.
/// A count-based tally would elect `0xAA` and call it weighted.
#[test]
fn weight_decides_against_ballot_count() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![
        ballot(0x01, 0xAA),
        ballot(0x02, 0xAA),
        ballot(0x03, 0xAA),
        ballot(0x04, 0xBB),
    ];
    let weights = vec![
        ReputationWeight::new(id(0x01), 10),
        ReputationWeight::new(id(0x02), 10),
        ReputationWeight::new(id(0x03), 10),
        ReputationWeight::new(id(0x04), 100),
    ];

    let tally = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");

    assert_eq!(tally.winner, id(0xBB), "weight must outrank ballot count");
    assert_eq!(tally.votes_received, 100);
    assert_eq!(tally.votes_total, 130);
    assert_eq!(tally.governance_model, REPUTATION_WEIGHTED_MODEL);
}

/// The reported figures are weight, and they are consistent with each other.
#[test]
fn the_tally_reports_weight_units() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 7),
        ReputationWeight::new(id(0x02), 3),
    ];

    let tally = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");

    // Two ballots, weight 10 — a count-based tally would say 1 and 2.
    assert_eq!(tally.votes_received, 7);
    assert_eq!(tally.votes_total, 10);
    assert_eq!(tally.ballots.len(), 2);
}

/// The outcome does not depend on the order the caller supplied inputs in.
#[test]
fn the_outcome_is_independent_of_input_order() {
    let set = set_with(&[0xAA, 0xBB, 0xCC]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB), ballot(0x03, 0xCC)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 60),
        ReputationWeight::new(id(0x02), 20),
        ReputationWeight::new(id(0x03), 25),
    ];

    let forward = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");

    let mut reversed_ballots = ballots.clone();
    reversed_ballots.reverse();
    let mut reversed_weights = weights.clone();
    reversed_weights.reverse();
    let reversed = elect_weighted(
        &scope(),
        100,
        &reversed_ballots,
        &reversed_weights,
        5_000,
        &set,
    )
    .expect("elects");

    assert_eq!(forward.winner, id(0xAA));
    assert_eq!(reversed.winner, forward.winner);
    assert_eq!(reversed.votes_received, forward.votes_received);
    assert_eq!(reversed.votes_total, forward.votes_total);
    // Ballots land in canonical order either way.
    assert_eq!(reversed.ballots, forward.ballots);
}

/// Equal weight is tie-broken by lexicographic byte order, not by input order.
#[test]
fn an_equal_weight_tie_breaks_lexicographically() {
    let set = set_with(&[0xFF, 0x01]);
    let ballots = vec![ballot(0x01, 0xFF), ballot(0x02, 0x01)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 50),
        ReputationWeight::new(id(0x02), 50),
    ];

    let tally = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");

    assert_eq!(tally.winner, id(0x01), "the lower byte sequence wins");
    assert_eq!(tally.votes_received, 50);
}

/// A candidate that fails quorum is refused, and the error carries the figures.
#[test]
fn an_unmet_quorum_is_refused_with_the_figures() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 40),
        ReputationWeight::new(id(0x02), 60),
    ];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 9_000, &set)
        .expect_err("60% is under a 90% quorum");

    assert_eq!(
        err,
        WeightedElectionError::QuorumNotMet {
            winner_weight: 60,
            total_weight: 100,
            quorum_bps: 9_000,
        }
    );
}

/// Quorum is inclusive at the threshold: exactly meeting it elects.
#[test]
fn quorum_is_inclusive_at_the_threshold() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 40),
        ReputationWeight::new(id(0x02), 60),
    ];

    let tally =
        elect_weighted(&scope(), 100, &ballots, &weights, 6_000, &set).expect("60% meets 60%");

    assert_eq!(tally.winner, id(0xBB));
}

/// A ballot for a non-candidate ends the election rather than being dropped.
///
/// Dropping it would produce a winner another replica — whose candidate set
/// differs — would not reproduce.
#[test]
fn a_ballot_for_an_unbound_candidate_is_refused() {
    let set = set_with(&[0xAA]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xCC)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 10),
        ReputationWeight::new(id(0x02), 10),
    ];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set)
        .expect_err("0xCC is not a candidate");

    assert_eq!(
        err,
        WeightedElectionError::UnboundCandidate {
            candidate: id(0xCC)
        }
    );
}

/// Two ballots from one voter are refused rather than deduplicated.
///
/// Under weighting a duplicate double-counts, so keeping the last one would
/// make the outcome depend on which ballot the caller happened to keep.
#[test]
fn a_duplicate_ballot_is_refused() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x01, 0xBB)];
    let weights = vec![ReputationWeight::new(id(0x01), 10)];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set)
        .expect_err("one voter cannot vote twice");

    assert_eq!(
        err,
        WeightedElectionError::DuplicateBallot { voter: id(0x01) }
    );
}

/// A voter with no weight entry is refused, not silently treated as zero.
#[test]
fn a_ballot_from_an_unweighted_voter_is_refused() {
    let set = set_with(&[0xAA]);
    let ballots = vec![ballot(0x01, 0xAA)];
    let weights = vec![ReputationWeight::new(id(0x99), 10)];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set)
        .expect_err("voter 0x01 has no weight");

    assert_eq!(
        err,
        WeightedElectionError::UnweightedVoter { voter: id(0x01) }
    );
}

/// Two weight entries for one voter are refused.
#[test]
fn a_duplicate_weight_entry_is_refused() {
    let set = set_with(&[0xAA]);
    let ballots = vec![ballot(0x01, 0xAA)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 10),
        ReputationWeight::new(id(0x01), 20),
    ];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set)
        .expect_err("one voter cannot have two weights");

    assert_eq!(
        err,
        WeightedElectionError::DuplicateWeight { voter: id(0x01) }
    );
}

/// A zero weight is allowed and contributes nothing; all-zero is refused.
#[test]
fn zero_weight_is_counted_but_an_all_zero_tally_is_refused() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 0),
        ReputationWeight::new(id(0x02), 5),
    ];

    let tally = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");
    assert_eq!(tally.winner, id(0xBB));
    assert_eq!(tally.votes_total, 5);

    let all_zero = vec![
        ReputationWeight::new(id(0x01), 0),
        ReputationWeight::new(id(0x02), 0),
    ];
    let err = elect_weighted(&scope(), 100, &ballots, &all_zero, 5_000, &set)
        .expect_err("nothing was cast");
    assert_eq!(err, WeightedElectionError::NoWeightCast);
}

/// A total past `u64::MAX` is refused rather than saturated.
///
/// Saturating would silently change which candidate meets quorum.
#[test]
fn an_overflowing_total_is_refused() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), u64::MAX),
        ReputationWeight::new(id(0x02), 1),
    ];

    let err = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set)
        .expect_err("MAX + 1 does not fit");

    assert_eq!(err, WeightedElectionError::WeightOverflow);
}

/// The quorum comparison itself cannot overflow at the largest weights.
///
/// Two voters at `u64::MAX / 2` each sum below `u64::MAX`, so the total fits —
/// but the cross-multiplication would not. The election must still be decided.
#[test]
fn the_quorum_comparison_survives_the_largest_fitting_total() {
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let half = u64::MAX / 2;
    let weights = vec![
        ReputationWeight::new(id(0x01), half),
        ReputationWeight::new(id(0x02), half),
    ];

    // 50% of a near-u64::MAX total. An overflowing cross-multiply would wrap
    // and reach a wrong verdict here.
    let tally = elect_weighted(&scope(), 100, &ballots, &weights, 5_000, &set).expect("elects");

    assert_eq!(tally.winner, id(0xAA), "equal weight ties break lex");
    assert_eq!(tally.votes_total, half * 2);
}

/// A quorum outside `1..=10_000` bps is a configuration error, not an election.
#[test]
fn an_out_of_range_quorum_is_refused() {
    let set = set_with(&[0xAA]);
    let ballots = vec![ballot(0x01, 0xAA)];
    let weights = vec![ReputationWeight::new(id(0x01), 10)];

    for bps in [0u32, 10_001, u32::MAX] {
        let err =
            elect_weighted(&scope(), 100, &ballots, &weights, bps, &set).expect_err("out of range");
        assert_eq!(err, WeightedElectionError::InvalidQuorum { bps });
    }
}

/// An election with no candidates, and one with no ballots, are both refused.
#[test]
fn an_empty_candidate_set_or_ballot_set_is_refused() {
    let empty = CandidateSet::new();
    let weights = vec![ReputationWeight::new(id(0x01), 10)];

    assert_eq!(
        elect_weighted(
            &scope(),
            100,
            &[ballot(0x01, 0xAA)],
            &weights,
            5_000,
            &empty
        )
        .expect_err("no candidates"),
        WeightedElectionError::NoCandidates
    );

    let set = set_with(&[0xAA]);
    assert_eq!(
        elect_weighted(&scope(), 100, &[], &weights, 5_000, &set).expect_err("no ballots"),
        WeightedElectionError::NoBallots
    );
}

/// Two scopes over the same subject must not share an election id.
///
/// The candidacy signing preimage covers the scope kind; a derivation that
/// covers only the subject would let a mission seat and a shard seat over the
/// same 32 bytes produce one id, and a tally persisted under it could not be
/// attributed to the seat it was elected for.
#[test]
fn two_scopes_over_one_subject_do_not_share_an_election_id() {
    use octo_coordinator_types::election::compute_election_id;

    let subject = [0x11; 32];
    let mission = ScopeId::new(ScopeKind::MISSION, subject);
    let shard = ScopeId::new(ScopeKind::SHARD, subject);

    assert_ne!(mission.election_id(100, 0x00), shard.election_id(100, 0x00));

    // And the scoped derivation is domain-separated from the RFC-0855p-b one,
    // so the mission path cannot collide with it either.
    assert_ne!(
        mission.election_id(100, 0x00),
        compute_election_id(&subject, 100, 0x00)
    );

    // Distinctness is not an accident of this pair: every canonical kind
    // differs over one subject.
    let kinds = [ScopeKind::MISSION, ScopeKind::DOMAIN, ScopeKind::SHARD];
    for a in kinds {
        for b in kinds {
            let left = ScopeId::new(a, subject);
            let right = ScopeId::new(b, subject);
            assert_eq!(
                a == b,
                left.election_id(100, 0x00) == right.election_id(100, 0x00)
            );
        }
    }
}

/// A weighted tally's discriminant is in the extension namespace, outside the
/// canonical `0x0001..=0x0005` model range, so it cannot be mistaken for one.
///
/// Compared against the live enum rather than a literal: the property is that
/// the discriminant is above *every* canonical model, which stays true if the
/// canonical assignment is ever amended.
#[test]
fn the_discriminant_is_outside_the_canonical_model_range() {
    use octo_coordinator_types::election::GovernanceModel;

    let canonical = [
        GovernanceModel::Centralized.discriminant(),
        GovernanceModel::Federated.discriminant(),
        GovernanceModel::Dao.discriminant(),
        GovernanceModel::AiAssisted.discriminant(),
        GovernanceModel::Autonomous.discriminant(),
    ];

    assert_eq!(REPUTATION_WEIGHTED_MODEL, 0x0101);
    for model in canonical {
        assert!(
            REPUTATION_WEIGHTED_MODEL > model,
            "weighted discriminant 0x{REPUTATION_WEIGHTED_MODEL:04x} must sit above \
             canonical model 0x{model:04x}"
        );
    }
}

/// A tally records the seat it was elected for.
///
/// Without this the scope is recoverable only by re-deriving `election_id`,
/// which is a hash and not invertible, so a tally that left its registry row
/// could not be attributed to the seat it was elected for.
#[test]
fn a_tally_records_the_scope_it_was_elected_for() {
    use octo_coordinator_types::candidacy::ScopeKind;
    use octo_coordinator_types::election::mission_scope;

    let shard = scope();
    let set = set_with(&[0xAA, 0xBB]);
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        ReputationWeight::new(id(0x01), 60),
        ReputationWeight::new(id(0x02), 40),
    ];

    let tally = elect_weighted(&shard, 100, &ballots, &weights, 5_000, &set).expect("elects");
    assert_eq!(
        tally.scope, shard,
        "a role-agnostic tally carries the scope it was given"
    );
    assert_eq!(tally.scope.kind, ScopeKind::SHARD);

    // The mission path maps its mission id to a scope losslessly.
    let mission = mission_scope(&[0x11; 32]);
    assert_eq!(mission.kind, ScopeKind::MISSION);
    assert_eq!(mission.subject, [0x11; 32]);

    // Two scopes over one subject are distinguishable on the tally itself,
    // not only through the election id.
    let mission_tally = elect_weighted(&mission, 100, &ballots, &weights, 5_000, &{
        let mut s = CandidateSet::new();
        for b in [0xAAu8, 0xBB] {
            s.bind(CandidateRecord::new(id(b), mission, 100, [b; 32], [b; 64]))
                .expect("binds");
        }
        s
    })
    .expect("elects");

    assert_ne!(tally.scope, mission_tally.scope);
    assert_ne!(tally.election_id, mission_tally.election_id);
}
