//! Candidacy — a node binds itself as a candidate for a scope.
//!
//! An election needs a candidate set before it can run, and nothing in the
//! substrate produced one: `elect_coordinator` takes ballots and stakes as
//! caller-supplied slices, so the set of nodes that *may* win was whatever the
//! caller happened to pass. This module supplies the missing front door.
//!
//! # The operator's work is bound, not judged
//!
//! A candidate declares itself by presenting a **work proof** — a digest of
//! whatever the operator did to qualify. This module does not decide what counts
//! as work: that is scope-specific, and a mission election's notion of work is
//! not a writer election's. The substrate records the digest so a later
//! verifier can re-derive it, and a scope-specific rule decides whether it
//! qualifies.
//!
//! # Layer discipline
//!
//! Layer B: pure types plus deterministic filtering. No I/O, no storage, no
//! clock. Persistence is each scope's own decision, per the crate's layer rule.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::state::CoordinatorId;

/// Scope kind discriminator. A `u16` newtype rather than a closed enum, per the
/// extension-over-enumeration discipline: the canonical kinds are named
/// constants and `0x0100..=0xFFFF` is the RFC-allocated extension namespace, so
/// a new scope kind is an allocation rather than a central edit.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
)]
pub struct ScopeKind(pub u16);

impl ScopeKind {
    /// A mission overlay's coordinator scope.
    pub const MISSION: ScopeKind = ScopeKind(0x0001);
    /// A physical broadcast domain's coordinator scope.
    pub const DOMAIN: ScopeKind = ScopeKind(0x0002);
    /// A replicated shard's writer scope.
    pub const SHARD: ScopeKind = ScopeKind(0x0003);
    /// First allocated extension slot. `0x0100..=0xFFFF` is the extension
    /// namespace; a value in `0x0004..=0x00FF` is reserved.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// Whether this is one of the three canonical kinds.
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0003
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
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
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
    /// [`crate::election::compute_election_id`] hashes the subject alone, because
    /// RFC-0855p-b's election is mission-scoped and a mission id identifies its
    /// own scope. A role-agnostic seat has no such luxury: a mission scope and a
    /// shard scope may legitimately carry the same 32-byte subject, and hashing
    /// the subject alone gives them the **same** election id. Two seats would
    /// then share an identifier, and a tally persisted under it could not be
    /// attributed to the seat it was elected for.
    ///
    /// So the kind is covered here, and it is covered in the same position as
    /// [`CandidateRecord::signing_preimage`] covers it — the two derivations
    /// agree on whether a scope kind is part of what identifies a scope.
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

/// Why a candidacy was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CandidacyError {
    /// The scope kind is in the reserved range — neither a canonical kind nor
    /// an allocated extension. A reserved kind is a kind nobody has specified,
    /// so a candidate cannot bind to one.
    #[error("scope kind 0x{kind:04x} is reserved: neither canonical nor an allocated extension")]
    ReservedScopeKind {
        /// The rejected kind discriminant.
        kind: u16,
    },
    /// The scope kind is in the extension namespace but the caller did not name
    /// an extension. An extension is registered, not guessed.
    #[error("scope kind 0x{kind:04x} is an extension and must be named by its registrant")]
    UnnamedExtension {
        /// The rejected kind discriminant.
        kind: u16,
    },
    /// Two records name the same candidate for the same scope. A candidate set
    /// with a duplicate cannot answer "who is this candidate" unambiguously.
    #[error("candidate is already bound to this scope")]
    DuplicateCandidate,
    /// A record's work proof is the zero digest. The zero digest is what an
    /// unset field serializes as, so accepting it would let an undeclared
    /// candidate in.
    #[error("work proof is the zero digest, which is what an unset field encodes")]
    EmptyWorkProof,
}

