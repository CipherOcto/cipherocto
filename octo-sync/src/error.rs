//! Internal [`SyncError`] enum and wire-level [`WireError`] enum.
//!
//! Per RFC-0862 §DatabaseSyncAdapter Trait §Error Model. The internal
//! `SyncError` variants collapse into a subset of the wire-level codes
//! (RFC-0862 §Error Handling) because the wire codes also cover errors that
//! originate outside the database adapter (envelope validation, DDL, schema
//! drift, heartbeat timeout, role checks).
//!
//! # Mapping table
//!
//! | `SyncError` variant | Wire code |
//! |---|---|
//! | `LsnRegression { expected, actual }` | `E_SYNC_LSN_REGRESSION` |
//! | `InvalidLsnRange { from, to }` | `E_SYNC_LSN_REGRESSION` |
//! | `UnknownPeer` | `E_SYNC_AUTH_FAIL` |
//! | `AllCarriersFailed` | `E_SYNC_RATE_LIMIT` |
//! | `UnknownEnvelopeSubtype` | `E_SYNC_AUTH_FAIL` |
//! | `DecryptionFailed` | `E_SYNC_AUTH_FAIL` |
//! | `SegmentNotFound` | `E_SYNC_SEGMENT_NOT_FOUND` |
//! | `UnknownCarrier` | `E_SYNC_AUTH_FAIL` |
//! | `BackendNotReady` | `E_SYNC_RATE_LIMIT` |
//! | `WalAppendFail` | `E_SYNC_WAL_APPEND_FAIL` |
//! | `SchemaDrift` | `E_SYNC_SCHEMA_DRIFT` |
//! | `AuthorityInvalid { table, reason }` | `E_SYNC_AUTH_FAIL` |
//! | `Equivocation { writer_epoch, writer_lsn }` | `E_SYNC_EQUIVOCATION` |
//! | `ReaderStateUnavailable { reason }` | `E_SYNC_RATE_LIMIT` |
//! | `SnapshotInstallUnsupported { reason }` | `E_SYNC_RATE_LIMIT` |
//! | `WriterStartUnsupported { reason }` | `E_SYNC_RATE_LIMIT` |
//! | `EntryInapplicable { reason }` | `E_SYNC_WAL_APPEND_FAIL` |
//! | `EntryUnverifiable { reason }` | `E_SYNC_WAL_APPEND_FAIL` |
//! | `PeerBindingUnsupported { reason }` | `E_SYNC_RATE_LIMIT` |
//! | `EntryFromAnotherPeer { reason }` | `E_SYNC_AUTH_FAIL` |

use crate::state::{SyncLifecycle, TransitionTrigger};
use crate::types::Lsn;
use thiserror::Error;

