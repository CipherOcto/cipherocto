//! Governance registry gates.
//!
//! Every assertion here exists to make a specific refusal reachable. A gate
//! that cannot fail is not a gate, so each one is paired with the input that
//! trips it.

use std::sync::Arc;

use octo_coordinator_types::candidacy::{CandidateRecord, CandidateSet};
use octo_coordinator_types::election::VoterEligibility;
use octo_coordinator_types::governance::{
    ElectionError, ElectionInput, ElectionPolicy, GovernanceModelId, GovernanceRegistry,
    RegistryError, StakeWeightedPolicy, MAJORITY_BPS, TWO_THIRDS_BPS,
};
use octo_coordinator_types::state::{ElectionBallot, ElectionTally};
use octo_coordinator_types::weighted::{VoterWeight, WeightedElectionError};
use octo_scope::{ScopeId, ScopeKind};

fn id(b: u8) -> [u8; 32] {
    [b; 32]
}

fn scope() -> ScopeId {
    ScopeId::new(ScopeKind::MISSION, id(0x01))
}

fn candidates(ids: &[u8]) -> CandidateSet {
    let mut set = CandidateSet::new();
    for b in ids {
        set.bind(CandidateRecord::new(
            id(*b),
            scope(),
            1,
            id(0xAA),
            [0u8; 64],
        ))
        .expect("binds");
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

fn voter(v: u8) -> VoterEligibility {
    VoterEligibility {
        voter: id(v),
        trust_score: 600,
        slash_count: 0,
        is_mission_participant: true,
    }
}

/// A policy at an arbitrary id, for registry-gate tests.
struct Stub(GovernanceModelId);

impl ElectionPolicy for Stub {
    fn id(&self) -> GovernanceModelId {
        self.0
    }

    fn elect(&self, _input: &ElectionInput<'_>) -> Result<ElectionTally, ElectionError> {
        Err(ElectionError::NoCandidates)
    }
}

#[test]
fn the_builtins_register_the_three_canonical_models() {
    let registry = GovernanceRegistry::with_builtins();
    assert_eq!(
        registry.ids(),
        vec![
            GovernanceModelId::CENTRALIZED,
            GovernanceModelId::DAO,
            GovernanceModelId::FEDERATED,
        ]
    );
}

#[test]
fn the_two_reserved_models_are_unregistered_and_fail_closed() {
    let registry = GovernanceRegistry::with_builtins();
    assert!(!registry.contains(GovernanceModelId::AI_ASSISTED));
    assert!(!registry.contains(GovernanceModelId::AUTONOMOUS));

    let set = candidates(&[0xB1]);
    for model in [
        GovernanceModelId::AI_ASSISTED,
        GovernanceModelId::AUTONOMOUS,
    ] {
        let err = registry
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
            .expect_err("unregistered");
        assert_eq!(err, ElectionError::UnregisteredModel { model });
    }
}

#[test]
fn a_third_party_can_register_under_a_reserved_canonical_id() {
    // The whole point of the registry: `AI_ASSISTED` is not implemented by the
    // core, and a registrant makes it exist without editing this crate.
    let registry = GovernanceRegistry::with_builtins();
    registry
        .register(Arc::new(Stub(GovernanceModelId::AI_ASSISTED)))
        .expect("a reserved canonical id is registrable");
    assert!(registry.contains(GovernanceModelId::AI_ASSISTED));
}

#[test]
fn a_third_party_can_register_in_the_extension_namespace() {
    let registry = GovernanceRegistry::new();
    let custom = GovernanceModelId(0x0200);
    assert!(custom.is_extension());
    registry
        .register(Arc::new(Stub(custom)))
        .expect("extension ids are registrable");
    assert_eq!(registry.ids(), vec![custom]);
}

#[test]
fn a_duplicate_id_is_refused_even_when_byte_identical() {
    let registry = GovernanceRegistry::new();
    let custom = GovernanceModelId(0x0200);
    registry
        .register(Arc::new(Stub(custom)))
        .expect("first registers");
    // Same type, same id, same behaviour — still an ambiguity, not a redundancy.
    let err = registry
        .register(Arc::new(Stub(custom)))
        .expect_err("duplicate");
    assert_eq!(err, RegistryError::DuplicateModel { model: custom });
}

#[test]
fn a_reserved_range_id_is_refused() {
    let registry = GovernanceRegistry::new();
    let reserved = GovernanceModelId(0x0010);
    assert!(reserved.is_reserved());
    let err = registry
        .register(Arc::new(Stub(reserved)))
        .expect_err("reserved");
    assert_eq!(err, RegistryError::ReservedId { model: reserved });

    // Zero is reserved too: it is what an unset field encodes.
    let zero = GovernanceModelId(0x0000);
    assert!(zero.is_reserved());
    assert_eq!(
        registry
            .register(Arc::new(Stub(zero)))
            .expect_err("reserved"),
        RegistryError::ReservedId { model: zero }
    );
}

#[test]
fn the_quorum_constants_mean_what_they_say() {
    // 5001, not 5000: at an even total, exactly half must not carry a majority.
    assert_eq!(MAJORITY_BPS, 5_001);
    // 6666, not 6667: at total 3, two thirds is exactly 2.
    assert_eq!(TWO_THIRDS_BPS, 6_666);
}

// -----------------------------------------------------------------------------
// Centralized
// -----------------------------------------------------------------------------

#[test]
fn a_designator_that_is_not_a_candidate_is_refused() {
    let set = candidates(&[0xB1]);
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[],
                voters: &[],
                weights: &[],
                candidates: &set,
                designator: Some(id(0xCC)),
            },
        )
        .expect_err("a designator may choose a candidate, not invent one");
    assert_eq!(
        err,
        ElectionError::DesignatorNotACandidate {
            designator: id(0xCC)
        }
    );
}

