//! The nullifier as a labelled derivation whose **scope is a parameter**.
//!
//! # Why the scope is not decided here
//!
//! The global-proposer analysis found that the epoch's required scope is
//! downstream of the nullifier's scope, and that the nullifier's scope was
//! unchosen. The clock study had asserted that nullifier scoping is
//! "network-wide"; that assertion holds only if a nullifier is network-scoped.
//!
//! The requirement is narrower and is the one that matters: **the epoch must be
//! agreed by every relay that can accept the credential the nullifier belongs
//! to.** Which relays those are is decided by the credential's scope.
//!
//! So this module does not choose. A nullifier is derived over a
//! [`ScopeId`] — the same open, extension-friendly identity that selects a
//! clock and a governance policy — and a caller picks:
//!
//! - [`ScopeKind::DOMAIN`](octo_scope::ScopeKind::DOMAIN) — the epoch
//!   only has to be agreed inside one domain. `OnionDomain` already scopes
//!   anonymity and is already the unit of governance policy, so this is the
//!   smallest design that satisfies all four ORR uses.
//! - a `NETWORK` kind in the extension namespace — the epoch must be agreed
//!   network-wide, which is what a global proposer would exist to provide.
//!
//! Both are reachable; neither is hardcoded. Choosing between them is a
//! governance decision about what a rate window means.
//!
//! # What the freedom costs
//!
//! **A nullifier's scope and its epoch's scope must match**, or the epoch fence
//! protects nothing: a credential spent under a domain-scoped epoch is not
//! scoped to that domain, and a relay in another domain cannot recognise it as
//! spent. [`nullifier_checked`] refuses that pairing rather than deriving a
//! value that looks fine and is not.
//!
//! # This is a function, not a primitive
//!
//! A nullifier is a labelled BLAKE3 derivation over a per-token secret, scoped
//! by epoch — exactly the shape `replay_key`, `message_id` and `hop_route_id`
//! already use. It is **not** a Layer A RFC-frozen addition. The primitive that
//! is genuinely missing for anonymous credentials is the blind signature, and
//! that is a separate concern from this derivation.
//!
//! # What epoch to derive under
//!
//! An [`EpochReading`](octo_time::clock::EpochReading) may carry real-time bounds,
//! so the caller picks a concrete epoch within the reading's window and derives
//! under that. The choice is the caller's because the right answer depends on
//! the use: a rate window wants the epoch the credential is presented in, while
//! a shelf-life check wants the epoch the capture happened in.
//!
//! # Layer discipline
//!
//! Layer B: a pure derivation. No I/O, no storage, no clock.

use octo_scope::ScopeId;

/// Domain-separation label for the nullifier derivation.
pub const NULLIFIER_LABEL: &[u8] = b"cipherocto/nullifier/v1";

/// Why a nullifier derivation was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NullifierError {
    /// The nullifier's scope and the epoch's scope differ.
    ///
    /// A nullifier derived under one scope and spent against an epoch from
    /// another is not scoped to either: the relay checking it cannot agree with
    /// the relay that issued the epoch, so the spend is unrecognisable. Refused
    /// rather than derived, because the result would look valid and is not.
    #[error("nullifier scope {nullifier_scope:?} does not match epoch scope {epoch_scope:?}")]
    ScopeMismatch {
        /// The scope the nullifier is derived under.
        nullifier_scope: ScopeId,
        /// The scope the epoch came from.
        epoch_scope: ScopeId,
    },
    /// Epoch zero is not an epoch.
    ///
    /// Zero is what an unset field encodes, so accepting it would let an
    /// uninitialised epoch produce a nullifier that is indistinguishable from a
    /// real one. The same reasoning [`crate::binding::SeatBinding`] gives for
    /// refusing a zero-epoch binding.
    #[error("epoch zero is not an epoch: it is what an unset field encodes")]
    ZeroEpoch,
}

/// Derive a nullifier under `scope` at `epoch` for one token secret.
///
/// `token_secret` is per-token and per-credential: two credentials never
/// collide, and the same credential in two epochs yields two unlinkable
/// values — which is what makes a capture expire rather than merely become
/// expensive.
///
/// The derivation covers the scope's **kind** as well as its subject, so a
/// domain scope and a network scope over the same 32-byte subject cannot
/// produce the same nullifier.
///
/// # No validation
///
/// This is the raw derivation. It does not check that `epoch` came from the
/// same scope, and it does not refuse epoch zero — use [`nullifier_checked`]
/// when the epoch's provenance is known and should be enforced.
#[must_use]
pub fn nullifier(scope: &ScopeId, epoch: u64, token_secret: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(NULLIFIER_LABEL);
    hasher.update(&scope.kind.0.to_be_bytes());
    hasher.update(&scope.subject);
    hasher.update(&epoch.to_be_bytes());
    hasher.update(token_secret);
    *hasher.finalize().as_bytes()
}

/// Derive a nullifier, refusing a scope mismatch and a zero epoch.
///
/// The checked form of [`nullifier`], for a caller that knows which scope the
/// epoch came from — which is every caller that obtained the epoch from
/// [`ClockRegistry::now`](octo_time::clock::ClockRegistry::now), because that call
/// takes a scope.
///
/// # Errors
/// [`NullifierError::ScopeMismatch`] when the two scopes differ, and
/// [`NullifierError::ZeroEpoch`] when `epoch` is zero.
pub fn nullifier_checked(
    nullifier_scope: &ScopeId,
    epoch_scope: &ScopeId,
    epoch: u64,
    token_secret: &[u8; 32],
) -> Result<[u8; 32], NullifierError> {
    if nullifier_scope != epoch_scope {
        return Err(NullifierError::ScopeMismatch {
            nullifier_scope: *nullifier_scope,
            epoch_scope: *epoch_scope,
        });
    }
    if octo_time::epoch::is_reserved_epoch(epoch) {
        return Err(NullifierError::ZeroEpoch);
    }
    Ok(nullifier(nullifier_scope, epoch, token_secret))
}