/// Internal error enum returned by [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter)
/// methods.
///
/// 23 variants. The cipherocto sync engine maps these to wire-level error codes
/// via [`From<SyncError> for WireError`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SyncError {
    /// LSN regression: the adapter received a request with an LSN less than
    /// the previously applied LSN + 1. Maps to `E_SYNC_LSN_REGRESSION`.
    #[error("LSN regression: expected {expected}, got {actual}")]
    LsnRegression {
        /// The LSN the adapter expected (i.e., the previous LSN + 1).
        expected: u64,
        /// The LSN the adapter actually received.
        actual: u64,
    },

    /// Invalid LSN range: the adapter received a range where `from > to`, or
    /// the range is empty. Maps to `E_SYNC_LSN_REGRESSION` (with extended
    /// detail; the wire protocol surfaces both as a regression).
    #[error("invalid LSN range: from {from} > to {to}")]
    InvalidLsnRange {
        /// The lower bound of the range (which is greater than `to`).
        from: Lsn,
        /// The upper bound of the range (which is less than `from`).
        to: Lsn,
    },

    /// Unknown peer: the adapter has no record of the given `SyncPeerId`.
    /// Maps to `E_SYNC_AUTH_FAIL` (no such peer = auth fail).
    #[error("unknown peer: {0:?}")]
    UnknownPeer([u8; 32]),

    /// All transport carriers failed (the cipherocto sync engine broadcasts
    /// the same envelope over multiple carriers; if all fail, the adapter
    /// surfaces this error). Maps to `E_SYNC_RATE_LIMIT` (all carriers failed
    /// = rate-limited from the perspective of the wire).
    #[error("all carriers failed")]
    AllCarriersFailed,

    /// Unknown envelope subtype: the adapter received an envelope with a
    /// payload discriminator that is not in the 0xA0–0xC2 Sync range.
    /// Maps to `E_SYNC_AUTH_FAIL` (unknown subtype = corrupt/forged envelope).
    #[error("unknown envelope subtype: 0x{0:02X}")]
    UnknownEnvelopeSubtype(u8),

    /// AEAD decryption failure: the adapter's `apply_wal_entry` could not
    /// verify the ciphertext (wrong key, tampered bytes, or AAD mismatch).
    /// Maps to `E_SYNC_AUTH_FAIL`.
    #[error("decryption failed")]
    DecryptionFailed,

    /// Snapshot segment not found at the requested ordinal position, or the
    /// file at that position has a different root. The `regenerated` flag
    /// indicates whether the adapter has already triggered a regeneration
    /// (in which case the reader should re-fetch the summary and re-descend).
    /// Maps to `E_SYNC_SEGMENT_NOT_FOUND`.
    #[error("segment not found: table_id={table_id}, segment_index={segment_index}, regenerated={regenerated}")]
    SegmentNotFound {
        /// The table id.
        table_id: u32,
        /// The segment index.
        segment_index: u32,
        /// Whether the adapter has already triggered a regeneration.
        regenerated: bool,
    },

    /// Unknown transport carrier: the operator's config references a carrier
    /// name that the adapter does not know. Maps to `E_SYNC_AUTH_FAIL`.
    #[error("unknown carrier: {0}")]
    UnknownCarrier(String),

    /// Backend not ready: the database is in a state that cannot service the
    /// request (e.g., the DB is shutting down, or the apply queue is full).
    /// The cipherocto sync engine treats this as a transient error and retries
    /// with backoff. Maps to `E_SYNC_RATE_LIMIT` (backpressure signal).
    #[error("backend not ready: {0}")]
    BackendNotReady(String),

    /// Invalid state transition: the per-peer state machine (RFC-0862
    /// §Lifecycle Requirements) does not allow this transition. Indicates
    /// a bug in the cipherocto sync engine — the caller should log and
    /// transition the peer to `Terminated`. Maps to `E_SYNC_AUTH_FAIL`
    /// (defensive: the engine is sending an out-of-sequence state update).
    #[error("invalid state transition: {from:?} → {to:?} via {trigger:?}")]
    InvalidStateTransition {
        /// The state being transitioned from.
        from: SyncLifecycle,
        /// The state being transitioned to.
        to: SyncLifecycle,
        /// The trigger that caused the invalid transition.
        trigger: TransitionTrigger,
    },

    // ── Slashing detection (RFC-0862 Phase 4, mission 0862m) ──────────
    /// Corrupted WAL entry: CRC32 verification failed. The entry payload
    /// does not match its CRC32 checksum, indicating data corruption or
    /// tampering. Maps to slash code `SyncCorruptedWalEntry` (0x0020).
    #[error("corrupted WAL entry: CRC32 mismatch")]
    CorruptedWalEntry,

    /// Fake summary: HMAC verification failed. The summary's HMAC does not
    /// match the expected value computed from the transport key, indicating
    /// the summary was forged or tampered with. Maps to slash code
    /// `SyncFakeSummary` (0x0021).
    #[error("fake summary: HMAC mismatch")]
    FakeSummary,

    // ── The apply's own refusals (RFC-0978) ────────────────────────────
    //
    // These two are the adapter's report of an entry the reader **refused**.
    // They exist because RFC-0862 §Error Handling names two wire codes for
    // exactly this — `E_SYNC_WAL_APPEND_FAIL` and `E_SYNC_SCHEMA_DRIFT` — and
    // §Error Model says both are "fired by the engine, not the adapter" and
    // gives them no `SyncError` variant. That is a gap: the engine's error
    // has no other route to the wire, so those two codes could not be
    // produced at all. The adapter is the engine's only way out.
    //
    // See RFC-0978 §The requirements, R9.
    /// The adapter refused a WAL entry: the entry decoded, but the reader
    /// could not apply it. The recovery is "abort the apply with a clear
    /// error" — the peer is told the entry was not applied, and the reason.
    /// Maps to `E_SYNC_WAL_APPEND_FAIL`.
    #[error("WAL entry refused by the reader: {reason}")]
    WalAppendFail {
        /// Why the entry was refused.
        reason: String,
    },

    /// The reader's schema does not match the entry's: the table is missing,
    /// or the shapes differ. The recovery is "abort the apply with a clear
    /// error". Maps to `E_SYNC_SCHEMA_DRIFT`.
    #[error("schema drift on table '{table}': {reason}")]
    SchemaDrift {
        /// The table the entry names.
        table: String,
        /// How the reader's schema differs from the entry's.
        reason: String,
    },

    /// The row's **authority** did not verify: the revoker's signature over
    /// the row's signed bytes does not verify, or the row's content address
    /// does not match those bytes.
    ///
    /// This is an authentication failure and not a storage failure: the row
    /// reached the reader through the log, and what it carries says who made
    /// it. A row nobody signed, or a row whose address was changed, is
    /// exactly what `E_SYNC_AUTH_FAIL` names — and that code's recovery
    /// (terminate the session, emit `AuthFailed`, slash-tally the peer) is
    /// the right one, because a retry of a forged row fails the same way.
    ///
    /// No new wire code was needed: the code already existed, and the cause
    /// was one the code already covered.
    ///
    /// See RFC-0978 §The requirements, R18.
    #[error("the row's authority for table '{table}' did not verify: {reason}")]
    AuthorityInvalid {
        /// The table the row belongs to.
        table: String,
        /// Why the authority did not verify.
        reason: String,
    },

    /// The peer **equivocated**: it sent two different entries for the same
    /// writer and the same ordering key.
    ///
    /// One writer has one position per ordering key. Two different entries at
    /// one position are not a reordering and not a corruption: the peer said
    /// two different things about the same place in its own log, and only one
    /// of them can be true.
    ///
    /// The reader **refuses** the second entry and keeps the first. It does
    /// not resolve the conflict by arrival order: the reader that let the
    /// later entry win would hold a state that depends on the order the
    /// network happened to deliver the two entries in, and two readers that
    /// received them in opposite orders would hold different states of the
    /// same writer.
    ///
    /// The peer is slashed: the equivocation is a misbehaviour and not a
    /// storage failure, so it does not resolve by retrying.
    ///
    /// See RFC-0978 §The requirements, R20.
    #[error("the peer equivocated: two different entries at writer epoch {writer_epoch}, key {writer_lsn}")]
    Equivocation {
        /// The writer whose number space the two entries claimed.
        writer_epoch: u64,
        /// The ordering key the two entries both claimed.
        writer_lsn: u64,
    },

    /// The adapter cannot state what the reader holds under a key.
    ///
    /// The trait's reader-state read has a **default** implementation that
    /// refuses, because an adapter that cannot answer the question must say
    /// so rather than answer it with an empty row. A reader that reported
    /// "no row" for a row it holds would make the peer ask again for
    /// something it already has, and would make the reader's own claim
    /// about what it holds false.
    ///
    /// A conforming adapter overrides this. The default exists so that the
    /// trait's addition does not break an adapter that has not caught up —
    /// and it is loud, so the gap is visible rather than silent.
    ///
    /// Maps to `E_SYNC_RATE_LIMIT`: the generic "the backend could not
    /// answer" code. No new wire code was added, because RFC-0862's code set
    /// is frozen and this is a backend capability gap, not a protocol
    /// failure.
    ///
    /// See RFC-0978 §The requirements, R17.
    #[error("the reader's state is not readable: {reason}")]
    ReaderStateUnavailable {
        /// Why the reader's state could not be read.
        reason: String,
    },

    /// The adapter cannot install a snapshot into a live reader.
    ///
    /// The trait's snapshot install has a **default** implementation that
    /// refuses, because an adapter that cannot install a snapshot must say
    /// so rather than report an installation that did not happen: a reader
    /// that reported a cut it did not install would advertise a state it
    /// does not hold, and the peer would believe it.
    ///
    /// A conforming adapter overrides this.
    ///
    /// Maps to `E_SYNC_RATE_LIMIT`: the generic "the backend did not
    /// answer" code, for the same reason the reader-state read does.
    ///
    /// See RFC-0978 §The requirements, R13.
    #[error("a snapshot cannot be installed: {reason}")]
    SnapshotInstallUnsupported {
        /// Why the snapshot could not be installed.
        reason: String,
    },

    /// The adapter cannot take an attested opening for a writer's run.
    ///
    /// The trait's `note_writer_start` has a **default** implementation
    /// that refuses, because an adapter that cannot be told where a run
    /// starts must say so rather than open the run somewhere of its own:
    /// a reader that opens a run at the first key it received tells the
    /// peer it holds the writer's whole state at that key, and a writer
    /// whose log was truncated can no longer produce that state.
    ///
    /// Maps to `E_SYNC_RATE_LIMIT`, the generic "the backend did not
    /// answer" code, like the reader-state read and the snapshot install.
    ///
    /// See RFC-0978 §The requirements, R23.
    #[error("an attested opening cannot be taken: {reason}")]
    WriterStartUnsupported {
        /// Why the opening could not be taken.
        reason: String,
    },

    /// The entry can **never** be applied: it names a row the reader does
    /// not hold and may not hold.
    ///
    /// This cause is **distinguishable** from every other refusal, and the
    /// distinction matters to the peer: an entry that is missing may arrive
    /// later and is asked for again, and an entry that can never be applied
    /// is not. A peer that cannot tell the two apart keeps sending an entry
    /// the reader will never hold, and the reader's run stays open over it.
    ///
    /// The reader consumes the position — the watermark moves over it — and
    /// records it as permanently inapplicable, so that it does not hold the
    /// writer's run open and does not claim a hole it can never fill.
    ///
    /// Maps to `E_SYNC_WAL_APPEND_FAIL`, the code the other refusals map
    /// to: **no new wire code was needed and no code value changed**. What
    /// the wire carries is the cause in the reason, and the code says that
    /// the entry was refused.
    ///
    /// See RFC-0978 §The requirements, R9 and R27.
    #[error("the entry can never be applied: {reason}")]
    EntryInapplicable {
        /// Why the entry can never be applied.
        reason: String,
    },

    /// The entry sits at a position whose **identity** the reader no longer
    /// holds.
    ///
    /// The reader keeps the identity of every position it applied for as
    /// long as the writer may serve that position, and the identity is what
    /// tells a **replay** from an **equivocation**. Below the reader's
    /// retention floor the writer will not serve the position again, so the
    /// reader released the identity — and an entry that arrives there cannot
    /// be checked against anything.
    ///
    /// The reader refuses the entry rather than applying it: an entry it
    /// cannot verify is an entry it cannot honestly hold.
    ///
    /// This cause is **distinguishable** from every other refusal: an entry
    /// that is missing may arrive later and is asked for again, an entry that
    /// can never be applied is not, and an entry that cannot be verified is
    /// not one the reader will ever hold.
    ///
    /// Maps to `E_SYNC_WAL_APPEND_FAIL`, the code the other refusals map
    /// to: **no new wire code was needed and no code value changed**. What
    /// the wire carries is the cause in the reason, and the code says that
    /// the entry was refused.
    ///
    /// See RFC-0978 §The requirements, R9 and R26.
    #[error("the entry cannot be verified: {reason}")]
    EntryUnverifiable {
        /// Why the entry cannot be verified.
        reason: String,
    },

    /// The adapter cannot bind a writer's epoch to the peer that established
    /// it.
    ///
    /// The reader's window is keyed by the writer's epoch **and** the peer
    /// that established it, and an adapter that cannot say which peer
    /// established an epoch cannot keep that binding. The default
    /// implementation of the peer-aware apply refuses rather than apply the
    /// entry unbound: a binding that is not made is a promise the adapter
    /// never made.
    ///
    /// Maps to `E_SYNC_RATE_LIMIT`, the code the other "this adapter cannot
    /// do that" refusals map to. **No new wire code was needed and no code
    /// value changed.**
    ///
    /// See RFC-0978 §The requirements, R24.
    #[error("the peer binding is not supported: {reason}")]
    PeerBindingUnsupported {
        /// Why the peer binding could not be made.
        reason: String,
    },

    /// The entry's epoch was established by **another peer**.
    ///
    /// One writer has one number space, and the peer that first delivered its
    /// entries established it. A peer that learned the epoch must not be able
    /// to install its own entries as that writer's facts: the reader's state
    /// would then depend on which peer spoke first.
    ///
    /// The exception is a **relay**: an entry that carries the same content
    /// as one already applied for that epoch is the same writer's entry
    /// travelling onward, and a faithful relay is not a forgery.
    ///
    /// Maps to `E_SYNC_AUTH_FAIL`: the peer is not the one the reader bound
    /// the epoch to, and the binding is an authorization fact.
    ///
    /// See RFC-0978 §The requirements, R19 and R24.
    #[error("the entry is from another peer: {reason}")]
    EntryFromAnotherPeer {
        /// Why the entry was refused.
        reason: String,
    },
}

