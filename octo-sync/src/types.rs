//! Type aliases used in the [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter) trait signatures.
//!
//! Per RFC-0862 §DatabaseSyncAdapter Trait §Type aliases. All aliases are
//! newtypes around primitive types; they preserve strong typing at the trait
//! boundary without imposing runtime cost.

use crate::error::SyncError;

/// WAL Logical Sequence Number (monotonic per writer; per RFC-0862 §4.3.2).
///
/// The LSN counter is append-only per the WAL V2 binary format at
/// `stoolap/src/storage/mvcc/wal_manager.rs:69`. Implementations MUST return
/// LSNs in monotonically increasing order from `current_lsn()`.
pub type Lsn = u64;

/// Mission identifier (per RFC-0853 MissionKeyHierarchy).
///
/// Returned by [`DatabaseSyncAdapter::mission_id`](crate::DatabaseSyncAdapter::mission_id).
/// The cipherocto sync engine uses this to derive the per-mission `transport_key`
/// and `execution_key` via `HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)`.
pub type MissionId = [u8; 32];

/// `SyncNodeId = BLAKE3(public_key || mission_id)` (per RFC-0862 §4.3.1).
///
/// Returned by [`DatabaseSyncAdapter::node_id`](crate::DatabaseSyncAdapter::node_id).
/// MUST be stable for the lifetime of a sync session.
pub type NodeId = [u8; 32];

/// Database table identifier.
///
/// Assigned by the underlying engine (e.g., BLAKE3-256 of the table name in the
/// Stoolap fork, or the engine's own numeric table_id). The cipherocto sync engine
/// is agnostic to the assignment scheme; it just round-trips the value.
pub type TableId = u32;

/// Ordinal position of a snapshot segment within a table's snapshot directory.
///
/// `segment_index = 0` is the first (oldest) snapshot file; subsequent files
/// increment by 1. The mapping `segment_index → snapshot-<ts>.bin` is computed
/// on demand by the adapter impl.
pub type SegmentIndex = u32;

/// A writer epoch: the number space a writer's LSNs live in.
///
/// A writer rotation resets the number space — the next writer starts again
/// at one — so an LSN alone does not say which writer produced it. The epoch
/// is what makes a rotation a rotation rather than a regression.
///
/// See RFC-0978 §The requirements, R19.
pub type WriterEpoch = u64;

/// A position in **one writer's own number space**, as the staleness gate
/// compares it.
///
/// The gate compares two numbers: what this node holds of a writer, and where
/// the writer says it is. Both are in the writer's own space — the space
/// [`WriterState::held_lsn`] and [`OwnWriter::writer_lsn`] are stated in — and
/// **neither is the node's own file LSN**, which [`Lsn`] also names. A node that
/// relays another writer's entries takes slots in the file's LSN space, so a
/// file-LSN watermark overshoots the node's true position as a writer, and a
/// gate that compared the two would read a behind node as level. That is a
/// promotion, and this type exists so the comparison cannot be made by
/// accident.
///
/// **There is no `From<Lsn>`.** A conversion into this type is a claim that the
/// number came from a writer's own space, so it is named:
///
/// - [`WriterLsn::from_held_position`] — the substrate's statement of what this
///   node holds of that writer;
/// - [`WriterLsn::from_writers_own_watermark`] — a watermark the writer itself
///   advertised, which RFC-0978's R29 defines as the named writer's own tip.
///
/// The trait boundary keeps speaking [`Lsn`], because the pinned fork implements
/// [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter) and changing a field's
/// type in the trait would break its compile. The distinctness is enforced
/// where the gate lives: an advertisement is recorded only as a [`WriterLsn`],
/// and the comparison is made only between two of them.
///
/// See mission `0977c` and RFC-0977's Rule F7.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WriterLsn(u64);

impl WriterLsn {
    /// A position the substrate says this node **holds** of a writer.
    #[must_use]
    pub const fn from_held_position(held_lsn: Lsn) -> Self {
        Self(held_lsn)
    }

