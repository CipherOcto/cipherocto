//! `HolderRegistry` trait (RFC-0957-A1 §Algorithms, as amended by RFC-0977).
//!
//! Abstract catalog with 8 methods. Reference impl: `StoolapHolderRegistry`.
//!
//! | Method                                  | Answers                                          |
//! | --------------------------------------- | ------------------------------------------------ |
//! | `lookup(cap_root_hash)`                 | the holder record for a capability                |
//! | `lookup_by_ask(ask_id, kind)`           | the holder record for an ask and a kind           |
//! | `lookup_active(cap_root_hash, clock)`   | the holder record, if it is neither revoked nor expired |
//! | `insert(record)`                        | write one holder record                           |
//! | `insert_dual(bearer, capability)`       | write two holder records in one transaction      |
//! | `revoke(record)`                        | write one signed revocation event                 |
//! | `is_revoked(cap_root_hash)`             | whether a revocation event exists                |
//! | `revocation_event(cap_root_hash)`       | the revocation event, and what it can be attributed to |
//!
//! # What RFC-0977 changed here
//!
//! - **`revoke` takes a signed record**, and the authority check is a
//!   precondition of the write (RFC-0957-A2 Rule R8). The overload that took
//!   only a key and a clock is gone: it could not carry the authority, and a
//!   revoke any caller may invoke is not an authority.
//! - **A revocation is a row, not a field.** The holder record carries no
//!   revocation state, and `is_revoked` answers from the `revocation_events`
//!   row.
//! - **The attribution is separate from the revocation.** `revocation_event`
//!   returns what the peer can say about the row: a row whose signature does
//!   not verify is **unattributed**, and the revocation still stands
//!   (RFC-0977 Rule F5).
//! - **`sync_peers` is gone.** The registry's rows travel over the row
//!   channel (RFC-0862), not over a gossip fan-out, and a stub that returned
//!   `Ok(())` claimed a propagation that did not happen.
//! - **`serialize_for_gossip` and `apply_gossip_record` are gone.** A plain
//!   holder record from a peer carries neither a signature nor an authority,
//!   and the channel that carried them is the one that is retired.

use thiserror::Error;

use crate::holder_kind::HolderKind;
use crate::holder_record::HolderRecord;
use crate::revocation::{RevocationAttribution, RevocationEventId};
use octo_protocol::revocation::RevocationRecord;
use octo_protocol::staleness::Staleness;
use octo_time::wall::WallClock;

/// Registry errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    /// PK collision on `insert`.
    #[error("holder record already exists (cap_root_hash PK collision)")]
    AlreadyExists,
    /// `(ask_id, kind)` UNIQUE collision.
    #[error("holder record with (ask_id, kind) already exists")]
    DuplicateAskBinding,
    /// Underlying storage failure.
    #[error("storage error: {0}")]
    Storage(String),
    /// Record not found.
    #[error("holder record not found for cap_root_hash")]
    NotFound,
    /// Clock was not provided where required.
    #[error("clock required but not provided")]
    ClockRequired,
    /// The revocation record does not check out: the signature does not
    /// verify, or the record names an identity its key does not derive.
    #[error("the revocation record does not check out: {0}")]
    RevocationInvalid(String),
    /// The revoker is not authorized to revoke this capability, and no row
    /// was written (RFC-0957-A2 Rule R4).
    #[error("the revoker is not authorized to revoke this capability: {0}")]
    AuthorityNotEstablished(String),
    /// A **second, different** revocation for a capability that already holds
    /// one. The first row stands; this one is refused.
    ///
    /// RFC-0977's Rule F2.1 calls a colliding second revoke "a **violation**
    /// rather than a no-op", and RFC-0978's Rule R9 requires **key conflict**
    /// among the distinguishable causes the error surface MUST carry. Returning
    /// `Ok(())` here would report a violation as a success, so it is a variant
    /// of its own rather than a `Storage` string a caller has to parse.
    ///
    /// This is NOT the idempotent case: re-applying the **same** record writes
    /// byte-identical bytes and is a no-op (Rule R11). The two are told apart
    /// by comparing the existing row's `event_id` with the one being written.
    #[error("a different revocation already exists for this capability: {0}")]
    RevocationKeyConflict(String),
}

