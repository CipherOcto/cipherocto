//! The scope discriminator — [`ScopeKind`] and [`ScopeId`].
//!
//! # Why this crate exists
//!
//! A scope is the unit that **two independent substrates are keyed by**: the
//! clock registry keys its monotonicity fence by `(clock, scope)`, and the
//! election substrate keys candidacies, tallies and seat bindings by scope. It
//! is neither a clock concern nor an election concern, so it cannot live in
//! either without the other one depending on a crate it should not depend on.
//!
//! It used to live in `octo-coordinator-types::candidacy`. It moved here because
//! the clock had to move out of that crate (see `octo-time`), and a clock that
//! needs a scope cannot depend on a crate that needs the clock. The rule applied
//! is the one the tree follows everywhere: **when two crates could own a concept,
//! the lower one owns it.**
//!
//! # Layer discipline
//!
//! Layer B: two value types and one deterministic derivation. No I/O, no
//! storage, no clock, no business logic. Depends only on Layer A primitives
//! (`borsh` canonical encoding, `blake3`).
//!
//! # Extension over enumeration
//!
//! [`ScopeKind`] is a `u16` newtype rather than a closed enum, per CLAUDE.md
//! §Extension over enumeration: the canonical kinds are named constants and
//! `0x0100..=0xFFFF` is the RFC-allocated extension namespace, so a new scope
//! kind is an allocation rather than a central edit.

/// Scope kind discriminator. A `u16` newtype rather than a closed enum, per the
/// extension-over-enumeration discipline: the canonical kinds are named
/// constants and `0x0100..=0xFFFF` is the RFC-allocated extension namespace, so
/// a new scope kind is an allocation rather than a central edit.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
)]
pub struct ScopeKind(pub u16);

impl ScopeKind {
    /// A mission overlay's coordinator scope.
    pub const MISSION: ScopeKind = ScopeKind(0x0001);
    /// A physical broadcast domain's coordinator scope.
    pub const DOMAIN: ScopeKind = ScopeKind(0x0002);
    /// A replicated shard's writer scope.
    pub const SHARD: ScopeKind = ScopeKind(0x0003);
    /// An identity's scope, for a policy that maps per identity rather than
    /// per mission, domain or shard (RFC-0985 §C10).
    ///
    /// A DID identity is none of the three older kinds, so an identity-scoped
    /// mapping needed a kind of its own. It is **canonical** rather than
    /// extension-range: RFC-0984 §R4 holds that a behaviour which can refuse an
    /// agreed write must be evaluable from agreed state alone, and an
    /// extension-range kind is not agreed state. The subject is the identity's
    /// canonical hash, so two readers derive the same scope from one identity.
    pub const IDENTITY: ScopeKind = ScopeKind(0x0004);
    /// First allocated extension slot. `0x0100..=0xFFFF` is the extension
    /// namespace; a value in `0x0005..=0x00FF` is reserved.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// Whether this is one of the four canonical kinds.
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0004
    }

    /// Whether this is in the extension namespace.
    #[must_use]
    pub const fn is_extension(self) -> bool {
        self.0 >= Self::FIRST_EXTENSION
    }

    /// Whether this is in the reserved range — neither canonical nor extension.
    #[must_use]
    pub const fn is_reserved(self) -> bool {
        !self.is_canonical() && !self.is_extension()
    }
}

/// A scope: which kind of coordinator seat, and for which subject.
///
/// The subject key is opaque 32 bytes. For a shard it is a `ShardKey`, for a
/// domain a domain binding hash, for a mission a mission id — the substrate
/// does not interpret it, so a scope-specific layer keeps its own derivation.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
)]
pub struct ScopeId {
    /// Which kind of seat.
    pub kind: ScopeKind,
    /// The subject the seat is over. Opaque to the substrate.
    pub subject: [u8; 32],
}

impl ScopeId {
    /// Construct a scope.
    #[must_use]
    pub const fn new(kind: ScopeKind, subject: [u8; 32]) -> Self {
        Self { kind, subject }
    }