    /// A watermark the writer itself advertised as its own tip.
    ///
    /// Only a number that is admissible as the named writer's own tip may come
    /// through here — a relay's cut and an echo of the requester's own number
    /// are refused before they reach the store.
    #[must_use]
    pub const fn from_writers_own_watermark(writer_lsn: Lsn) -> Self {
        Self(writer_lsn)
    }

    /// The position, as a plain number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for WriterLsn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "writer-lsn {}", self.0)
    }
}

/// A value in a row, as the reader holds it.
///
/// The trait boundary cannot speak in the substrate's own value type — the
/// substrate's types live behind the trait, and the trait is what the
/// substrate implements — so the value is stated here, in the smallest set
/// that covers what a replicated apply carries.
///
/// A value the substrate holds that this enum does not name is **not**
/// silently dropped: the substrate reports it, because a reader that cannot
/// state what it holds cannot claim to hold the writer's state.
///
/// See RFC-0978 §The requirements, R1 and R17.
#[derive(Clone, Debug, PartialEq)]
pub enum RowValue {
    /// The column holds no value.
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// A floating-point number.
    Float(f64),
    /// Text.
    Text(String),
    /// Bytes.
    Bytes(Vec<u8>),
}

impl RowValue {
    /// The value as text, when it is text.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            RowValue::Text(text) => Some(text.as_str()),
            _ => None,
        }
    }

    /// The value as an integer, when it is one.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            RowValue::Int(value) => Some(*value),
            _ => None,
        }
    }
}

/// Who wrote the row the reader holds.
///
/// The origin is the row's **provenance**: whether the row is one this node
/// wrote or one a peer wrote. It is what tells a destructive operation that
/// the row it would remove is the reader's own, and it is what a test reads
/// to know that a peer's write did not take the reader's row.
///
/// See RFC-0978 §The requirements, R12 and R22.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOrigin {
    /// This node wrote the row.
    Local,
    /// A peer wrote the row. The reader holds it; the reader did not write it.
    Peer,
}

/// The row the reader holds under a key.
///
/// This is the reader's own state, read **by key**: the answer to "what do
/// you hold here?" rather than "what do you hold at row number N?". The
/// distinction is the whole of RFC-0978's first requirement — over a table
/// whose key is the row number, the two questions have the same answer, and
/// a reader that installs a peer's row at the peer's row number passes every
/// vector the contract was written to catch.
///
/// See RFC-0978 §The requirements, R1 and R17.
#[derive(Clone, Debug, PartialEq)]
pub struct ReaderRow {
    /// The row's column values, in the table's column order.
    pub values: Vec<RowValue>,
    /// Who wrote the row.
    pub origin: RowOrigin,
    /// The writer epoch of the write that produced the installed version.
    /// Zero means "no writer's key".
    pub writer_epoch: WriterEpoch,
    /// The ordering key of the write that produced the installed version.
    /// Zero means "no writer's key".
    pub ordering_key: u64,
    /// Whether the row is deleted. A deleted row is a tombstone: the reader
    /// holds the fact that the row is gone, and that fact is a row's content.
    pub deleted: bool,
}

impl ReaderRow {
    /// The value of the column at `index`, when the row has one.
    pub fn value(&self, index: usize) -> Option<&RowValue> {
        self.values.get(index)
    }
}

/// A snapshot set to install into a live reader.
///
/// A set is the writer's snapshot of the tables it replicates, at **one
/// cut**. Every segment of the set carries that cut, and the cut is what
/// the reader advertises afterwards — never the writer's current position,
/// which is ahead of the snapshot and would make the reader claim a state
/// it does not hold.
///
/// See RFC-0978 §The requirements, R13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotSet {
    /// The segments of the set.
    pub segments: Vec<SnapshotSetSegment>,
    /// The cut every segment of the set shares.
    pub cut: Lsn,
    /// The writer the snapshot is the writer's.
    pub writer_epoch: WriterEpoch,
}

/// One segment of a [`SnapshotSet`].
///
/// The segment is the writer's **file**, and the reader cannot open a path
/// on the writer's machine: the segment travels as bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotSetSegment {
    /// The table the segment belongs to.
    pub table_id: TableId,
    /// The segment's ordinal position in the table's snapshot directory.
    pub segment_index: SegmentIndex,
    /// The raw, uncompressed segment payload.
    pub payload: Vec<u8>,
}

