//! Candidacy + root-authority test vectors.
//!
//! These pin the two invariants that make a root designation a test
//! convenience rather than a backdoor: the designator must be a bound
//! candidate, and a root tally must be distinguishable from a voted one.

use octo_coordinator_types::candidacy::{CandidacyError, CandidateRecord, CandidateSet};
use octo_coordinator_types::root::{
    designate_unilaterally, RootAuthority, RootAuthorityError, ROOT_AUTHORITY_MODEL,
};
use octo_scope::{ScopeId, ScopeKind};

fn candidate(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn proof(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn record(byte: u8, scope: ScopeId, epoch: u64) -> CandidateRecord {
    CandidateRecord::new(candidate(byte), scope, epoch, proof(byte), [byte; 64])
}

fn shard_scope() -> ScopeId {
    ScopeId::new(ScopeKind::SHARD, [0x11; 32])
}

fn set_with(bytes: &[u8], scope: ScopeId) -> CandidateSet {
    let mut set = CandidateSet::new();
    for (i, b) in bytes.iter().enumerate() {
        set.bind(record(*b, scope, 100 + i as u64))
            .expect("a well-formed record binds");
    }
    set
}

/// A bound candidate is found, and a non-candidate is not.
#[test]
fn a_bound_candidate_is_found_and_an_unbound_one_is_not() {
    let scope = shard_scope();
    let set = set_with(&[0xAA, 0xBB], scope);

    assert_eq!(
        set.candidates_for(&scope),
        vec![candidate(0xAA), candidate(0xBB)]
    );
    assert!(set.contains(&scope, &candidate(0xAA)));
    assert!(!set.contains(&scope, &candidate(0xCC)));
}

/// The same candidate bound to one scope is not a candidate for another.
#[test]
fn candidacy_is_scoped() {
    let shard = shard_scope();
    let domain = ScopeId::new(ScopeKind::DOMAIN, [0x22; 32]);
    let set = set_with(&[0xAA], shard);

    assert!(set.contains(&shard, &candidate(0xAA)));
    assert!(!set.contains(&domain, &candidate(0xAA)));
    assert!(set.candidates_for(&domain).is_empty());
}

/// A candidate cannot bind twice to one scope.
#[test]
fn a_duplicate_binding_is_refused() {
    let scope = shard_scope();
    let mut set = set_with(&[0xAA], scope);

    let err = set
        .bind(record(0xAA, scope, 999))
        .expect_err("a second binding for the same candidate is refused");
    assert_eq!(err, CandidacyError::DuplicateCandidate);
}

/// The zero work proof is what an unset field encodes, so it is refused.
#[test]
fn the_zero_work_proof_is_refused() {
    let scope = shard_scope();
    let mut set = CandidateSet::new();
    let unset = CandidateRecord::new(candidate(0xAA), scope, 100, [0u8; 32], [0xAA; 64]);

    assert_eq!(
        set.bind(unset).expect_err("the zero digest is refused"),
        CandidacyError::EmptyWorkProof
    );
}

/// A reserved scope kind is a kind nobody specified, so nothing binds to it.
///
/// The reserved range starts at `0x0005`, because RFC-0985 §C10 allocated
/// `0x0004` as `ScopeKind::IDENTITY`. An earlier version of this test used
/// `0x0004` and would now be asserting that an agreed canonical kind is refused.
#[test]
fn a_reserved_scope_kind_is_refused() {
    let reserved = ScopeId::new(ScopeKind(0x0005), [0x33; 32]);
    let mut set = CandidateSet::new();

    assert_eq!(
        set.bind(record(0xAA, reserved, 100))
            .expect_err("a reserved kind is refused"),
        CandidacyError::ReservedScopeKind { kind: 0x0005 }
    );
}

/// An identity scope is canonical and agreed, so it binds without registration.
/// This is the counterpart to the test above: the two together pin which side of
/// the canonical band's edge `0x0004` falls on.
#[test]
fn an_identity_scope_kind_binds() {
    let identity = ScopeId::new(ScopeKind::IDENTITY, [0x55; 32]);
    let mut set = CandidateSet::new();

    set.bind(record(0xAA, identity, 100))
        .expect("a canonical identity scope binds without registration");
}

/// An extension kind must be registered before it is used.
#[test]
fn an_unregistered_extension_kind_is_refused() {
    let extension = ScopeId::new(ScopeKind(0x0100), [0x44; 32]);
    let mut set = CandidateSet::new();

    assert_eq!(
        set.bind(record(0xAA, extension, 100))
            .expect_err("an unregistered extension is refused"),
        CandidacyError::UnnamedExtension { kind: 0x0100 }
    );
}

/// The set's order does not depend on insertion order.
///
/// The records are built **once** and then bound in two orders. Building them
/// per-insertion would bake the insertion index into `declared_epoch`, so the
/// two sets would hold different records and the assertion would fail while
/// measuring nothing about ordering.
#[test]
fn the_set_order_is_independent_of_insertion() {
    let scope = shard_scope();
    let records = vec![
        record(0xAA, scope, 100),
        record(0xBB, scope, 101),
        record(0xCC, scope, 102),
    ];

    let mut forward = CandidateSet::new();
    for r in &records {
        forward.bind(r.clone()).expect("a well-formed record binds");
    }

    let mut backward = CandidateSet::new();
    for r in records.iter().rev() {
        backward
            .bind(r.clone())
            .expect("a well-formed record binds");
    }

    assert_eq!(forward.records(), backward.records());
    assert_eq!(
        forward.candidates_for(&scope),
        backward.candidates_for(&scope)
    );
    assert_eq!(
        forward.candidates_for(&scope),
        vec![candidate(0xAA), candidate(0xBB), candidate(0xCC)],
        "the set is ordered by candidate id, not by who declared first"
    );
}

/// A root authority designates a bound candidate.
#[test]
fn a_root_authority_designates_a_bound_candidate() {
    let scope = shard_scope();
    let set = set_with(&[0xAA, 0xBB], scope);
    let authority = RootAuthority::acknowledge_test_environment();

    let tally = designate_unilaterally(&authority, &scope, candidate(0xBB), 500, &set)
        .expect("a bound candidate is designated");

    assert_eq!(tally.winner, candidate(0xBB));
    assert_eq!(tally.election_epoch, 500);
    assert_eq!(
        tally.closed_epoch, 500,
        "a designation closes when it is made"
    );
}

/// The invariant: a root authority may choose among candidates, not invent one.
#[test]
fn a_root_authority_cannot_designate_a_non_candidate() {
    let scope = shard_scope();
    let set = set_with(&[0xAA], scope);
    let authority = RootAuthority::acknowledge_test_environment();

    let err = designate_unilaterally(&authority, &scope, candidate(0xCC), 500, &set)
        .expect_err("a non-candidate cannot be designated");
    assert_eq!(err, RootAuthorityError::NotACandidate);
}

/// An empty scope has nobody to designate.
#[test]
fn a_root_authority_cannot_designate_into_an_empty_scope() {
    let scope = shard_scope();
    let set = CandidateSet::new();
    let authority = RootAuthority::acknowledge_test_environment();

    let err = designate_unilaterally(&authority, &scope, candidate(0xAA), 500, &set)
        .expect_err("an empty scope has no candidate");
    assert_eq!(err, RootAuthorityError::NoCandidates);
}

/// A root tally is distinguishable from a voted one.
#[test]
fn a_root_tally_claims_no_votes() {
    let scope = shard_scope();
    let set = set_with(&[0xAA], scope);
    let authority = RootAuthority::acknowledge_test_environment();

    let tally = designate_unilaterally(&authority, &scope, candidate(0xAA), 500, &set)
        .expect("a bound candidate is designated");

    assert!(tally.ballots.is_empty(), "nothing voted");
    assert_eq!(tally.votes_received, 0);
    assert_eq!(tally.votes_total, 0);
    assert_eq!(
        tally.governance_model, ROOT_AUTHORITY_MODEL,
        "a root tally must not carry a canonical governance-model discriminant"
    );
    assert!(
        tally.governance_model > 0x0005,
        "the discriminant must sit outside the canonical model range"
    );
}

/// The signing preimage covers every field, so a declaration cannot be
/// replayed into another scope, epoch or work proof.
#[test]
fn the_signing_preimage_covers_every_field() {
    let scope = shard_scope();
    let base = record(0xAA, scope, 100);

    let other_scope = record(0xAA, ScopeId::new(ScopeKind::SHARD, [0x99; 32]), 100);
    let other_epoch = record(0xAA, scope, 101);
    let other_proof = CandidateRecord::new(candidate(0xAA), scope, 100, proof(0xEE), [0xAA; 64]);

    let preimage = base.signing_preimage();
    assert_ne!(preimage, other_scope.signing_preimage());
    assert_ne!(preimage, other_epoch.signing_preimage());
    assert_ne!(preimage, other_proof.signing_preimage());
    assert!(preimage.starts_with(b"cipherocto/candidacy/v1"));
}