    /// The election identifier for this scope at an epoch.
    ///
    /// # Why this exists rather than `compute_election_id`
    ///
    /// The mission-scoped election hashes the subject alone, because RFC-0855p-b's
    /// election is mission-scoped and a mission id identifies its own scope. A
    /// role-agnostic seat has no such luxury: a mission scope and a shard scope
    /// may legitimately carry the same 32-byte subject, and hashing the subject
    /// alone gives them the **same** election id. Two seats would then share an
    /// identifier, and a tally persisted under it could not be attributed to the
    /// seat it was elected for.
    ///
    /// So the kind is covered here, and it is covered in the same position as
    /// `CandidateRecord::signing_preimage` covers it — the two derivations agree
    /// on whether a scope kind is part of what identifies a scope.
    ///
    /// The preimage is domain-separated from `compute_election_id`, so a
    /// mission-scoped id produced by this function cannot collide with one
    /// produced by the RFC-0855p-b path for the same subject and epoch.
    #[must_use]
    pub fn election_id(&self, election_epoch: u64, nonce: u8) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"cipherocto/scoped-election-id/v1");
        hasher.update(&self.kind.0.to_be_bytes());
        hasher.update(&self.subject);
        hasher.update(&election_epoch.to_be_bytes());
        hasher.update(&[nonce]);
        *hasher.finalize().as_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canonical_kind_is_neither_extension_nor_reserved() {
        assert!(ScopeKind::MISSION.is_canonical());
        assert!(!ScopeKind::MISSION.is_extension());
        assert!(!ScopeKind::MISSION.is_reserved());
    }

    /// RFC-0985 §C10 allocates `IDENTITY` in the canonical band, so the band's
    /// upper bound moved from `0x0003` to `0x0004`. The reserved range starts
    /// where it says it does; a reader that still believed `0x0004` was reserved
    /// would treat an identity scope as neither agreed nor extensible.
    #[test]
    fn identity_is_canonical_and_the_reserved_range_starts_at_0x0005() {
        assert_eq!(ScopeKind::IDENTITY.0, 0x0004);
        assert!(ScopeKind::IDENTITY.is_canonical());
        assert!(!ScopeKind::IDENTITY.is_extension());
        assert!(!ScopeKind::IDENTITY.is_reserved());

        // The boundary is exact on both sides.
        assert!(!ScopeKind(0x0005).is_canonical());
        assert!(ScopeKind(0x0005).is_reserved());
        assert!(!ScopeKind(0x00FF).is_canonical());
        assert!(ScopeKind(0x00FF).is_reserved());
        assert!(ScopeKind(0x0100).is_extension());
    }

    /// An identity scope and a shard scope over the same 32 bytes are different
    /// seats. `election_id` covers the kind, so the allocation cannot collapse
    /// an identity scope onto an existing one.
    #[test]
    fn an_identity_scope_does_not_collide_with_an_older_kind() {
        let identity = ScopeId::new(ScopeKind::IDENTITY, [0xAB; 32]);
        let shard = ScopeId::new(ScopeKind::SHARD, [0xAB; 32]);
        let mission = ScopeId::new(ScopeKind::MISSION, [0xAB; 32]);
        assert_ne!(identity.election_id(1, 0), shard.election_id(1, 0));
        assert_ne!(identity.election_id(1, 0), mission.election_id(1, 0));
    }

    #[test]
    fn a_reserved_kind_is_neither_canonical_nor_extension() {
        let reserved = ScopeKind(0x0005);
        assert!(!reserved.is_canonical());
        assert!(!reserved.is_extension());
        assert!(reserved.is_reserved());
    }

    #[test]
    fn an_extension_kind_is_not_reserved() {
        let extension = ScopeKind(0x0100);
        assert!(!extension.is_canonical());
        assert!(extension.is_extension());
        assert!(!extension.is_reserved());
    }

    /// The reason `election_id` covers the kind: a mission scope and a shard
    /// scope over the same subject are different seats and must not share an
    /// identifier.
    #[test]
    fn two_kinds_over_one_subject_yield_different_election_ids() {
        let mission = ScopeId::new(ScopeKind::MISSION, [0xAB; 32]);
        let shard = ScopeId::new(ScopeKind::SHARD, [0xAB; 32]);
        assert_ne!(mission.election_id(1, 0), shard.election_id(1, 0));
    }

    /// The kind is covered in the same position as the epoch and the nonce, so
    /// no two distinct inputs can produce one id by sliding a byte across a
    /// field boundary.
    #[test]
    fn the_election_id_covers_epoch_and_nonce() {
        let scope = ScopeId::new(ScopeKind::DOMAIN, [0x01; 32]);
        assert_ne!(scope.election_id(1, 0), scope.election_id(2, 0));
        assert_ne!(scope.election_id(1, 0), scope.election_id(1, 1));
    }

    #[test]
    fn a_scope_round_trips_through_borsh() {
        let scope = ScopeId::new(ScopeKind::SHARD, [0x5A; 32]);
        let bytes = borsh::to_vec(&scope).expect("serialize");
        let back: ScopeId = borsh::from_slice(&bytes).expect("deserialize");
        assert_eq!(scope, back);
    }
}