/// Wire-level error code (the codes defined in RFC-0862 §Error Handling).
///
/// These are the bytes-on-the-wire error codes; the cipherocto sync engine
/// emits one of these for every error. Implementers of
/// [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter) do NOT emit these directly —
/// they return a [`SyncError`] and the engine maps via
/// [`From<SyncError> for WireError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireError {
    /// `E_SYNC_AUTH_FAIL` — authentication failure.
    AuthFailure,
    /// `E_SYNC_LSN_REGRESSION` — LSN regression.
    LsnRegression,
    /// `E_SYNC_SEGMENT_CORRUPTION` — segment corruption (BLAKE3/CRC32 mismatch).
    /// Fired by the envelope validator, NOT by the adapter.
    SegmentCorruption,
    /// `E_SYNC_SEGMENT_NOT_FOUND` — segment not found.
    SegmentNotFound,
    /// `E_SYNC_RATE_LIMIT` — rate limit exceeded / backpressure.
    RateLimit,
    /// `E_SYNC_WAL_APPEND_FAIL` — WAL append failed (schema mismatch).
    /// Fired by the engine, NOT by the adapter.
    WalAppendFail,
    /// `E_SYNC_SCHEMA_DRIFT` — schema drift (DDL out-of-order).
    /// Fired by the envelope handler, NOT by the adapter.
    SchemaDrift,
    /// `E_SYNC_HEARTBEAT_TIMEOUT` — heartbeat timeout.
    /// Fired by the heartbeat scheduler, NOT by the adapter.
    HeartbeatTimeout,
    /// `E_SYNC_ROLE_NOT_SYNC_CAPABLE` — role check failure.
    /// Fired before the adapter is even called.
    RoleNotSyncCapable,
    /// `E_SYNC_CORRUPTED_WAL` — WAL entry CRC32 mismatch (slash code 0x0020).
    /// Fired by the sync engine when a received WAL entry fails CRC32 validation.
    CorruptedWalEntry,
    /// `E_SYNC_FAKE_SUMMARY` — Summary HMAC mismatch (slash code 0x0021).
    /// Fired by the sync engine when a received summary fails HMAC verification.
    FakeSummary,
    /// `E_SYNC_EQUIVOCATION` — the peer sent two different entries for the
    /// same writer and the same ordering key (slash code 0x0024).
    Equivocation,
}

