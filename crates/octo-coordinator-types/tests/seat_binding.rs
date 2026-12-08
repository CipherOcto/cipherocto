//! Seat-binding test vectors.
//!
//! The properties that matter: epoch zero is unrepresentable, two bindings for
//! one scope at one epoch with different holders are **refused** rather than
//! tie-broken, bindings for different scopes do not compete, and a tally
//! elects *into* a binding rather than being one.

use octo_coordinator_types::binding::{BindingError, SeatBinding};
use octo_coordinator_types::candidacy::{CandidateRecord, CandidateSet};
use octo_coordinator_types::governance::GovernanceModelId;
use octo_coordinator_types::state::{ElectionBallot, ElectionTally};
use octo_coordinator_types::weighted::{
    elect_weighted, VoterWeight, WeightedElectionError, REPUTATION_WEIGHTED_MODEL,
};
use octo_scope::{ScopeId, ScopeKind};

/// The reputation-weighted model, as the id `elect_weighted` now takes.
fn elect_w(
    scope: &ScopeId,
    epoch: u64,
    ballots: &[ElectionBallot],
    weights: &[VoterWeight],
    quorum_bps: u32,
    set: &CandidateSet,
) -> Result<ElectionTally, WeightedElectionError> {
    elect_weighted(
        scope,
        epoch,
        ballots,
        weights,
        quorum_bps,
        set,
        GovernanceModelId(REPUTATION_WEIGHTED_MODEL),
    )
}

fn id(b: u8) -> [u8; 32] {
    [b; 32]
}

fn shard() -> ScopeId {
    ScopeId::new(ScopeKind::SHARD, [0x11; 32])
}

fn mission() -> ScopeId {
    ScopeId::new(ScopeKind::MISSION, [0x22; 32])
}

fn binding(scope: ScopeId, holder: u8, epoch: u64) -> SeatBinding {
    SeatBinding::new(scope, id(holder), epoch).expect("a non-zero epoch binds")
}

/// Epoch zero is not a binding.
///
/// The advertisement rule reads `epoch != 0` as "the writer is real". Making
/// zero unrepresentable turns that runtime check into a type property: a
/// binding in hand *is* a real writer.
#[test]
fn epoch_zero_cannot_be_a_binding() {
    assert_eq!(
        SeatBinding::new(shard(), id(0xAA), 0).expect_err("zero is not a binding"),
        BindingError::ZeroEpoch
    );
}

/// A higher epoch supersedes a lower one, and a lower one does not supersede a
/// higher one.
#[test]
fn a_higher_epoch_supersedes_a_lower_one() {
    let old = binding(shard(), 0xAA, 10);
    let new = binding(shard(), 0xBB, 11);

    assert!(new.supersedes(&old).expect("same scope"));
    assert!(!old.supersedes(&new).expect("same scope"));
}

/// The same fact stated twice is not a conflict.
#[test]
fn an_identical_binding_does_not_supersede_itself() {
    let a = binding(shard(), 0xAA, 10);
    let b = binding(shard(), 0xAA, 10);

    assert!(!a.supersedes(&b).expect("same scope, same holder"));
    assert!(!b.supersedes(&a).expect("same scope, same holder"));
}

/// Two holders at one epoch are refused, not tie-broken.
///
/// The core owns no clock and no HLC. A tie-break it invented would be one two
/// replicas could disagree about, so the lease layer resolves same-term
/// ordering itself and hands this module an epoch that already reflects it.
#[test]
fn two_holders_at_one_epoch_are_refused() {
    let a = binding(shard(), 0xAA, 10);
    let b = binding(shard(), 0xBB, 10);

    assert_eq!(
        a.supersedes(&b).expect_err("two holders at one epoch"),
        BindingError::AmbiguousEpoch { epoch: 10 }
    );
    assert_eq!(
        b.supersedes(&a).expect_err("two holders at one epoch"),
        BindingError::AmbiguousEpoch { epoch: 10 }
    );
}

/// Bindings for different scopes do not compete.
#[test]
fn bindings_for_different_scopes_do_not_compete() {
    let s = binding(shard(), 0xAA, 10);
    let m = binding(mission(), 0xAA, 99);

    assert_eq!(
        s.supersedes(&m).expect_err("different scopes"),
        BindingError::ScopeMismatch {
            left: shard(),
            right: mission()
        }
    );
}

/// The current binding is the one with the highest epoch.
#[test]
fn the_current_binding_is_the_highest_epoch() {
    let bindings = [
        binding(shard(), 0xAA, 10),
        binding(shard(), 0xBB, 30),
        binding(shard(), 0xCC, 20),
    ];

    let current = SeatBinding::current(&bindings)
        .expect("one scope")
        .expect("non-empty");
    assert_eq!(current.holder, id(0xBB));
    assert_eq!(current.epoch, 30);
}