/// What a snapshot installation did.
///
/// See RFC-0978 §The requirements, R13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotInstallOutcome {
    /// The tables the set installed.
    pub tables: Vec<TableId>,
    /// The rows the set installed.
    pub rows: u64,
    /// The cut the reader's watermark names after the installation.
    ///
    /// This is the cut, and never the writer's current position: a reader
    /// that advertised a position above the snapshot would claim a state it
    /// does not hold.
    pub cut: Lsn,
}

/// The node's **own** writer: the epoch it writes under, and its watermark in
/// its own number space.
///
/// This is the only statement a node can make about where **it** is as a
/// writer, and it is what makes an advertisement admissible: a watermark is
/// only a watermark when the node that says it is the writer it names.
///
/// See RFC-0978 §The requirements, R17 and R29.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnWriter {
    /// The epoch this node writes under. Never zero: zero is reserved for
    /// "the writer whose name the reader does not know yet".
    pub writer_epoch: WriterEpoch,
    /// The node's own watermark, in **its own** number space — the same space
    /// [`WriterState::held_lsn`] is in, and not the file's LSN.
    ///
    /// The two counters are not the same counter. A node that relays another
    /// writer's entries takes slots in the file's LSN space, so a file-LSN
    /// watermark overshoots the node's true position as a writer. A gate that
    /// compared the two would read a behind node as level.
    ///
    /// See RFC-0978 §The requirements, R17 and R29.
    pub writer_lsn: Lsn,
}

/// What the reader holds of one writer.
///
/// This is the reader's own statement, and it is the substrate's half of
/// RFC-0978 R17: the reader states which writer LSN it holds, and says
/// whether it holds the writer's **state** there. The two are different
/// claims, and a reader that conflated them would advertise a completeness
/// it does not have.
///
/// See RFC-0978 §The requirements, R10 and R17.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriterState {
    /// The writer epoch this statement is about.
    pub writer_epoch: WriterEpoch,
    /// The last **contiguous** writer LSN the reader holds for this writer.
    /// This is the cut the reader can honestly claim to hold: it does not
    /// advance over a hole, so a reader with a hole states a cut below it
    /// rather than a state it does not have. An entry that can never be
    /// applied is **consumed** rather than held, and the cut moves over it:
    /// the position is not a hole the reader can fill.
    ///
    /// See RFC-0978 §The requirements, R10 and R27.
    pub held_lsn: Lsn,
    /// Whether the reader holds the writer's **state**, or only a **cut** of
    /// it.
    ///
    /// `false` means the reader's state is torn: it holds the cut below the
    /// hole, plus whatever fragment it applied above the hole, and not the
    /// writer's state itself.
    pub holds_state: bool,
}

/// A hole in a served WAL range: the LSNs the writer cannot serve.
///
/// A reader that loses an entry on the way out is as lossy as one that loses
/// it on the way in, so a hole in the log is reported as a hole and not
/// skipped. The extent is `None` when it is not known: the log stopped being
/// readable, and the reader has to find out where it starts again.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalGap {
    /// The first LSN of the hole.
    pub from_lsn: Lsn,
    /// The last LSN of the hole, when it is known.
    pub to_lsn: Option<Lsn>,
    /// Why the hole is there.
    pub reason: String,
}

/// The entries served for a WAL range, and the holes in it.
///
/// The range's entries and the range's gaps travel together: a peer that
/// receives the entries without the gaps cannot tell a short range from a
/// whole one.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, Default)]
pub struct WalRange {
    /// The writer epoch the entries belong to.
    ///
    /// The serving side names the number space the entries live in, so the
    /// reading side knows which writer's entries it is holding without
    /// parsing them.
    ///
    /// See RFC-0978 §The requirements, R17 and R19.
    pub writer_epoch: WriterEpoch,
    /// The entries, in the writer's order.
    pub entries: Vec<Vec<u8>>,
    /// The holes in the range.
    pub gaps: Vec<WalGap>,
}