/// One node's declaration that it is a candidate for one scope.
///
/// Derives Borsh only, matching `ElectionBallot`: the 64-byte signature exceeds
/// serde's const-generic array limit.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct CandidateRecord {
    /// The candidate's coordinator id — a 32-byte Ed25519 public key.
    pub candidate: CoordinatorId,
    /// The scope the candidate is binding to.
    pub scope: ScopeId,
    /// Epoch the declaration was made.
    pub declared_epoch: u64,
    /// Digest of the work the operator did to qualify. Opaque to the substrate;
    /// a scope-specific rule decides whether it qualifies.
    pub work_proof: [u8; 32],
    /// 64-byte signature over the declaration. Verification is the consumer's
    /// obligation, as it is for `ElectionBallot`.
    pub signature: [u8; 64],
}

impl CandidateRecord {
    /// Construct a declaration.
    #[must_use]
    pub const fn new(
        candidate: CoordinatorId,
        scope: ScopeId,
        declared_epoch: u64,
        work_proof: [u8; 32],
        signature: [u8; 64],
    ) -> Self {
        Self {
            candidate,
            scope,
            declared_epoch,
            work_proof,
            signature,
        }
    }

    /// The bytes a signature over this declaration covers.
    ///
    /// Domain-separated, and covers every field, so a declaration cannot be
    /// replayed into another scope, another epoch, or with another work proof.
    #[must_use]
    pub fn signing_preimage(&self) -> Vec<u8> {
        let mut preimage = Vec::with_capacity(8 + 2 + 32 + 32 + 8 + 32);
        preimage.extend_from_slice(b"cipherocto/candidacy/v1");
        preimage.extend_from_slice(&self.scope.kind.0.to_be_bytes());
        preimage.extend_from_slice(&self.scope.subject);
        preimage.extend_from_slice(&self.candidate);
        preimage.extend_from_slice(&self.declared_epoch.to_be_bytes());
        preimage.extend_from_slice(&self.work_proof);
        preimage
    }
}

/// The candidate set for one scope.
///
/// Ordered by `(candidate, declared_epoch)` so iteration is deterministic
/// across replicas — a set whose order depends on insertion is a set whose
/// winner can depend on insertion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidateSet {
    records: Vec<CandidateRecord>,
}

impl CandidateSet {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind a candidate.
    ///
    /// # Errors
    /// - [`CandidacyError::ReservedScopeKind`] when the scope kind is reserved.
    /// - [`CandidacyError::UnnamedExtension`] when the scope kind is an
    ///   extension, which a caller must register before using.
    /// - [`CandidacyError::EmptyWorkProof`] when the work proof is the zero
    ///   digest.
    /// - [`CandidacyError::DuplicateCandidate`] when this candidate is already
    ///   bound to this scope.
    pub fn bind(&mut self, record: CandidateRecord) -> Result<(), CandidacyError> {
        if record.scope.kind.is_reserved() {
            return Err(CandidacyError::ReservedScopeKind {
                kind: record.scope.kind.0,
            });
        }
        if record.scope.kind.is_extension() {
            return Err(CandidacyError::UnnamedExtension {
                kind: record.scope.kind.0,
            });
        }
        if record.work_proof == [0u8; 32] {
            return Err(CandidacyError::EmptyWorkProof);
        }
        if self
            .records
            .iter()
            .any(|r| r.candidate == record.candidate && r.scope == record.scope)
        {
            return Err(CandidacyError::DuplicateCandidate);
        }
        self.records.push(record);
        self.records.sort_by(|a, b| {
            a.candidate
                .cmp(&b.candidate)
                .then(a.declared_epoch.cmp(&b.declared_epoch))
        });
        Ok(())
    }

    /// Every record, in deterministic order.
    #[must_use]
    pub fn records(&self) -> &[CandidateRecord] {
        &self.records
    }

    /// The candidate ids for one scope, in deterministic order.
    #[must_use]
    pub fn candidates_for(&self, scope: &ScopeId) -> Vec<CoordinatorId> {
        let mut ids: Vec<CoordinatorId> = self
            .records
            .iter()
            .filter(|r| r.scope == *scope)
            .map(|r| r.candidate)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Whether a candidate is bound to a scope.
    #[must_use]
    pub fn contains(&self, scope: &ScopeId, candidate: &CoordinatorId) -> bool {
        self.records
            .iter()
            .any(|r| r.scope == *scope && r.candidate == *candidate)
    }

    /// The number of bound records.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Whether the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}