#[test]
fn no_ballots_and_no_designator_is_refused() {
    let set = candidates(&[0xB1]);
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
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
        .expect_err("nothing can hold the seat");
    assert_eq!(err, ElectionError::NoDesignator);
}

#[test]
fn an_empty_candidate_set_is_refused() {
    let empty = CandidateSet::new();
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[],
                voters: &[],
                weights: &[],
                candidates: &empty,
                designator: Some(id(0xCC)),
            },
        )
        .expect_err("no candidates");
    assert_eq!(err, ElectionError::NoCandidates);
}

#[test]
fn centralized_replacement_needs_two_thirds() {
    let set = candidates(&[0xB1, 0xB2]);
    let voters: Vec<VoterEligibility> = (0xA1..=0xA3).map(voter).collect();

    // Two of three back B1: two thirds, so B1 carries it.
    let ballots = vec![ballot(0xA1, 0xB1), ballot(0xA2, 0xB1), ballot(0xA3, 0xB2)];
    let tally = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &[],
                candidates: &set,
                designator: None,
            },
        )
        .expect("two thirds elects");
    assert_eq!(tally.winner, id(0xB1));
    assert_eq!(tally.votes_received, 2);
    assert_eq!(tally.votes_total, 3);

    // One of three: below two thirds, so nobody is elected. A 1/1/1 split
    // across three candidates is the only way to fall below the threshold with
    // three voters — a 2/1 split is already two thirds.
    let set = candidates(&[0xB1, 0xB2, 0xB3]);
    let ballots = vec![ballot(0xA1, 0xB1), ballot(0xA2, 0xB2), ballot(0xA3, 0xB3)];
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::CENTRALIZED,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &voters,
                weights: &[],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("one of three is below two thirds");
    assert!(
        matches!(
            err,
            ElectionError::Weighted(WeightedElectionError::QuorumNotMet {
                winner_weight: 1,
                total_weight: 3,
                quorum_bps: 6_666,
            })
        ),
        "got {err:?}"
    );
}

#[test]
fn a_ballot_from_an_unknown_voter_is_refused() {
    let set = candidates(&[0xB1]);
    let ballots = vec![ballot(0xA1, 0xB1)];
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &[], // no eligibility entry for A1
                weights: &[VoterWeight::new(id(0xA1), 10)],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("unknown voter");
    assert_eq!(err, ElectionError::UnknownVoter { voter: id(0xA1) });
}

#[test]
fn a_ballot_for_an_unbound_candidate_is_refused() {
    let set = candidates(&[0xB1]);
    let ballots = vec![ballot(0xA1, 0xB2)]; // B2 is not bound
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &ballots,
                voters: &[voter(0xA1)],
                weights: &[VoterWeight::new(id(0xA1), 10)],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("unbound candidate");
    assert_eq!(
        err,
        ElectionError::Weighted(WeightedElectionError::UnboundCandidate {
            candidate: id(0xB2)
        })
    );
}

#[test]
fn a_policy_with_an_out_of_range_quorum_refuses_at_the_tally() {
    let registry = GovernanceRegistry::new();
    registry
        .register(Arc::new(StakeWeightedPolicy { quorum_bps: 0 }))
        .expect("registers");
    let set = candidates(&[0xB1]);
    let err = registry
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[ballot(0xA1, 0xB1)],
                voters: &[voter(0xA1)],
                weights: &[VoterWeight::new(id(0xA1), 10)],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("a zero quorum would elect anyone");
    assert_eq!(
        err,
        ElectionError::Weighted(WeightedElectionError::InvalidQuorum { bps: 0 })
    );
}

#[test]
fn a_duplicate_voter_weight_is_refused() {
    let set = candidates(&[0xB1]);
    let err = GovernanceRegistry::with_builtins()
        .elect(
            GovernanceModelId::DAO,
            &ElectionInput {
                scope: &scope(),
                election_epoch: 100,
                ballots: &[ballot(0xA1, 0xB1)],
                voters: &[voter(0xA1)],
                weights: &[
                    VoterWeight::new(id(0xA1), 10),
                    VoterWeight::new(id(0xA1), 999),
                ],
                candidates: &set,
                designator: None,
            },
        )
        .expect_err("which weight applies is ambiguous");
    assert_eq!(
        err,
        ElectionError::Weighted(WeightedElectionError::DuplicateWeight { voter: id(0xA1) })
    );
}