/// An answer from [`HolderRegistry::lookup_active`]: the record, **and how much
/// of the writer's log this node has applied**.
///
/// The two travel together because an answer without the second half is a claim
/// this node cannot support. A node that has fallen behind the writer can hold a
/// capability the writer has since revoked, and RFC-0977's Rule F7 says such a
/// node MUST NOT answer as authoritative — it refuses, or it marks the answer
/// stale. This type is the mark: the verdict rides on the answer, so no caller
/// can receive a record without also receiving the statement about how it was
/// reached.
///
/// A caller that needs authority acts only when
/// [`LookupAnswer::is_authoritative`] holds. A caller that merely needs the
/// record can still see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupAnswer {
    /// The holder record, if one exists and is neither revoked nor expired.
    pub record: Option<HolderRecord>,
    /// How much of the writer's log this node has applied.
    pub staleness: Staleness,
    /// Whether a revocation event row exists for this capability.
    ///
    /// **A revocation is not an absence.** Without this field a revoked
    /// capability answered the same shape as a capability that was never
    /// minted, so a caller could not tell "this was revoked" from "there is no
    /// such capability" — which is RFC-0957-A2's R19 requirement that a peer
    /// MUST NOT serve a revocation as though it were ordinary.
    ///
    /// The field carries **presence only**, exactly as
    /// [`HolderRegistry::is_revoked`] answers: no signature is verified on the
    /// read path, so this costs one row lookup the read already performed.
    /// *Who* revoked is a separate question with a separate caller — see
    /// [`HolderRegistry::revocation_event`] — and an unattributed row is
    /// reported to the operator rather than served.
    pub revoked: bool,
}

impl LookupAnswer {
    /// An answer this node can stand behind.
    #[must_use]
    pub const fn authoritative(record: Option<HolderRecord>) -> Self {
        Self {
            record,
            staleness: Staleness::Authoritative,
            revoked: false,
        }
    }

    /// An answer carrying a verdict.
    #[must_use]
    pub const fn with(record: Option<HolderRecord>, staleness: Staleness) -> Self {
        Self {
            record,
            staleness,
            revoked: false,
        }
    }

    /// An answer for a capability that **is revoked**: no record, and the
    /// revocation stated rather than left to look like an absence.
    #[must_use]
    pub const fn revoked(staleness: Staleness) -> Self {
        Self {
            record: None,
            staleness,
            revoked: true,
        }
    }

    /// Whether a revocation event row exists for this capability.
    #[must_use]
    pub const fn is_revoked(&self) -> bool {
        self.revoked
    }

    /// Whether a caller that needs authority may act on this answer.
    #[must_use]
    pub const fn is_authoritative(&self) -> bool {
        self.staleness.is_authoritative()
    }

    /// The record, **only** if this node may speak for the writer.
    ///
    /// This is the safe read: it returns `None` both when there is no record and
    /// when the answer is not authoritative, so a caller that uses it cannot
    /// serve a capability this node is not entitled to vouch for.
    #[must_use]
    pub fn authoritative_record(self) -> Option<HolderRecord> {
        if self.is_authoritative() {
            self.record
        } else {
            None
        }
    }
}

/// Per RFC-0957-A1 §Algorithms. Authoritative trait.
pub trait HolderRegistry: Send + Sync {
    /// Look up a record by `cap_root_hash` PK.
    fn lookup(&self, cap_root_hash: &[u8; 32]) -> Result<Option<HolderRecord>, RegistryError>;

    /// Look up a record by `(ask_id, kind)`. UNIQUE constraint guarantees ≤ 1 row.
    fn lookup_by_ask(
        &self,
        ask_id: &[u8; 32],
        kind: HolderKind,
    ) -> Result<Option<HolderRecord>, RegistryError>;

