//! Nullifier scope is a parameter, and the checked form enforces it.
//!
//! The property under test: a nullifier is scoped by **kind** as well as
//! subject, so a domain-scoped and a network-scoped nullifier over the same
//! subject cannot collide — and the scope a nullifier is derived under must be
//! the scope its epoch came from.

use octo_coordinator_types::candidacy::{ScopeId, ScopeKind};
use octo_coordinator_types::nullifier::{nullifier, nullifier_checked, NullifierError};

fn secret(b: u8) -> [u8; 32] {
    [b; 32]
}

fn domain() -> ScopeId {
    ScopeId::new(ScopeKind::DOMAIN, [0x11; 32])
}

/// A network scope is an allocation in the extension namespace, not a central
/// edit — so a network-scoped nullifier is reachable without changing this
/// crate.
fn network() -> ScopeId {
    ScopeId::new(ScopeKind(0x0100), [0x11; 32])
}

#[test]
fn derivation_is_deterministic() {
    assert_eq!(
        nullifier(&domain(), 5, &secret(0xAA)),
        nullifier(&domain(), 5, &secret(0xAA))
    );
}

#[test]
fn the_epoch_changes_the_nullifier() {
    assert_ne!(
        nullifier(&domain(), 5, &secret(0xAA)),
        nullifier(&domain(), 6, &secret(0xAA)),
        "epoch scoping is what makes a capture expire"
    );
}

#[test]
fn the_secret_changes_the_nullifier() {
    assert_ne!(
        nullifier(&domain(), 5, &secret(0xAA)),
        nullifier(&domain(), 5, &secret(0xBB)),
        "two credentials must never collide"
    );
}

#[test]
fn the_scope_subject_changes_the_nullifier() {
    let other = ScopeId::new(ScopeKind::DOMAIN, [0x22; 32]);
    assert_ne!(
        nullifier(&domain(), 5, &secret(0xAA)),
        nullifier(&other, 5, &secret(0xAA))
    );
}

/// The scope **kind** is covered, so a domain scope and a network scope over
/// the same 32-byte subject do not produce one nullifier.
#[test]
fn the_scope_kind_changes_the_nullifier() {
    assert_ne!(
        nullifier(&domain(), 5, &secret(0xAA)),
        nullifier(&network(), 5, &secret(0xAA)),
        "a domain-scoped and a network-scoped nullifier must not collide"
    );
}

/// The freedom the parameter buys is real: both scopes are reachable today,
/// and neither is hardcoded.
#[test]
fn both_scopes_are_reachable_without_a_central_edit() {
    let d = nullifier(&domain(), 5, &secret(0xAA));
    let n = nullifier(&network(), 5, &secret(0xAA));
    assert_ne!(d, n);
    assert!(network().kind.is_extension());
}

#[test]
fn the_checked_form_accepts_a_matching_scope() {
    let scope = domain();
    assert_eq!(
        nullifier_checked(&scope, &scope, 5, &secret(0xAA)).expect("matching scopes"),
        nullifier(&scope, 5, &secret(0xAA)),
        "the checked form derives the same value"
    );
}

/// The gate that matters: a nullifier whose scope disagrees with its epoch's
/// scope is refused, because the epoch fence protects nothing otherwise.
#[test]
fn a_scope_mismatch_is_refused() {
    let err = nullifier_checked(&domain(), &network(), 5, &secret(0xAA))
        .expect_err("the scopes disagree");
    assert_eq!(
        err,
        NullifierError::ScopeMismatch {
            nullifier_scope: domain(),
            epoch_scope: network(),
        }
    );
}

/// Epoch zero is what an unset field encodes, so it is not an epoch.
#[test]
fn epoch_zero_is_refused() {
    let scope = domain();
    let err =
        nullifier_checked(&scope, &scope, 0, &secret(0xAA)).expect_err("zero is not an epoch");
    assert_eq!(err, NullifierError::ZeroEpoch);
}

/// The raw form deliberately does **not** validate — documented, and pinned so
/// a future change that adds validation to it is visible.
#[test]
fn the_raw_form_does_not_refuse_a_zero_epoch() {
    let scope = domain();
    let raw = nullifier(&scope, 0, &secret(0xAA));
    assert_ne!(raw, [0u8; 32], "the raw derivation still produces a value");
}