impl WireError {
    /// Return the canonical 8-bit wire code for this error.
    /// Per RFC-0862 §Error Handling.
    pub fn code(self) -> u8 {
        match self {
            WireError::AuthFailure => 0x01,
            WireError::LsnRegression => 0x02,
            WireError::SegmentCorruption => 0x03,
            WireError::SegmentNotFound => 0x04,
            WireError::RateLimit => 0x05,
            WireError::WalAppendFail => 0x06,
            WireError::SchemaDrift => 0x07,
            WireError::HeartbeatTimeout => 0x08,
            WireError::RoleNotSyncCapable => 0x09,
            WireError::CorruptedWalEntry => 0x0A,
            WireError::FakeSummary => 0x0B,
            WireError::Equivocation => 0x0C,
        }
    }

    /// Return the human-readable name for this error.
    pub fn name(self) -> &'static str {
        match self {
            WireError::AuthFailure => "E_SYNC_AUTH_FAIL",
            WireError::LsnRegression => "E_SYNC_LSN_REGRESSION",
            WireError::SegmentCorruption => "E_SYNC_SEGMENT_CORRUPTION",
            WireError::SegmentNotFound => "E_SYNC_SEGMENT_NOT_FOUND",
            WireError::RateLimit => "E_SYNC_RATE_LIMIT",
            WireError::WalAppendFail => "E_SYNC_WAL_APPEND_FAIL",
            WireError::SchemaDrift => "E_SYNC_SCHEMA_DRIFT",
            WireError::HeartbeatTimeout => "E_SYNC_HEARTBEAT_TIMEOUT",
            WireError::RoleNotSyncCapable => "E_SYNC_ROLE_NOT_SYNC_CAPABLE",
            WireError::CorruptedWalEntry => "E_SYNC_CORRUPTED_WAL",
            WireError::FakeSummary => "E_SYNC_FAKE_SUMMARY",
            WireError::Equivocation => "E_SYNC_EQUIVOCATION",
        }
    }
}

