//! The [`DatabaseSyncAdapter`] trait — the integration boundary between the cipherocto
//! sync engine and the underlying database.
//!
//! Per RFC-0862 §DatabaseSyncAdapter Trait. The cipherocto sync engine does NOT
//! call Stoolap DB functions directly; it consumes this trait. The Stoolap fork
//! provides a `StoolapAdapter` impl (mission 0862-base §Stoolap fork changes); the
//! cipherocto sync engine is generic over `A: DatabaseSyncAdapter`.
//!
//! # Sync vs async
//!
//! This trait is **sync** (not `#[async_trait]`) per the cipherocto convention for
//! compute/state traits ([`Witness`](https://docs.rs/octo-network), `DeterministicProofSystem`,
//! `BINDHook` are also sync; `PlatformAdapter`, `CoordinatorAdmin` are async because they
//! do network I/O). Database operations are local disk I/O; the cipherocto async runtime
//! (`tokio`) wraps every trait call at the boundary via `tokio::task::spawn_blocking`.
//!
//! # Send + Sync + 'static
//!
//! The trait requires `Send + Sync + 'static`:
//! - `Send + Sync` — the cipherocto convention (see e.g. `PlatformAdapter: Send + Sync`).
//! - `'static` — needed to store the trait object in `Box<dyn DatabaseSyncAdapter + 'static>`
//!   and to satisfy the `'static` requirements of the cipherocto async runtime. None of the
//!   5 existing cipherocto adapter traits have this bound; it is a new addition justified
//!   by the trait-object storage pattern.
//!
//! # Error model
//!
//! Every method returns `Result<T, SyncError>`. The cipherocto sync engine maps
//! `SyncError` to the wire-level error codes (RFC-0862 §Error Handling) via
//! `From<SyncError> for WireError` in [`crate::error`].

use crate::error::SyncError;
use crate::identity::SyncPeerId;
use crate::types::{
    BatchApplyFailure, BatchApplyOutcome, Lsn, MissionId, NodeId, OwnWriter, ReaderRow, RowValue,
    SegmentIndex, ServedRange, SnapshotInstallOutcome, SnapshotSet, TableId, WalRange, WriterEpoch,
    WriterState,
};

/// Snapshot segment payload returned by [`DatabaseSyncAdapter::read_snapshot_segment`].
///
/// The cipherocto sync engine applies its own LZ4 compression (per RFC-0862 §4.3.4) at
/// the transport boundary; the adapter returns the raw, uncompressed segment bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotSegment {
    /// The table this segment belongs to.
    pub table_id: TableId,
    /// The ordinal position of this segment in the table's snapshot directory.
    pub segment_index: SegmentIndex,
    /// The raw, uncompressed segment payload (typically a full
    /// `snapshot-<ts>.bin` file from the underlying DB).
    pub payload: Vec<u8>,
    /// The LSN watermark at the time the segment was generated.
    pub lsn_watermark: Lsn,
}

