//! Canonical test vectors for the election surface.
//!
//! RFC-0855p-b §Election Algorithm-275 pinned five governance-model branches
//! behind `elect_coordinator`. Those branches are gone: the election is now
//! [`GovernanceRegistry::elect`] over a registered
//! [`ElectionPolicy`](octo_coordinator_types::governance::ElectionPolicy).
//! These vectors pin the same properties against the registry.
//!
//! Two vectors changed meaning rather than shape, and the reason is recorded
//! here so the change is visible at the assertion rather than at the value:
//!
//! - **TV-EL-1** was "DAO top-stake wins if no candidate reaches a majority".
//!   That fallback is deleted — it ignored ballots and designated by plutocracy.
//!   The vector now pins the stake-**weighted** vote the RFC's authority scope
//!   describes, in which the voter's stake is the weight.
//! - **TV-EL-5** was a `CoordinatorError::ElectionTimeout`. A quorum failure is
//!   now a weighted-tally refusal carrying its figures, not a timeout.

use octo_coordinator_types::candidacy::{CandidateRecord, CandidateSet};
use octo_coordinator_types::election::{mission_scope, tie_break, VoterEligibility};
use octo_coordinator_types::governance::{
    ElectionError, ElectionInput, GovernanceModelId, GovernanceRegistry, StakeWeightedPolicy,
};
use octo_coordinator_types::state::ElectionBallot;
use octo_coordinator_types::weighted::{VoterWeight, WeightedElectionError};
use octo_scope::{ScopeId, ScopeKind};

fn ballot(voter: [u8; 32], candidate: [u8; 32], epoch: u64) -> ElectionBallot {
    ElectionBallot {
        voter_peer_id: voter,
        candidate_peer_id: candidate,
        ballot_epoch: epoch,
        signature: [0u8; 64],
    }
}

fn voter(v: [u8; 32]) -> VoterEligibility {
    VoterEligibility {
        voter: v,
        trust_score: 600,
        slash_count: 0,
        is_mission_participant: true,
    }
}

fn scope() -> ScopeId {
    mission_scope(&[0x01u8; 32])
}

fn candidates(ids: &[[u8; 32]]) -> CandidateSet {
    let mut set = CandidateSet::new();
    for id in ids {
        set.bind(CandidateRecord::new(*id, scope(), 1, [0xAA; 32], [0u8; 64]))
            .expect("binds");
    }
    set
}

/// One ballot per voter, weight one — the shape a head-count model uses.
fn unit_weights(voters: &[[u8; 32]]) -> Vec<VoterWeight> {
    voters.iter().map(|v| VoterWeight::new(*v, 1)).collect()
}

// TV-EL-1: DAO is a stake-weighted vote, so the voter's stake decides.
#[test]
fn tv_el_1_dao_is_stake_weighted() {
    let c1 = [0x01u8; 32];
    let c2 = [0x02u8; 32];
    // Two voters back c1, one backs c2 — but the single c2 voter holds more
    // stake than both c1 voters together. Under the deleted ballot-count
    // comparison c1 won; under a weighted vote c2 must.
    let ballots = vec![
        ballot([0xA1; 32], c1, 100),
        ballot([0xA2; 32], c1, 100),
        ballot([0xA3; 32], c2, 100),
    ];
    let voters = vec![voter([0xA1; 32]), voter([0xA2; 32]), voter([0xA3; 32])];
    let weights = vec![
        VoterWeight::new([0xA1; 32], 10),
        VoterWeight::new([0xA2; 32], 10),
        VoterWeight::new([0xA3; 32], 100),
    ];
    let set = candidates(&[c1, c2]);

    let tally = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &weights,
                candidates: &set,
                designator: None,
            },
        )
        .expect("elects");

    assert_eq!(tally.winner, c2, "stake weight must outrank ballot count");
    assert_eq!(tally.votes_received, 100);
    assert_eq!(tally.votes_total, 120);
    assert_eq!(tally.governance_model, 0x0002);
}

// TV-EL-2: Centralized creator-designates-first.
#[test]
fn tv_el_2_centralized_creator_designates_first() {
    let designator = [0xBBu8; 32];
    let set = candidates(&[designator]);
    let tally = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[],
                voters: &[],
                weights: &[],
                candidates: &set,
                designator: Some(designator),
            },
        )
        .expect("elects");
    assert_eq!(tally.winner, designator);
    assert_eq!(tally.governance_model, 0x0001);
}

// TV-EL-3: Federated — a strict majority of weight carries the seat.
// 7 representatives, 4 back the candidate.
#[test]
fn tv_el_3_federated_majority_of_weight() {
    let reps: Vec<[u8; 32]> = (1..=7u8).map(|i| [i; 32]).collect();
    let candidate = [0xFFu8; 32];
    let other = [0xAAu8; 32];
    let ballots: Vec<ElectionBallot> = reps
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            if i < 4 {
                ballot(r, candidate, 100)
            } else {
                ballot(r, other, 100)
            }
        })
        .collect();
    let voters: Vec<VoterEligibility> = reps.iter().map(|&v| voter(v)).collect();
    let weights = unit_weights(&reps);
    let set = candidates(&[candidate, other]);

    let tally = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::FEDERATED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &weights,
                candidates: &set,
                designator: None,
            },
        )
        .expect("elects");
    assert_eq!(tally.winner, candidate);
    assert_eq!(tally.votes_received, 4);
    assert_eq!(tally.votes_total, 7);
}