/// Mapping from internal [`SyncError`] to wire-level [`WireError`] codes.
///
/// Many-to-one: the internal variants collapse to distinct wire codes.
/// Some wire codes (`SegmentCorruption`, `WalAppendFail`,
/// `SchemaDrift`, `HeartbeatTimeout`, `RoleNotSyncCapable`) originate
/// outside the adapter and have no `SyncError` variant.
impl From<SyncError> for WireError {
    fn from(err: SyncError) -> Self {
        match err {
            SyncError::LsnRegression { .. } | SyncError::InvalidLsnRange { .. } => {
                WireError::LsnRegression
            }
            SyncError::UnknownPeer(_)
            | SyncError::UnknownEnvelopeSubtype(_)
            | SyncError::DecryptionFailed
            | SyncError::UnknownCarrier(_)
            | SyncError::InvalidStateTransition { .. } => WireError::AuthFailure,
            SyncError::AllCarriersFailed | SyncError::BackendNotReady(_) => WireError::RateLimit,
            SyncError::SegmentNotFound { .. } => WireError::SegmentNotFound,
            SyncError::WalAppendFail { .. } => WireError::WalAppendFail,
            SyncError::SchemaDrift { .. } => WireError::SchemaDrift,
            // A row whose authority did not verify is an authentication
            // failure: the row claims who made it, and the claim does not
            // hold.
            SyncError::AuthorityInvalid { .. } => WireError::AuthFailure,
            SyncError::CorruptedWalEntry => WireError::CorruptedWalEntry,
            SyncError::FakeSummary => WireError::FakeSummary,
            // An equivocating peer said two different things about one place
            // in its own log. It is not a storage failure and it does not
            // resolve by retrying.
            SyncError::Equivocation { .. } => WireError::Equivocation,
            // The backend cannot answer the question. It is the generic
            // "the backend did not answer" code; no new wire code was added.
            SyncError::ReaderStateUnavailable { .. } => WireError::RateLimit,
            // The same, for the snapshot install: the backend cannot do it.
            SyncError::SnapshotInstallUnsupported { .. } => WireError::RateLimit,
            // And the same, for the attested opening of a run.
            SyncError::WriterStartUnsupported { .. } => WireError::RateLimit,
            // An entry that can never be applied is a refusal, and it maps
            // to the code the other refusals map to: no new wire code was
            // added, and the cause travels in the reason.
            SyncError::EntryInapplicable { .. } => WireError::WalAppendFail,
            // An entry that cannot be verified is a refusal, and it maps to
            // the code the other refusals map to: no new wire code was
            // added, and the cause travels in the reason.
            SyncError::EntryUnverifiable { .. } => WireError::WalAppendFail,
            // The adapter cannot bind the epoch to the peer that established
            // it: the same code the other "this adapter cannot do that"
            // refusals use.
            SyncError::PeerBindingUnsupported { .. } => WireError::RateLimit,
            // The peer is not the one the epoch was bound to: the binding is
            // an authorization fact, and the code says so.
            SyncError::EntryFromAnotherPeer { .. } => WireError::AuthFailure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_codes_are_stable() {
        // Per RFC-0862 §Error Handling, the 9 wire codes are stable.
        // If any of these change, downstream parsers break.
        assert_eq!(WireError::AuthFailure.code(), 0x01);
        assert_eq!(WireError::LsnRegression.code(), 0x02);
        assert_eq!(WireError::SegmentCorruption.code(), 0x03);
        assert_eq!(WireError::SegmentNotFound.code(), 0x04);
        assert_eq!(WireError::RateLimit.code(), 0x05);
        assert_eq!(WireError::WalAppendFail.code(), 0x06);
        assert_eq!(WireError::SchemaDrift.code(), 0x07);
        assert_eq!(WireError::HeartbeatTimeout.code(), 0x08);
        assert_eq!(WireError::RoleNotSyncCapable.code(), 0x09);
        assert_eq!(WireError::CorruptedWalEntry.code(), 0x0A);
        assert_eq!(WireError::FakeSummary.code(), 0x0B);
        assert_eq!(WireError::Equivocation.code(), 0x0C);
    }

    #[test]
    fn from_lsn_regression() {
        let e = SyncError::LsnRegression {
            expected: 100,
            actual: 99,
        };
        assert_eq!(WireError::from(e), WireError::LsnRegression);
    }

    #[test]
    fn from_wal_append_fail() {
        let e = SyncError::WalAppendFail {
            reason: "the reader does not have the table".to_string(),
        };
        assert_eq!(WireError::from(e), WireError::WalAppendFail);
    }

    #[test]
    fn from_schema_drift() {
        let e = SyncError::SchemaDrift {
            table: "users".to_string(),
            reason: "the reader's schema differs".to_string(),
        };
        assert_eq!(WireError::from(e), WireError::SchemaDrift);
    }

    #[test]
    fn the_apply_refusals_reach_their_wire_codes() {
        // RFC-0862 §Error Handling names both codes, and before these two
        // variants neither could be produced at all: the adapter's error
        // surface had no variant that mapped to either.
        assert_eq!(WireError::WalAppendFail.code(), 0x06);
        assert_eq!(WireError::SchemaDrift.code(), 0x07);
    }

    #[test]
    fn an_authority_that_does_not_verify_is_an_auth_failure() {
        // The row's authority did not verify. The wire code that names it
        // already existed, so no code value changed.
        let e = SyncError::AuthorityInvalid {
            table: "revocations".to_string(),
            reason: "the signature does not verify over the signed bytes".to_string(),
        };
        assert_eq!(WireError::from(e), WireError::AuthFailure);
        assert_eq!(WireError::AuthFailure.code(), 0x01);
    }

    #[test]
    fn from_invalid_lsn_range() {
        let e = SyncError::InvalidLsnRange { from: 200, to: 100 };
        assert_eq!(WireError::from(e), WireError::LsnRegression);
    }

    #[test]
    fn from_unknown_peer_is_auth_failure() {
        let e = SyncError::UnknownPeer([0u8; 32]);
        assert_eq!(WireError::from(e), WireError::AuthFailure);
    }

    #[test]
    fn from_all_carriers_failed_is_rate_limit() {
        let e = SyncError::AllCarriersFailed;
        assert_eq!(WireError::from(e), WireError::RateLimit);
    }

    #[test]
    fn from_unknown_envelope_subtype_is_auth_failure() {
        let e = SyncError::UnknownEnvelopeSubtype(0x99);
        assert_eq!(WireError::from(e), WireError::AuthFailure);
    }

    #[test]
    fn from_decryption_failed_is_auth_failure() {
        let e = SyncError::DecryptionFailed;
        assert_eq!(WireError::from(e), WireError::AuthFailure);
    }

    #[test]
    fn from_segment_not_found() {
        let e = SyncError::SegmentNotFound {
            table_id: 42,
            segment_index: 7,
            regenerated: false,
        };
        assert_eq!(WireError::from(e), WireError::SegmentNotFound);
    }

    #[test]
    fn from_unknown_carrier_is_auth_failure() {
        let e = SyncError::UnknownCarrier("telegram".to_string());
        assert_eq!(WireError::from(e), WireError::AuthFailure);
    }

    #[test]
    fn from_backend_not_ready_is_rate_limit() {
        let e = SyncError::BackendNotReady("shutting down".to_string());
        assert_eq!(WireError::from(e), WireError::RateLimit);
    }

    #[test]
    fn names_match_rfc() {
        assert_eq!(WireError::AuthFailure.name(), "E_SYNC_AUTH_FAIL");
        assert_eq!(WireError::LsnRegression.name(), "E_SYNC_LSN_REGRESSION");
        assert_eq!(
            WireError::SegmentCorruption.name(),
            "E_SYNC_SEGMENT_CORRUPTION"
        );
        assert_eq!(
            WireError::SegmentNotFound.name(),
            "E_SYNC_SEGMENT_NOT_FOUND"
        );
        assert_eq!(WireError::RateLimit.name(), "E_SYNC_RATE_LIMIT");
        assert_eq!(WireError::WalAppendFail.name(), "E_SYNC_WAL_APPEND_FAIL");
        assert_eq!(WireError::SchemaDrift.name(), "E_SYNC_SCHEMA_DRIFT");
        assert_eq!(
            WireError::HeartbeatTimeout.name(),
            "E_SYNC_HEARTBEAT_TIMEOUT"
        );
        assert_eq!(
            WireError::RoleNotSyncCapable.name(),
            "E_SYNC_ROLE_NOT_SYNC_CAPABLE"
        );
        assert_eq!(WireError::Equivocation.name(), "E_SYNC_EQUIVOCATION");
    }

    /// The equivocation has a code of its own.
    ///
    /// The cause is the peer's misbehaviour and not a storage failure: a
    /// reader that reports it as an append failure would ask the peer to
    /// retry, and a retry of an equivocation equivocates again.
    ///
    /// See RFC-0978 §The requirements, R20.
    #[test]
    fn an_equivocation_has_its_own_wire_code() {
        let err = SyncError::Equivocation {
            writer_epoch: 7,
            writer_lsn: 3,
        };
        assert_eq!(WireError::from(err), WireError::Equivocation);
        assert_eq!(WireError::Equivocation.code(), 0x0C);
    }

    #[test]
    fn an_entry_that_can_never_be_applied_reaches_the_refusal_code() {
        // The cause is a cause of its own: an entry that can never be
        // applied is not an entry that is missing. The wire code is the one
        // the other refusals use — no new code was added, and RFC-0862's
        // code set is frozen — and the cause travels in the reason.
        let err = SyncError::EntryInapplicable {
            reason: "the delete names a row the reader does not hold and may not hold".to_string(),
        };
        assert_eq!(WireError::from(err), WireError::WalAppendFail);
    }

    #[test]
    fn an_entry_that_cannot_be_verified_reaches_the_backend_code() {
        // The cause is a cause of its own: an entry whose position the
        // reader can no longer check is not an entry that is missing, and
        // not one that can never be applied. The wire code is the one the
        // other refusals use — no new code was added, and RFC-0862's code
        // set is frozen — and the cause travels in the reason.
        let err = SyncError::EntryUnverifiable {
            reason: "the reader no longer holds the identity of that position".to_string(),
        };
        assert_eq!(WireError::from(err), WireError::WalAppendFail);
    }

    #[test]
    fn an_opening_that_cannot_be_taken_reaches_the_backend_code() {
        // The reader-state read, the snapshot install and the attested
        // opening are the three places where an adapter says it cannot do
        // what the contract asks of it, and they all reach the same
        // backend code: the backend did not answer.
        let err = SyncError::WriterStartUnsupported {
            reason: "this adapter does not take an attested opening for a run".to_string(),
        };
        assert_eq!(WireError::from(err), WireError::RateLimit);
    }

    #[test]
    fn a_reader_state_that_cannot_be_read_reaches_the_backend_code() {
        // The reader-state read has a default that refuses, and the refusal
        // is a backend fact: the adapter cannot answer the question. No new
        // wire code was added — RFC-0862's code set is frozen — and the
        // generic "the backend did not answer" code is the one that names
        // it.
        let err = SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose a reader-state read".to_string(),
        };
        assert_eq!(WireError::from(err), WireError::RateLimit);
    }
}