impl WalRange {
    /// Whether the range has no hole in it.
    pub fn is_contiguous(&self) -> bool {
        self.gaps.is_empty()
    }
}

/// A served range of WAL entries, and the writer they belong to.
///
/// The entries travel verbatim, and the epoch beside them says whose they
/// are. The reading side does not parse the entries — the substrate does
/// that, and it is where the entry's format is known — so without the epoch
/// beside them the reading side would hold entries whose number space it
/// cannot name.
///
/// A range that spans **two** writers has no single epoch, and the serving
/// side refuses it rather than naming one of the two: a chunk that says
/// "writer E" and carries another writer's entries is a chunk that lies
/// about what it holds.
///
/// See RFC-0978 §The requirements, R17 and R19.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedRange {
    /// The writer epoch the entries belong to.
    pub writer_epoch: WriterEpoch,
    /// The entries, in the writer's order.
    pub entries: Vec<Vec<u8>>,
    /// The point the writer's run for this epoch **starts at**, when the
    /// writer knows one.
    ///
    /// A writer's log is truncated: it cannot serve the entries it no
    /// longer holds. A reader that opened its run at the first key it
    /// received would then claim the writer's whole state at that key — a
    /// state the writer itself can no longer produce. So the writer
    /// **publishes** where its run starts, and the reader opens its run
    /// there: the keys below are the writer's history, not the reader's
    /// holes, and the keys between the opening and the first entry the
    /// reader received are holes the reader must still fill.
    ///
    /// `None` means the writer named no starting point — a writer whose
    /// whole run is present, or one that does not know. The reader that
    /// gets `None` opens its run at the first key it received, which is
    /// what it did before, and which is honest only for a writer whose log
    /// is whole.
    ///
    /// See RFC-0978 §The requirements, R23.
    pub published_start: Option<u64>,
}

/// What a batch apply that applied every entry of the batch did.
///
/// The count is here so that a caller can say what the batch did without
/// counting the entries itself: the batch's length is the caller's to know,
/// but the count the substrate applied is the substrate's to state.
///
/// See RFC-0978 §The requirements, R11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchApplyOutcome {
    /// How many entries of the batch were applied.
    pub applied: u32,
}

/// Why a batch apply stopped where it did.
///
/// A batch is applied all-or-nothing, or the applied prefix ends exactly at
/// the first failure and the watermark sits at that boundary. Either way the
/// partial apply has to be **detectable**: a reader that applied two entries
/// of three and then said nothing is a reader whose state nobody can reason
/// about. This says how much was applied, which entry failed, and why.
///
/// See RFC-0978 §The requirements, R11.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchApplyFailure {
    /// How many entries were applied before the failure.
    pub applied: u32,
    /// The index, within the batch, of the entry that failed.
    pub failed_at: u32,
    /// Why it failed.
    pub error: SyncError,
}

impl BatchApplyFailure {
    /// The writer key the watermark sits at, when the batch's entries carry
    /// one and the boundary is known.
    ///
    /// The boundary is the last entry that was applied: the watermark sits
    /// there and not below it, and not above it either — the entry that failed
    /// was not applied, so the reader does not hold it.
    pub fn boundary(&self) -> Option<u32> {
        if self.applied == 0 {
            None
        } else {
            Some(self.applied - 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_alias_sizes() {
        assert_eq!(std::mem::size_of::<Lsn>(), 8);
        assert_eq!(std::mem::size_of::<MissionId>(), 32);
        assert_eq!(std::mem::size_of::<NodeId>(), 32);
        assert_eq!(std::mem::size_of::<TableId>(), 4);
        assert_eq!(std::mem::size_of::<SegmentIndex>(), 4);
        assert_eq!(std::mem::size_of::<WriterEpoch>(), 8);
    }

    #[test]
    fn a_writer_state_carries_its_epoch_and_its_two_claims() {
        // The epoch is part of the statement: the same LSN means different
        // things in different writers' number spaces.
        let state = WriterState {
            writer_epoch: 7,
            held_lsn: 4,
            holds_state: false,
        };
        assert_eq!(state.writer_epoch, 7);
        assert_eq!(state.held_lsn, 4);
        assert!(!state.holds_state);
    }
}