/// The integration boundary between the cipherocto sync engine and the underlying database.
///
/// # Method overview
///
/// | Method | Direction | Purpose |
/// |---|---|---|
/// | [`read_wal_range`](Self::read_wal_range) | writer | Ship raw WAL entries of a **named writer** |
/// | [`read_wal_range_with_gaps`](Self::read_wal_range_with_gaps) | writer | Ship raw entries **and** the holes in them |
/// | [`current_lsn`](Self::current_lsn) | both | Monotonic LSN counter |
/// | [`apply_wal_entry`](Self::apply_wal_entry) | reader | Idempotent WAL apply |
/// | [`apply_wal_entries`](Self::apply_wal_entries) | reader | Batch apply, all-or-nothing or bounded by the first failure |
/// | [`apply_wal_entry_from`](Self::apply_wal_entry_from) | reader | Apply one entry, binding the peer that established its epoch (refusing default) |
/// | [`apply_wal_entries_from`](Self::apply_wal_entries_from) | reader | The batch form of the peer-aware apply (refusing default) |
/// | [`set_integrity_key`](Self::set_integrity_key) | both | The key the entries are authenticated with |
/// | [`read_snapshot_segment`](Self::read_snapshot_segment) | reader | Merkle tree descent |
/// | [`write_snapshot_segment`](Self::write_snapshot_segment) | writer | Atomic-rename segment write |
/// | [`regenerate_snapshot`](Self::regenerate_snapshot) | reader | Rebuild a table's snapshot segments |
/// | [`install_snapshot`](Self::install_snapshot) | reader | Install a snapshot set into a live reader (refusing default) |
/// | [`install_snapshot_from`](Self::install_snapshot_from) | reader | Install a set that arrived **from a peer**, bound to that peer (refusing default) |
/// | [`set_paused`](Self::set_paused) | reader → writer | Backpressure (default no-op) |
/// | [`held_writer_state`](Self::held_writer_state) | reader | The writer LSN the reader holds |
/// | [`held_writer_is_contiguous`](Self::held_writer_is_contiguous) | reader | Whether that hold is unbroken (refusing default) |
/// | [`held_writers`](Self::held_writers) | both | The writers this node holds |
/// | [`own_writer`](Self::own_writer) | writer | The node's own writer and its watermark (refusing default) |
/// | [`reader_row`](Self::reader_row) | reader | The row the reader holds under a key (refusing default) |
/// | [`note_writer_start`](Self::note_writer_start) | reader | The attested opening of a writer's run (refusing default) |
/// | [`mission_id`](Self::mission_id) | both | Per-mission identity |
/// | [`node_id`](Self::node_id) | both | `BLAKE3(public_key ‖ mission_id)` |
///
/// **22 methods total: 13 required, 9 with defaults.** The defaults are
/// `set_paused` (a no-op, so a database without writer-side pause can opt out
/// and the cipherocto sync engine falls back to per-peer rate-limiting), and eight
/// **refusals** — `apply_wal_entry_from`, `apply_wal_entries_from`,
/// `install_snapshot`, `install_snapshot_from`, `reader_row`, `note_writer_start`,
/// `own_writer` and `held_writer_is_contiguous` — each of which lets an adapter
/// that cannot answer say so rather than let a caller read an unanswered question
/// as a clean one. An added method with a refusing default never breaks an adapter
/// that has not caught up.
pub trait DatabaseSyncAdapter: Send + Sync + 'static {
    // ── A. WAL-tail streaming (RFC-0862 §4.3.3) ──────────────────────

    /// Read WAL entries in the range `[from_lsn, to_lsn]` (inclusive on both ends).
    ///
    /// Returns the raw `WALEntry::encode()` bytes (not parsed) so the cipherocto sync
    /// engine can ship them verbatim per RFC-0862 §4.2.
    ///
    /// # Monotonicity
    ///
    /// MUST be monotonic: if `from_lsn < current_lsn()`, the call returns only the
    /// entries with LSN ≥ `from_lsn`; entries with LSN < `from_lsn` are silently
    /// dropped (they've already been shipped). The cipherocto sync engine relies on
    /// this to handle restart-after-crash correctly.
    ///
    /// # The writer the entries belong to
    ///
    /// The range names the writer epoch its entries belong to. The reading
    /// side does not parse the entries — the substrate does that, and it is
    /// where the entry's format is known — so without the epoch beside them
    /// the reading side would hold entries whose number space it cannot
    /// name, and could not say which writer's cut it holds.
    ///
    /// The writer is **named by the caller**, because the serving side is
    /// not always the writer: a node that holds another writer's entries
    /// serves them under **that** writer's epoch, in that writer's number
    /// space. A range that spans **two** writers has no single epoch, and
    /// the serving side refuses it rather than naming one of the two.
    ///
    /// A writer epoch of **zero** means "the writer you are": the serving
    /// side's own writer. Zero is never a writer's epoch — it is reserved
    /// for "this entry carries no writer key" — so it is free to carry the
    /// meaning "the writer whose name the reader does not know yet".
    ///
    /// # Errors
    ///
    /// - [`SyncError::InvalidLsnRange`] if `from_lsn > to_lsn`.
    /// - [`SyncError::LsnRegression`] if `from_lsn` is below the adapter's
    ///   current high-water mark (i.e., the entry range has already been shipped).
    /// - [`SyncError::BackendNotReady`] if the DB is shutting down or the apply
    ///   queue is full (the cipherocto sync engine retries with backoff).
    ///
    /// See RFC-0978 §The requirements, R14, R17 and R19.
    fn read_wal_range(
        &self,
        writer_epoch: WriterEpoch,
        from_lsn: Lsn,
        to_lsn: Lsn,
    ) -> Result<ServedRange, SyncError>;

    /// Read the WAL entries in the range `[from_lsn, to_lsn]`, **and the holes
    /// in it**.
    ///
    /// The serving side is half the contract: a reader that loses an entry on
    /// the way out is as lossy as one that loses it on the way in. So a hole
    /// in the log MUST be reported as a hole, not skipped — a peer that
    /// receives a short range with no gap told to it cannot tell a short range
    /// from a whole one.
    ///
    /// An entry of a transaction that **aborted** is not served: the writer
    /// knows it will never commit. An entry of a transaction that has **no
    /// marker yet** is served: the writer does not know that it will not
    /// commit, and dropping it would lose a fact that nobody can prove is
    /// absent.
    ///
    /// The range is read **by writer**, like
    /// [`read_wal_range`](Self::read_wal_range): the holes are in the named
    /// writer's number space, because that is the space the range is in.
    ///
    /// # Errors
    ///
    /// - [`SyncError::InvalidLsnRange`] if `from_lsn > to_lsn`.
    /// - the same errors as [`read_wal_range`](Self::read_wal_range).
    ///
    /// See RFC-0978 §The requirements, R10, R12 and R14.
    fn read_wal_range_with_gaps(
        &self,
        writer_epoch: WriterEpoch,
        from_lsn: Lsn,
        to_lsn: Lsn,
    ) -> Result<WalRange, SyncError>;

    /// Return the current LSN of the database (highest LSN that has been committed).
    ///
    /// MUST be monotonic across calls (LSN counters are append-only per the WAL V2
    /// binary format at `stoolap/src/storage/mvcc/wal_manager.rs:69`).
    fn current_lsn(&self) -> Result<Lsn, SyncError>;

    /// Apply a single WAL entry to the database.
    ///
    /// The entry is the raw `WALEntry::encode()` output (not parsed). The cipherocto
    /// sync engine calls this on the reader side after a successful `WalTailChunk`
    /// reception and a verified `LsnAck`.
    ///
    /// # Durability
    ///
    /// MUST persist the entry to the write-ahead log. After this call returns,
    /// the entry MUST be readable via `read_wal_range(entry.lsn, entry.lsn)`.
    /// This is required for chain relay topologies where intermediate nodes
    /// forward entries to downstream peers (see RFC-0862 §Chain Relay).
    ///
    /// # LSN Advancement
    ///
    /// MUST advance `current_lsn()` if the applied entry's LSN exceeds the
    /// current value. The LSN counter must remain monotonic (never decrease).
    /// This ensures downstream peers can detect new entries via `current_lsn()`.
    ///
    /// # Idempotency
    ///
    /// MUST be idempotent: replaying the same entry twice is a no-op (the WAL V2
    /// binary format is designed for this). The adapter MUST NOT advance the LSN
    /// counter on replay of an already-applied entry.
    ///
    /// # Refusals
    ///
    /// An entry the reader cannot apply MUST be **reported**, not silently
    /// dropped. A peer that is told an apply succeeded when it did not will
    /// never ask for that entry again, and the entry it lost is a fact nobody
    /// can prove is absent.
    ///
    /// - [`SyncError::WalAppendFail`] if the entry decoded but the reader
    ///   could not apply it.
    /// - [`SyncError::SchemaDrift`] if the reader's schema does not match the
    ///   entry's.
    ///
    /// See RFC-0978 §The requirements, R9.
    ///
    /// # Chain Relay Semantics
    ///
    /// In a chain relay topology (A → B → C), node B receives entries from A
    /// via `apply_wal_entry`. Node C then connects to B and calls
    /// `read_wal_range` to fetch those entries. For this to work:
    /// 1. B's `apply_wal_entry` MUST persist to WAL (not just in-memory state)
    /// 2. B's `current_lsn()` MUST reflect the applied entries
    /// 3. B's `read_wal_range` MUST return the persisted entries
    ///
    /// If the adapter only applies to in-memory state without WAL persistence,
    /// chain relay will fail silently (downstream peers receive no entries).
    fn apply_wal_entry(&self, entry: &[u8]) -> Result<(), SyncError>;

    /// Apply a **batch** of WAL entries, in the order they are given.
    ///
    /// The entries are the raw `WALEntry::encode()` outputs, one per element,
    /// exactly as [`apply_wal_entry`](Self::apply_wal_entry) takes them.
    ///
    /// # Atomicity
    ///
    /// A batch MUST be applied **all-or-nothing**, or the applied prefix MUST
    /// end **exactly at the first failure** and the reader's watermark MUST
    /// sit at that boundary. An implementation that applies the first two
    /// entries of a three-entry batch, fails on the third, and then applies
    /// the fourth is not implementing this method: the prefix has to end
    /// where the failure is.
    ///
    /// The watermark sits **at** the boundary rather than above it. The entry
    /// that failed was not applied, so the reader does not hold it, and a
    /// watermark that claimed it would advertise a state the reader does not
    /// have — and would never ask for that entry again.
    ///
    /// # Detecting a partial apply
    ///
    /// A partial apply MUST be **detectable**. This method says so in its
    /// return type: `Ok` means every entry was applied, and `Err` carries the
    /// count that was applied, the index of the entry that failed, and the
    /// failure itself. A caller that gets an `Err` therefore knows exactly
    /// how much of the batch is held and where the batch stopped, without
    /// having to count the entries it sent.
    ///
    /// # Errors
    ///
    /// The error is the failure of the entry at `failed_at`, mapped onto the
    /// wire codes the single-entry path uses — the batch does not invent a
    /// code of its own, because a peer that cannot tell a batch failure from
    /// an entry failure cannot act on either.
    ///
    /// See RFC-0978 §The requirements, R11.
    fn apply_wal_entries(
        &self,
        entries: &[Vec<u8>],
    ) -> Result<BatchApplyOutcome, BatchApplyFailure>;

    /// Apply a WAL entry that arrived **from a peer**.
    ///
    /// The peer is part of the apply, because the reader's window is keyed by
    /// the writer's epoch **and** the peer that established it: one writer has
    /// one number space, and a peer that learned the epoch must not be able
    /// to install its own entries as that writer's facts.
    ///
    /// An entry for an epoch another peer established is **refused**, unless
    /// it carries the same content as one already applied for that epoch —
    /// which is a **relay** of the same writer's entries, and a faithful
    /// relay is not a forgery. The refusal has a cause of its own.
    ///
    /// This is the path the **transport** uses. The path without a peer is
    /// the node's own: an entry the node applies to its own log is not a
    /// peer's entry, and nothing binds it to a peer.
    ///
    /// # The default implementation refuses
    ///
    /// An adapter that cannot bind an epoch to the peer that established it
    /// must say so. A default that applied the entry anyway would leave the
    /// reader's window unbound, and the guarantee R24 asks for would be a
    /// promise the adapter never made.
    ///
    /// See RFC-0978 §The requirements, R19 and R24.
    fn apply_wal_entry_from(&self, _peer: &SyncPeerId, _entry: &[u8]) -> Result<(), SyncError> {
        Err(SyncError::PeerBindingUnsupported {
            reason: "this adapter cannot bind a writer's epoch to the peer that established it"
                .to_string(),
        })
    }

    /// Apply a **batch** of WAL entries that arrived **from a peer**.
    ///
    /// It is the batch's counterpart of
    /// [`apply_wal_entry_from`](Self::apply_wal_entry_from), and it says the
    /// same thing about the peer: the batch is the peer's, and the reader's
    /// window binds the epoch to that peer.
    ///
    /// See RFC-0978 §The requirements, R11 and R24.
    fn apply_wal_entries_from(
        &self,
        _peer: &SyncPeerId,
        _entries: &[Vec<u8>],
    ) -> Result<BatchApplyOutcome, BatchApplyFailure> {
        Err(BatchApplyFailure {
            applied: 0,
            failed_at: 0,
            error: SyncError::PeerBindingUnsupported {
                reason: "this adapter cannot bind a writer's epoch to the peer that established it"
                    .to_string(),
            },
        })
    }

    /// Set the key the adapter authenticates the entries it serves and the
    /// entries it applies with.
    ///
    /// The key is the **transport's session key** — this tree's mission
    /// `transport_key`, derived from the mission root key. The transport
    /// holds it, and the substrate holds it too, because the check that
    /// travels with an entry is verified by whoever applies it.
    ///
    /// # What the check covers
    ///
    /// The check covers the entry's **header** as well as its payload. The
    /// header holds the flags that select the parse and the LSN that orders
    /// the entry, so a check over the payload alone leaves both free to be
    /// changed without detection. The check is **cryptographic** — a keyed
    /// MAC — because a bare CRC is a corruption detector and not a forgery
    /// detector: a peer that wants to change the header computes a valid CRC
    /// over the changed bytes as easily as over the original ones.
    ///
    /// # What an adapter without a key does
    ///
    /// An adapter that holds no key **cannot verify** an entry, and an
    /// adapter that cannot verify must **refuse** rather than accept: an
    /// entry that arrives unverified is an entry whose flags and whose
    /// ordering key are the sender's to choose. So an adapter with no key
    /// refuses the entries it applies, and serves the entries it hands out
    /// without a check — which a reader that holds a key will refuse.
    ///
    /// See RFC-0978 §The requirements, R15.
    fn set_integrity_key(&self, key: [u8; 32]) -> Result<(), SyncError>;

    // ── B. Anti-entropy Merkle summary (RFC-0862 §4.3.4) ─────────────

    /// Read the snapshot segment at ordinal position `segment_index` in the snapshot
    /// directory for `table_id`.
    ///
    /// Returns `Ok(Some(segment))` if the file exists, `Ok(None)` if no file at that
    /// position (the cipherocto sync engine interprets `None` as a signal to descend
    /// the Merkle tree or request a different ordinal).
    ///
    /// The payload is the **uncompressed** segment bytes (the cipherocto sync engine
    /// applies its own LZ4 compression per RFC-0862 §4.3.4). The `STSVSHD` magic and
    /// atomic-rename semantics (per `stoolap/src/storage/mvcc/snapshot.rs:37,98`) are
    /// the underlying database's responsibility.
    ///
    /// # Errors
    ///
    /// - [`SyncError::SegmentNotFound`] if the file is missing or the root doesn't
    ///   match the expected value. The `regenerated` flag is set by the adapter if
    ///   it has already triggered a regeneration (in which case the reader should
    ///   re-fetch the summary).
    fn read_snapshot_segment(
        &self,
        table_id: TableId,
        segment_index: SegmentIndex,
    ) -> Result<Option<SnapshotSegment>, SyncError>;

    /// Write a snapshot segment at ordinal position `segment_index` in the snapshot
    /// directory for `table_id`.
    ///
    /// The `payload` is the uncompressed segment bytes (typically the full
    /// `snapshot-<ts>.bin` file). Returns once the segment is durably written
    /// (atomic-rename completed).
    ///
    /// # Atomicity
    ///
    /// MUST be atomic: either the segment is fully visible to subsequent
    /// `read_snapshot_segment` calls, or it is not visible at all. The atomic-rename
    /// pattern at `stoolap/src/storage/mvcc/engine.rs:2642` / `:2828` is the
    /// canonical implementation.
    fn write_snapshot_segment(
        &self,
        table_id: TableId,
        segment_index: SegmentIndex,
        payload: &[u8],
    ) -> Result<(), SyncError>;

    /// Regenerate ALL snapshot segments for a table.
    ///
    /// This is called by the cipherocto sync engine when a `SegmentRequest`
    /// fails (the requested segment is missing or has a stale root). The
    /// adapter impl is responsible for invoking the underlying database's
    /// per-table snapshot API (e.g., `MVCCEngine::create_snapshot_for_table`
    /// in the Stoolap fork).
    ///
    /// Returns the new segment count after regeneration. The cipherocto
    /// sync engine uses this to decide whether to re-send the summary or
    /// re-attempt the segment request.
    fn regenerate_snapshot(&self, table_id: TableId) -> Result<u32, SyncError>;

    // ── B2. The snapshot install (RFC-0978 §The requirements, R13) ─────

    /// Install a snapshot set into this **live** reader.
    ///
    /// The install is the reader's way of taking a writer's state whole,
    /// rather than entry by entry. What it must do is fixed by the
    /// contract, and the contract fixes it because each of these is a way to
    /// lose a fact:
    ///
    /// - **Every table of one set shares one cut**, and the watermark the
    ///   reader advertises afterwards is that cut — **never** the writer's
    ///   current position, which is ahead of the snapshot. A reader that
    ///   advertised the writer's position would claim a state it does not
    ///   hold, and the peer would stop asking for the entries between the
    ///   cut and that position.
    /// - The rows are addressed by their **key** and take the **reader's**
    ///   own row numbers. The snapshot's row numbers are the writer's, and
    ///   installing under them would land the writer's rows on whatever the
    ///   reader holds at those numbers — very often a row the reader wrote
    ///   itself.
    /// - A row the reader wrote is **not** replaced by the snapshot.
    ///
    /// The default implementation **refuses**, with
    /// [`SyncError::SnapshotInstallUnsupported`]. An adapter that cannot
    /// install a snapshot must say so: reporting an installation that did
    /// not happen would make the reader advertise a cut it does not hold.
    ///
    /// See RFC-0978 §The requirements, R1, R6, R13 and R22.
    fn install_snapshot(&self, _set: &SnapshotSet) -> Result<SnapshotInstallOutcome, SyncError> {
        Err(SyncError::SnapshotInstallUnsupported {
            reason: "this adapter does not install snapshots into a live reader".to_string(),
        })
    }

    /// Install a snapshot set that arrived **from a peer**, binding the set to
    /// the peer that supplied it.
    ///
    /// This is [`install_snapshot`](Self::install_snapshot)'s peer-bound form,
    /// and it exists because the peer-less form cannot tell a set the reader
    /// produced from a set a peer sent. The peer-less form's checks are real —
    /// a common cut, the reader's own row numbers, a row the reader wrote left
    /// alone — and none of them is about **where the set came from**: it takes
    /// no key, no peer and no origin, and its only integrity check is one an
    /// adversary can satisfy. A set installed through it is therefore a route
    /// to a row that skipped every apply-time check the WAL path performs.
    ///
    /// An adapter that implements this **MUST**, before any row is installed:
    ///
    /// - authenticate the set's origin with a **keyed** check over every
    ///   segment and over the cut and writer epoch the set names, verified
    ///   against the reader's own integrity key. A checksum is not sufficient,
    ///   for the reason RFC-0978's R15 gives for an entry's check.
    /// - refuse a set whose `writer_epoch` the reader has not established for
    ///   **that** peer, exactly as an entry's epoch is bound under R24.
    ///
    /// The default implementation **refuses**, with
    /// [`SyncError::PeerBindingUnsupported`]. An adapter that cannot
    /// authenticate a set's origin must say so rather than install it: the
    /// peer-less form is then the only install it offers, and a caller that
    /// reaches for it with a peer's set is installing a row no apply-time check
    /// has seen.
    ///
    /// **The ordering this implies.** Snapshot catch-up MUST NOT be wired to
    /// `install_snapshot` while no adapter implements this form: the exposure
    /// is latent only because no code outside tests installs a snapshot today.
    ///
    /// See RFC-0978 §The requirements, R31, and R13, R15, R19, R24 and R25.
    fn install_snapshot_from(
        &self,
        _peer: &SyncPeerId,
        _set: &SnapshotSet,
    ) -> Result<SnapshotInstallOutcome, SyncError> {
        Err(SyncError::PeerBindingUnsupported {
            reason: "this adapter cannot authenticate a snapshot set's origin".to_string(),
        })
    }

    // ── C. LSN model and backpressure (RFC-0862 §4.3.2) ──────────────

    /// Set or clear the writer's pause flag.
    ///
    /// The cipherocto sync engine calls this when the reader's apply queue exceeds
    /// 10K entries (per RFC-0862 §4.3.2). When `paused = true`, the writer skips
    /// fan-out in `WalTailStreamer::on_commit`; the LSN counter still advances.
    /// When `paused = false`, normal fan-out resumes.
    ///
    /// # Default implementation
    ///
    /// The default no-op allows databases that don't support writer-side pause to
    /// ignore the call; the cipherocto sync engine falls back to per-peer
    /// rate-limiting in that case.
    fn set_paused(&self, _paused: bool) -> Result<(), SyncError> {
        Ok(())
    }

    // ── E. The reader's statement of what it holds (RFC-0978 R17) ────

    /// State which writer LSN this reader holds, for one writer epoch.
    ///
    /// This is the substrate's half of RFC-0978 R17. A reader that cannot
    /// say which writer LSN it holds cannot be told "you are behind" and
    /// cannot be told "you are complete" — and a peer that takes such a
    /// reader's silence for completeness believes a state the reader does
    /// not have.
    ///
    /// # What the answer says
    ///
    /// The answer is a [`WriterState`], and it says two things that are not
    /// the same thing:
    ///
    /// - `held_lsn` — the last **contiguous** writer LSN the reader applied.
    ///   This is the cut the reader can honestly claim. It does not advance
    ///   over a hole: a reader with a hole states a cut **below** the hole
    ///   rather than a state it does not have.
    /// - `holds_state` — whether the reader holds the writer's **state**, or
    ///   only a **cut** of it. A reader that applied an entry past a hole
    ///   holds a torn state — the cut below the hole, plus a fragment above
    ///   it — and says so rather than letting a peer read the cut as
    ///   completeness.
    ///
    /// `None` means the reader holds nothing of that writer at all — a
    /// writer it has never seen an entry from. That is different from
    /// holding a cut of it, and the difference matters: the first is an
    /// empty reader, the second is a reader that has a hole.
    ///
    /// # Per peer
    ///
    /// The reader's statement is **per peer**, and the peer is the one that
    /// established it. The cipherocto sync engine holds the per-peer
    /// binding; the substrate reports the state it actually holds, and the
    /// engine states it for the peer whose session established it.
    ///
    /// See RFC-0978 §The requirements, R10 and R17.
    fn held_writer_state(
        &self,
        writer_epoch: WriterEpoch,
    ) -> Result<Option<WriterState>, SyncError>;

    /// Whether the hold this reader keeps of a writer is **unbroken**.
    ///
    /// `held_writer_state` answers two things at once: whether the hold is
    /// contiguous, and whether the run's **opening was attested**. The two are
    /// not the same question, and the second is not a statement about the
    /// reader's state: nothing in the tree attests an opening today, so a
    /// caught-up, unbroken reader reports `holds_state == false` and a caller
    /// that read it as a torn state would degrade every ordinary node.
    ///
    /// This method asks only the first question, so a **torn** hold — a cut
    /// below a hole plus a fragment above it — can be told from an ordinary one.
    ///
    /// `Ok(None)` means the reader holds **nothing** of that writer. `Ok(true)`
    /// means the hold is unbroken, and `Ok(false)` means it is torn.
    ///
    /// The default implementation **refuses**, with
    /// [`SyncError::ReaderStateUnavailable`]: an adapter that cannot answer must
    /// say so rather than let a caller read an unanswered question as a clean
    /// hold. The default exists so the trait's addition does not break an
    /// adapter that has not caught up — and it is loud, so the gap is visible
    /// rather than silent.
    ///
    /// See RFC-0977's Rule F7 and mission `0977c`.
    fn held_writer_is_contiguous(
        &self,
        _writer_epoch: WriterEpoch,
    ) -> Result<Option<bool>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose the hold's contiguity".to_string(),
        })
    }

    /// The writers this node holds something of, and what it holds of each.
    ///
    /// The statement is **per writer**, and a node can hold more than one: a
    /// node that relays another writer's entries holds that writer as well
    /// as its own. A peer that has to ask this node for the other writer's
    /// entries needs to know that the node holds it — and a peer that asks
    /// for a writer this node does not hold would be told so by a chunk
    /// with no entries in it, which is a worse way to learn it than being
    /// told.
    ///
    /// The answer is a list of [`WriterState`]s, one per writer, each saying
    /// the writer's epoch, the cut this node holds of it, and whether that
    /// hold is the writer's **state** or only a **cut** of it.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    fn held_writers(&self) -> Result<Vec<WriterState>, SyncError>;

    /// The node's **own** writer: the epoch it writes under, and its watermark
    /// in its own number space.
    ///
    /// This is the statement that makes an advertisement **admissible**. A
    /// watermark is only a watermark when the node that says it is the writer
    /// it names, and only when the number is in that writer's own space —
    /// the space [`WriterState::held_lsn`] is in. A node's file LSN is a
    /// different counter, and a node that relays another writer's entries
    /// takes slots in it, so a file-LSN watermark overshoots the node's true
    /// position as a writer.
    ///
    /// `Ok(None)` means this node is **not a writer**: it has no run of its
    /// own, so it has no watermark to advertise and must not be read as
    /// advertising one. That is a different statement from a writer that has
    /// not written anything yet.
    ///
    /// The default implementation **refuses**, with
    /// [`SyncError::ReaderStateUnavailable`]: an adapter that cannot state its
    /// own writer must say so rather than let a caller read an unanswered
    /// question as "not a writer", which would silently strip every
    /// advertisement the node could legitimately make. The default exists so
    /// the trait's addition does not break an adapter that has not caught up.
    ///
    /// See RFC-0978 §The requirements, R17 and R29.
    fn own_writer(&self) -> Result<Option<OwnWriter>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose its own writer".to_string(),
        })
    }

    // ── C3. The attested opening of a run (RFC-0978 §The requirements, R23) ──

    /// Tell this reader where the writer's run **starts**.
    ///
    /// The writer publishes the point its run starts at — the point its log
    /// was truncated to — and the reader opens its run there. Without it the
    /// reader opens its run at the first key it received, and a writer whose
    /// log was truncated leaves the reader holding one entry while telling
    /// the peer it holds the writer's whole state at that key: a state the
    /// writer itself can no longer produce.
    ///
    /// The opening is a **floor**: the keys below it are the writer's
    /// history and not the reader's holes, and the keys between it and the
    /// first entry the reader received are holes the reader must still fill.
    ///
    /// The call comes **before** the entries of that run are applied, and it
    /// names the writer the start belongs to. A start for a writer this
    /// reader does not track is refused: the reader's per-writer state is
    /// bounded, and a start for a writer it does not track would grow that
    /// state with a number a peer chose.
    ///
    /// See RFC-0978 §The requirements, R23 and R24.
    fn note_writer_start(&self, _writer_epoch: WriterEpoch, _start: u64) -> Result<(), SyncError> {
        Err(SyncError::WriterStartUnsupported {
            reason: "this adapter does not take an attested opening for a run".to_string(),
        })
    }

    // ── C2. The reader's own state (RFC-0978 §The requirements, R17) ──

    /// The row the reader holds under a **key**.
    ///
    /// The reader's statement about what it holds has two halves, and this
    /// is the one that says what the rows *are*. `held_writer_state` says
    /// where the reader's cut is; this says what the reader holds at a
    /// key. Without it, "the reader holds the writer's state" cannot be
    /// asserted by anything: the reader's own count of rows cannot say
    /// *which* rows it holds, and a reader that answered the question by
    /// row number would be answering a different question.
    ///
    /// The key is the table's **key columns' values**, in the schema's
    /// key-column order — the same values the replicated apply addresses a
    /// row by (RFC-0978 R1). Asking by row number is not the same
    /// question, and the trait does not offer it: over a table whose key is
    /// the row number the two questions coincide, and that coincidence is
    /// what the contract's vectors are written to break.
    ///
    /// `Ok(None)` means the reader holds **no row** under that key: either
    /// the key names no row, or the row it named is deleted. The two are
    /// told apart by the `deleted` flag on the row the read returns — a
    /// tombstone is a row the reader holds, and the fact that it is gone is
    /// a fact the reader holds.
    ///
    /// The default implementation **refuses**, with
    /// [`SyncError::ReaderStateUnavailable`]. An adapter that cannot answer
    /// the question must say so: an adapter that answered "no row" for a
    /// row it holds would make the peer ask again for what the reader
    /// already has, and would make the reader's claim about what it holds
    /// false. The default exists so that the trait's addition does not
    /// break an adapter that has not caught up — and it is loud, so the gap
    /// is visible rather than silent.
    ///
    /// See RFC-0978 §The requirements, R1, R12 and R17.
    fn reader_row(
        &self,
        _table_id: TableId,
        _key_values: &[RowValue],
    ) -> Result<Option<ReaderRow>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose a reader-state read".to_string(),
        })
    }

    // ── D. Identity, key hierarchy, and trust (RFC-0862 §4.3.1) ──────

    /// Return the mission ID that this database instance is bound to.
    ///
    /// The cipherocto sync engine uses this to derive the per-mission `transport_key`
    /// and `execution_key` via `HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)`
    /// (per RFC-0862 §4.3.1 and mission 0862d).
    fn mission_id(&self) -> Result<MissionId, SyncError>;

    /// Return the local node's `SyncNodeId = BLAKE3(public_key || mission_id)`.
    ///
    /// MUST be stable for the lifetime of the sync session (per RFC-0862
    /// §Implicit Assumptions Audit row 5: "Node identity is stable for the
    /// duration of a sync session"). The cipherocto sync engine caches this
    /// value at session start.
    fn node_id(&self) -> Result<NodeId, SyncError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::MockAdapter;

    /// Compile-time check: the trait can be used as a trait object.
    #[test]
    fn trait_object_compiles() {
        fn _accepts_trait_object(_a: Box<dyn DatabaseSyncAdapter>) {}
    }

    /// A batch that fails on its third entry applies the first two and stops.
    ///
    /// The prefix ends exactly at the failure: the fourth entry is not
    /// applied, and the failure says how much of the batch the reader holds
    /// and where the batch stopped. A partial apply that cannot be counted is
    /// a partial apply nobody can reason about.
    #[test]
    fn a_batch_stops_at_the_first_failure_and_says_where() {
        let adapter = MockAdapter::new([1u8; 32], [2u8; 32]);
        adapter.set_batch_failure_at(Some(2));

        let entries: Vec<Vec<u8>> = vec![vec![1], vec![2], vec![3], vec![4]];
        let failure = adapter.apply_wal_entries(&entries).unwrap_err();

        assert_eq!(failure.applied, 2, "the first two entries were applied");
        assert_eq!(
            failure.failed_at, 2,
            "the third entry is the one that failed"
        );
        assert_eq!(
            adapter.wal_entry_count(),
            2,
            "the entry after the failure was not applied"
        );
    }

    /// A batch that applies cleanly says how much of it was applied.
    #[test]
    fn a_batch_that_applies_says_what_it_applied() {
        let adapter = MockAdapter::new([1u8; 32], [2u8; 32]);

        let entries: Vec<Vec<u8>> = vec![vec![1], vec![2], vec![3]];
        let outcome = adapter.apply_wal_entries(&entries).unwrap();

        assert_eq!(outcome.applied, 3);
        assert_eq!(adapter.wal_entry_count(), 3);
    }
}