    /// Look up a record, verify it is currently ACTIVE (not revoked, not
    /// expired), **and say how much of the writer's log this node has applied**.
    ///
    /// `record` is `None` if the record is missing OR revoked OR expired.
    ///
    /// **The revocation is answered from the event row**, not from the
    /// holder record: the record carries no revocation state, so an
    /// implementation answers this from `is_revoked`.
    ///
    /// **The verdict is part of the answer** (RFC-0977's Rule F7, mission
    /// `0977c`). An implementation that replicates nothing answers
    /// [`Staleness::Authoritative`] — there is no writer it could be behind — and
    /// an implementation that replicates asks a
    /// [`FreshnessSource`](octo_protocol::staleness::FreshnessSource) for the
    /// verdict. The verdict never denies an answer; it tells the caller whether
    /// this node may speak for the writer.
    fn lookup_active(
        &self,
        cap_root_hash: &[u8; 32],
        clock: &dyn WallClock,
    ) -> Result<LookupAnswer, RegistryError>;

    /// Insert a new record. Fails with `RegistryError::AlreadyExists` on PK collision.
    fn insert(&self, record: HolderRecord) -> Result<(), RegistryError>;

    /// Atomic dual-record insert (RFC-0969 §Phase 2 atomicity invariant).
    /// Inserts both records in a single Stoolap transaction; either both
    /// persist (on commit) or neither does (on rollback).
    ///
    /// Default impl falls back to non-atomic `insert` calls — implementations
    /// that can open a Stoolap transaction SHOULD override with the atomic
    /// path (see `StoolapHolderRegistry::insert_dual`).
    fn insert_dual(
        &self,
        bearer: HolderRecord,
        capability: HolderRecord,
    ) -> Result<(), RegistryError> {
        self.insert(bearer)?;
        self.insert(capability)
    }

    /// Revoke a capability by writing a **revocation event row**.
    ///
    /// The record is **signed**, and the authority check is a **precondition
    /// of the write**: a revoke whose revoker is not authorized writes no row
    /// and leaves the capability active (RFC-0957-A2 Rule R8, RFC-0977
    /// Amendment 2).
    ///
    /// The write is idempotent **for the same record**: the event's primary
    /// key is the content address of the record's unsigned bytes, so the same
    /// revocation written twice is one row and the second write is a no-op
    /// (Rule R11).
    ///
    /// It is **not** idempotent across different records. A capability holds at
    /// most one revocation row, so a **second, different** revocation for a
    /// capability that already has one is refused as a key conflict rather
    /// than reported as a success — RFC-0977's Rule F2.1 calls it "a
    /// **violation** rather than a no-op", and RFC-0978's Rule R9 requires key
    /// conflict among the distinguishable causes. The first row stands.
    ///
    /// # Errors
    /// Returns `RegistryError::RevocationInvalid` when the record does not
    /// check out, and `RegistryError::AuthorityNotEstablished` when the
    /// revoker is not authorized. Neither writes a row.
    ///
    /// Returns `RegistryError::RevocationKeyConflict` when a **different**
    /// revocation already holds this capability. The existing row is
    /// unchanged and no row is written.
    fn revoke(&self, record: &RevocationRecord) -> Result<(), RegistryError>;

    /// Whether a revocation event exists for this capability.
    ///
    /// The read predicate, in one line: a capability is revoked **iff** a
    /// revocation event row exists for it (RFC-0977 §Algorithms).
    fn is_revoked(&self, cap_root_hash: &[u8; 32]) -> Result<bool, RegistryError>;

    /// The revocation event for a capability, if the registry holds one.
    ///
    /// The row is returned with **what the peer can say about it**: the
    /// attribution. A row whose signature does not verify is returned as
    /// **unattributed** — the revocation stands, and the revoker is not named
    /// (RFC-0977 Rule F5).
    fn revocation_event(
        &self,
        cap_root_hash: &[u8; 32],
    ) -> Result<Option<(RevocationEventId, RevocationAttribution)>, RegistryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_error_display_does_not_leak_pii() {
        // Error variants must NOT include raw credential material.
        let e = RegistryError::Storage("connection reset".into());
        assert!(!format!("{e}").contains("cap_root_hash"));
    }
}