// TV-EL-4a: An equal-weight split elects **nobody** under a majority quorum.
//
// The old `elect_dao` and `elect_federated` reached the lex tie-break here,
// because their thresholds compared a ballot count against a stake total and
// could be met by a tie. Under a strict majority of weight a tie means neither
// candidate has a majority, so the seat is refused rather than filled by byte
// order. Electing by lexicographic order is not a decision any voter made.
#[test]
fn tv_el_4a_equal_weight_split_elects_nobody() {
    let low = [0x01u8; 32];
    let high = [0xFFu8; 32];
    let ballots = vec![ballot([0xA1; 32], low, 100), ballot([0xA2; 32], high, 100)];
    let voters = vec![voter([0xA1; 32]), voter([0xA2; 32])];
    let weights = vec![
        VoterWeight::new([0xA1; 32], 1000),
        VoterWeight::new([0xA2; 32], 1000),
    ];
    let set = candidates(&[low, high]);

    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &weights,
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("a 50/50 split has no majority");
    assert!(
        matches!(
            err,
            ElectionError::Weighted(WeightedElectionError::QuorumNotMet {
                winner_weight: 1000,
                total_weight: 2000,
                quorum_bps: 5_001,
            })
        ),
        "expected QuorumNotMet at the majority threshold, got {err:?}"
    );
}

// TV-EL-4b: The lex tie-break is reachable when a policy's quorum allows a
// plurality — which is what a registered policy is for.
//
// A plurality model is a legitimate choice for a scope that wants a seat filled
// rather than left empty; it is registered under the canonical id in a registry
// built for it, and it is the only shape in which the tie-break decides.
#[test]
fn tv_el_4b_lex_tie_break_under_a_plurality_policy() {
    use std::sync::Arc;

    let low = [0x01u8; 32];
    let high = [0xFFu8; 32];
    let ballots = vec![ballot([0xA1; 32], low, 100), ballot([0xA2; 32], high, 100)];
    let voters = vec![voter([0xA1; 32]), voter([0xA2; 32])];
    let weights = vec![
        VoterWeight::new([0xA1; 32], 1000),
        VoterWeight::new([0xA2; 32], 1000),
    ];
    let set = candidates(&[low, high]);

    let registry = GovernanceRegistry::new();
    registry
        .register(Arc::new(StakeWeightedPolicy { quorum_bps: 1 }))
        .expect("a plurality DAO policy registers under the canonical id");

    let tally = registry
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &weights,
                candidates: &set,
                designator: None,
            },
        )
        .expect("a plurality quorum admits a tie");
    assert_eq!(tally.winner, low, "lex-min coordinator wins the tie");
    assert_eq!(tally.votes_received, 1000);
    assert_eq!(tally.votes_total, 2000);
}

// TV-EL-5: Quorum not met — refused with its figures, not a timeout.
#[test]
fn tv_el_5_quorum_not_met_is_refused_with_figures() {
    let reps: Vec<[u8; 32]> = (1..=5u8).map(|i| [i; 32]).collect();
    let ballots: Vec<ElectionBallot> = reps
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            let candidate = match i {
                0..=1 => [0xAAu8; 32],
                2..=3 => [0xBBu8; 32],
                _ => [0xCCu8; 32],
            };
            ballot(r, candidate, 100)
        })
        .collect();
    let voters: Vec<VoterEligibility> = reps.iter().map(|&v| voter(v)).collect();
    let weights = unit_weights(&reps);
    let set = candidates(&[[0xAAu8; 32], [0xBBu8; 32], [0xCCu8; 32]]);

    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::FEDERATED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &weights,
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("no candidate reaches a majority");
    assert!(
        matches!(
            err,
            ElectionError::Weighted(WeightedElectionError::QuorumNotMet {
                winner_weight: 2,
                total_weight: 5,
                ..
            })
        ),
        "expected QuorumNotMet with its figures, got {err:?}"
    );
}

// TV-EL-6: Empty ballot set under a ballot-driven model.
#[test]
fn tv_el_6_empty_ballot_set_is_refused() {
    let set = candidates(&[[0x01u8; 32]]);
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[],
                voters: &[],
                weights: &[],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("no ballots");
    assert_eq!(err, ElectionError::NoBallots);
}

// TV-EL-7: An unregistered id fails closed. The two reserved models are in
// exactly this state, and the core no longer claims to know they exist.
#[test]
fn tv_el_7_unregistered_model_fails_closed() {
    let set = candidates(&[[0x01u8; 32]]);
    for model in [
        GovernanceModelId::AI_ASSISTED,
        GovernanceModelId::AUTONOMOUS,
    ] {
        let err = GovernanceRegistry::with_builtins()
            .elect(
                model,
                &ElectionInput {
                    scope: &scope(),
                    election_epoch: 100,
                    ballots: &[],
                    voters: &[],
                    weights: &[],
                    candidates: &set,
                    designator: None,
                },
            )
            .expect_err("reserved ids have no registered policy");
        assert_eq!(err, ElectionError::UnregisteredModel { model });
    }
}

#[test]
fn tv_el_aux_tie_break_lex_byte_ordering() {
    let a = [0x11u8; 32];
    let b = [0x22u8; 32];
    let c = [0x33u8; 32];
    assert_eq!(tie_break(&[c, a, b]), a);
}

#[test]
fn tv_el_aux_scope_is_the_mission_kind() {
    assert_eq!(scope().kind, ScopeKind::MISSION);
}