/// A set spanning two scopes is refused rather than silently ranked.
#[test]
fn a_set_spanning_two_scopes_is_refused() {
    let bindings = [binding(shard(), 0xAA, 10), binding(mission(), 0xBB, 30)];

    assert!(matches!(
        SeatBinding::current(&bindings).expect_err("two scopes"),
        BindingError::ScopeMismatch { .. }
    ));
}

/// A set whose highest epoch is claimed twice is refused.
///
/// The lower binding is passed over on the way up, so the refusal comes from
/// the two bindings that share the top epoch — which is what makes this a
/// test of `current` rather than a second test of `supersedes`.
#[test]
fn a_set_with_an_ambiguous_top_epoch_is_refused() {
    let bindings = [
        binding(shard(), 0xAA, 10),
        binding(shard(), 0xBB, 30),
        binding(shard(), 0xCC, 30),
    ];

    assert_eq!(
        SeatBinding::current(&bindings).expect_err("ambiguous top"),
        BindingError::AmbiguousEpoch { epoch: 30 }
    );
}

/// An empty set has no current binding.
#[test]
fn an_empty_set_has_no_current_binding() {
    assert_eq!(SeatBinding::current(&[]).expect("empty is fine"), None);
}

/// A weighted election elects *into* a binding.
///
/// This is the property that makes the two mechanisms interoperable: the tally
/// is not a binding, and the binding is what a consumer reads.
#[test]
fn a_tally_elects_into_a_binding() {
    let scope = shard();
    let mut set = CandidateSet::new();
    for b in [0xAAu8, 0xBB] {
        set.bind(CandidateRecord::new(id(b), scope, 100, [b; 32], [b; 64]))
            .expect("binds");
    }
    let ballot = |v: u8, c: u8| ElectionBallot {
        voter_peer_id: id(v),
        candidate_peer_id: id(c),
        ballot_epoch: 100,
        signature: [0u8; 64],
    };
    let ballots = vec![ballot(0x01, 0xAA), ballot(0x02, 0xBB)];
    let weights = vec![
        VoterWeight::new(id(0x01), 60),
        VoterWeight::new(id(0x02), 40),
    ];

    let tally = elect_w(&scope, 100, &ballots, &weights, 5_000, &set).expect("elects");
    let bound = SeatBinding::from_tally(&tally).expect("a tally with a winner binds");

    assert_eq!(
        bound.scope, scope,
        "the binding names the seat the tally was for"
    );
    assert_eq!(bound.holder, tally.winner);
    assert_eq!(bound.epoch, tally.election_epoch);
}

/// A tally whose winner is the zero id cannot bind a seat.
///
/// `ElectionTally.winner` is a bare `CoordinatorId`, so zero is what an unset
/// winner encodes — a tally can carry one, and the binding must refuse it.
#[test]
fn a_tally_with_no_winner_cannot_bind() {
    let mut tally = {
        let scope = shard();
        let mut set = CandidateSet::new();
        set.bind(CandidateRecord::new(
            id(0xAA),
            scope,
            100,
            [0xAA; 32],
            [0xAA; 64],
        ))
        .expect("binds");
        elect_w(
            &scope,
            100,
            &[ElectionBallot {
                voter_peer_id: id(0x01),
                candidate_peer_id: id(0xAA),
                ballot_epoch: 100,
                signature: [0u8; 64],
            }],
            &[VoterWeight::new(id(0x01), 10)],
            5_000,
            &set,
        )
        .expect("elects")
    };
    tally.winner = [0u8; 32];

    assert_eq!(
        SeatBinding::from_tally(&tally).expect_err("no winner"),
        BindingError::TallyHasNoWinner
    );
}

/// A root designation elects into a binding too, by the same route.
#[test]
fn a_root_designation_elects_into_a_binding() {
    use octo_coordinator_types::root::{designate_unilaterally, RootAuthority};

    let scope = shard();
    let mut set = CandidateSet::new();
    set.bind(CandidateRecord::new(
        id(0xAA),
        scope,
        100,
        [0xAA; 32],
        [0xAA; 64],
    ))
    .expect("binds");

    let tally = designate_unilaterally(
        &RootAuthority::acknowledge_test_environment(),
        &scope,
        id(0xAA),
        7,
        &set,
    )
    .expect("designates");

    let bound = SeatBinding::from_tally(&tally).expect("binds");
    assert_eq!(bound.holder, id(0xAA));
    assert_eq!(bound.epoch, 7);
    assert_eq!(bound.scope, scope);
}
