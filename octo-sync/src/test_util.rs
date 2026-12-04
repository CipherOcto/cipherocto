//! Test utilities for the octo-sync crate.
//!
//! Provides [`MockAdapter`], an in-memory implementation of
//! [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter) for unit tests.
//!
//! The MockAdapter is **always** built in test mode (i.e., the module is gated on
//! `#[cfg(any(test, feature = "test-util"))]`). The `test-util` feature flag is
//! intended for downstream crates (e.g., the cipherocto sync engine) that want to
//! depend on `octo-sync` with the MockAdapter enabled in their test builds.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::adapter::{DatabaseSyncAdapter, SnapshotSegment};
use crate::error::SyncError;
use crate::types::{
    BatchApplyFailure, BatchApplyOutcome, Lsn, MissionId, NodeId, OwnWriter, ReaderRow, RowValue,
    SegmentIndex, ServedRange, SnapshotInstallOutcome, SnapshotSet, TableId, WalRange, WriterEpoch,
    WriterState,
};

/// In-memory implementation of [`DatabaseSyncAdapter`] for unit tests.
///
/// Stores:
/// - WAL entries: `Vec<(Lsn, Vec<u8>)>`, in insertion order. `read_wal_range`
///   returns entries with LSN in `[from, to]` and `>= current_high_watermark - evicted_below`.
/// - Snapshots: `HashMap<(TableId, SegmentIndex), Vec<u8>>`.
/// - LSN counter: `AtomicU64`, incremented on every `apply_wal_entry` and read by
///   `current_lsn` and `read_wal_range`.
/// - Pause flag: `AtomicBool`, toggled by `set_paused`.
/// - Identity: `MissionId` and `NodeId` (set at construction).
///
/// Concurrency: all mutable state is behind `parking_lot::Mutex` or atomics.
/// The struct is `Send + Sync` (suitable for the trait object).
#[derive(Debug, Clone)]
pub struct MockAdapter {
    inner: Arc<MockAdapterInner>,
}

#[derive(Debug)]
struct MockAdapterInner {
    /// WAL entries in insertion order. Each entry is `(lsn, encoded_bytes)`.
    wal: Mutex<Vec<(Lsn, Vec<u8>)>>,
    /// The highest LSN that has been applied via `apply_wal_entry`. Used as the
    /// "current_lsn" value and as the upper bound for `read_wal_range` consistency.
    current_lsn: AtomicU64,
    /// Per-table, per-segment-index snapshot payloads.
    snapshots: Mutex<HashMap<(TableId, SegmentIndex), Vec<u8>>>,
    /// The writer state the reader holds, per writer epoch. A writer that is
    /// not in this map is one the reader holds nothing of at all.
    writer_states: Mutex<HashMap<WriterEpoch, WriterState>>,
    /// The hold's contiguity, **separately** from `holds_state`: the mock does
    /// not conflate them, because the real substrate does not.
    contiguity: Mutex<HashMap<WriterEpoch, bool>>,
    /// The node's **own** writer, when a test says this node is a writer.
    ///
    /// Deliberately separate from `writer_states`: that map is what this node
    /// *holds* of writers, and this is what this node *is*. A node can hold
    /// another writer's entries without being a writer, and a mock that
    /// derived one from the other would hide exactly the distinction an
    /// advertisement's admissibility rests on.
    own_writer: Mutex<Option<OwnWriter>>,
    /// Pause flag.
    paused: AtomicBool,
    /// The key the entries are authenticated with, when a test says so.
    integrity_key: Mutex<Option<[u8; 32]>>,
    /// The writer epoch the served entries belong to.
    ///
    /// The mock serves one writer's entries, and a test says which writer
    /// that is.
    served_epoch: Mutex<WriterEpoch>,
    /// The index of the entry a batch apply fails on, when a test says so.
    ///
    /// The mock's single-entry apply never fails, because the mock does not
    /// parse entries. A test that needs a batch to stop at a boundary says
    /// which entry fails here.
    fail_at: Mutex<Option<usize>>,
    /// The rows the reader holds, keyed by the table and the key's values.
    ///
    /// The mock does not parse entries, so it cannot derive a row from one.
    /// A test that needs the reader to hold a row says so here.
    ///
    /// The key is a **signature**, not the values themselves: a value may be
    /// a float, and a float is neither `Eq` nor `Hash`, and the mock's map
    /// needs a key it can hash.
    reader_rows: Mutex<HashMap<(TableId, String), ReaderRow>>,
    /// The cut of the last snapshot the reader installed.
    installed_cut: Mutex<Option<Lsn>>,
    /// The attested opening the reader was given, if any.
    writer_starts: Mutex<Option<(WriterEpoch, u64)>>,
    /// Identity.
    mission_id: MissionId,
    node_id: NodeId,
}

impl MockAdapter {
    /// Create a new `MockAdapter` with the given identity.
    ///
    /// The mission_id and node_id MUST be 32 bytes each.
    pub fn new(mission_id: MissionId, node_id: NodeId) -> Self {
        Self {
            inner: Arc::new(MockAdapterInner {
                wal: Mutex::new(Vec::new()),
                current_lsn: AtomicU64::new(0),
                snapshots: Mutex::new(HashMap::new()),
                writer_states: Mutex::new(HashMap::new()),
                contiguity: Mutex::new(HashMap::new()),
                own_writer: Mutex::new(None),
                paused: AtomicBool::new(false),
                fail_at: Mutex::new(None),
                reader_rows: Mutex::new(HashMap::new()),
                installed_cut: Mutex::new(None),
                writer_starts: Mutex::new(None),
                integrity_key: Mutex::new(None),
                served_epoch: Mutex::new(1),
                mission_id,
                node_id,
            }),
        }
    }

    /// Test-only helper: append a WAL entry with the given LSN and bytes.
    ///
    /// This bypasses the trait's `apply_wal_entry` (which only sets the LSN and
    /// stores the entry) and lets tests pre-populate the WAL. Useful for testing
    /// the cipherocto sync engine's `read_wal_range` behavior.
    pub fn append_wal_entry(&self, lsn: Lsn, entry: Vec<u8>) {
        let mut wal = self.inner.wal.lock();
        wal.push((lsn, entry));
        // Advance the current_lsn counter
        let prev = self.inner.current_lsn.load(Ordering::SeqCst);
        if lsn > prev {
            self.inner.current_lsn.store(lsn, Ordering::SeqCst);
        }
    }

    /// Test-only helper: count WAL entries currently in the mock.
    pub fn wal_entry_count(&self) -> usize {
        self.inner.wal.lock().len()
    }

    /// Test-only helper: insert a snapshot segment.
    pub fn put_snapshot(&self, table_id: TableId, segment_index: SegmentIndex, payload: Vec<u8>) {
        self.inner
            .snapshots
            .lock()
            .insert((table_id, segment_index), payload);
    }

    /// Test-only helper: read the pause flag.
    pub fn is_paused(&self) -> bool {
        self.inner.paused.load(Ordering::SeqCst)
    }

    /// Test-only helper: record the writer state the reader holds.
    ///
    /// The mock's `apply_wal_entry` does not parse entries, so it cannot
    /// derive a writer's state from them. A test that needs the reader to
    /// hold a writer's state says so here.
    pub fn set_held_writer_state(&self, state: WriterState) {
        self.inner
            .writer_states
            .lock()
            .insert(state.writer_epoch, state);
    }

    /// Set whether the hold of a writer is unbroken.
    ///
    /// This is deliberately **separate** from `set_held_writer_state`: a hold can
    /// be unbroken while `holds_state` is false, because nothing attests an
    /// opening. A mock that derived one from the other would hide exactly the
    /// conflation this method exists to break.
    pub fn set_held_writer_contiguity(&self, writer_epoch: WriterEpoch, contiguous: bool) {
        self.inner
            .contiguity
            .lock()
            .insert(writer_epoch, contiguous);
    }

    /// Set the node's **own** writer, or clear it with `None`.
    ///
    /// `None` means this node is not a writer at all — it has no run of its
    /// own and therefore no watermark to advertise, which is a different
    /// statement from a writer that has not written anything yet.
    pub fn set_own_writer(&self, own: Option<OwnWriter>) {
        *self.inner.own_writer.lock() = own;
    }

    /// Test-only helper: the key the adapter authenticates the entries with.
    pub fn integrity_key(&self) -> Option<[u8; 32]> {
        *self.inner.integrity_key.lock()
    }

    /// Test-only helper: the writer epoch the served entries belong to.
    ///
    /// A test says which writer the mock serves, so the session's per-peer
    /// binding can be exercised.
    pub fn set_served_epoch(&self, epoch: WriterEpoch) {
        *self.inner.served_epoch.lock() = epoch;
    }

    /// Test-only helper: the attested opening the reader was given.
    ///
    /// The opening is what a caller checks: the run opens where the writer
    /// said it opens, and not where the reader first received an entry.
    pub fn writer_start(&self) -> Option<(WriterEpoch, u64)> {
        *self.inner.writer_starts.lock()
    }

    /// Test-only helper: the cut of the last snapshot the reader installed.
    ///
    /// The cut is what a caller checks: the watermark the reader advertises
    /// after an installation is the cut, and never the writer's current
    /// position.
    pub fn installed_cut(&self) -> Option<Lsn> {
        *self.inner.installed_cut.lock()
    }

    /// Test-only helper: make the batch apply fail on the entry at this index.
    ///
    /// The index is the position within the batch, so a test can say "the
    /// third entry fails" and then check that the first two were applied and
    /// that the fourth was not.
    pub fn set_batch_failure_at(&self, index: Option<usize>) {
        *self.inner.fail_at.lock() = index;
    }

    /// Test-only helper: say that the reader holds a row under a key.
    ///
    /// The mock's apply does not parse entries, so it cannot know what the
    /// reader holds. A test that needs the reader's state says so here, and
    /// the reader-state read answers from it.
    pub fn put_reader_row(&self, table_id: TableId, key_values: Vec<RowValue>, row: ReaderRow) {
        self.inner
            .reader_rows
            .lock()
            .insert((table_id, key_signature(&key_values)), row);
    }
}

/// The signature of a key's values, for the mock's row map.
///
/// A key's values are hashed into one string, because a value may be a
/// float and a float is neither `Eq` nor `Hash`. The signature is only ever
/// compared with another signature of the same values, so the encoding does
/// not have to be reversible — it has to be **total**, so that two
/// different keys do not collide into one row.
fn key_signature(values: &[RowValue]) -> String {
    let mut signature = String::new();
    for value in values {
        match value {
            RowValue::Null => signature.push_str("null\u{1}"),
            RowValue::Bool(value) => signature.push_str(&format!("bool:{value}\u{1}")),
            RowValue::Int(value) => signature.push_str(&format!("int:{value}\u{1}")),
            RowValue::Float(value) => signature.push_str(&format!("float:{value}\u{1}")),
            RowValue::Text(value) => {
                signature.push_str(&format!("text:{}:{value}\u{1}", value.len()))
            }
            RowValue::Bytes(value) => {
                signature.push_str(&format!("bytes:{}:", value.len()));
                for byte in value {
                    signature.push_str(&format!("{byte:02x}"));
                }
                signature.push('\u{1}');
            }
        }
    }
    signature
}

impl DatabaseSyncAdapter for MockAdapter {
    fn read_wal_range(
        &self,
        writer_epoch: WriterEpoch,
        from_lsn: Lsn,
        to_lsn: Lsn,
    ) -> Result<ServedRange, SyncError> {
        if from_lsn > to_lsn {
            return Err(SyncError::InvalidLsnRange {
                from: from_lsn,
                to: to_lsn,
            });
        }
        let served_epoch = *self.inner.served_epoch.lock();
        // The mock holds one writer's entries. A request for another writer
        // is answered with an empty range that **names** that writer: the
        // peer says which writer it is about, and that it has nothing of it.
        let epoch = if writer_epoch == 0 {
            served_epoch
        } else {
            writer_epoch
        };
        if epoch != served_epoch {
            return Ok(ServedRange {
                published_start: None,
                writer_epoch: epoch,
                entries: Vec::new(),
            });
        }
        let wal = self.inner.wal.lock();
        let entries = wal
            .iter()
            .filter(|(lsn, _)| *lsn >= from_lsn && *lsn <= to_lsn)
            .map(|(_, entry)| entry.clone())
            .collect();
        Ok(ServedRange {
            published_start: None,
            writer_epoch: epoch,
            entries,
        })
    }

    fn read_wal_range_with_gaps(
        &self,
        writer_epoch: WriterEpoch,
        from_lsn: Lsn,
        to_lsn: Lsn,
    ) -> Result<WalRange, SyncError> {
        let served = self.read_wal_range(writer_epoch, from_lsn, to_lsn)?;
        Ok(WalRange {
            writer_epoch: served.writer_epoch,
            entries: served.entries,
            gaps: Vec::new(),
        })
    }

    fn current_lsn(&self) -> Result<Lsn, SyncError> {
        Ok(self.inner.current_lsn.load(Ordering::SeqCst))
    }

    fn apply_wal_entry(&self, entry: &[u8]) -> Result<(), SyncError> {
        // The MockAdapter doesn't parse the entry; it just records it. The next
        // LSN is current_lsn + 1.
        let lsn = self.inner.current_lsn.fetch_add(1, Ordering::SeqCst) + 1;
        self.inner.wal.lock().push((lsn, entry.to_vec()));
        Ok(())
    }

    fn set_integrity_key(&self, key: [u8; 32]) -> Result<(), SyncError> {
        *self.inner.integrity_key.lock() = Some(key);
        Ok(())
    }

    fn apply_wal_entry_from(
        &self,
        _peer: &crate::identity::SyncPeerId,
        entry: &[u8],
    ) -> Result<(), SyncError> {
        // The mock does not parse the entry, and it keeps no window keyed by
        // a writer's epoch, so there is nothing to bind: the peer-aware path
        // is the same path.
        self.apply_wal_entry(entry)
    }

    fn apply_wal_entries(
        &self,
        entries: &[Vec<u8>],
    ) -> Result<BatchApplyOutcome, BatchApplyFailure> {
        // The batch stops exactly at the first failure: the entries after it
        // are not applied, and the count says how much of the batch the
        // reader holds.
        let fail_at = *self.inner.fail_at.lock();
        for (index, entry) in entries.iter().enumerate() {
            if fail_at == Some(index) {
                return Err(BatchApplyFailure {
                    applied: index as u32,
                    failed_at: index as u32,
                    error: SyncError::WalAppendFail {
                        reason: format!("the mock was told to fail at entry {index}"),
                    },
                });
            }
            if let Err(error) = self.apply_wal_entry(entry) {
                return Err(BatchApplyFailure {
                    applied: index as u32,
                    failed_at: index as u32,
                    error,
                });
            }
        }
        Ok(BatchApplyOutcome {
            applied: entries.len() as u32,
        })
    }

    fn read_snapshot_segment(
        &self,
        table_id: TableId,
        segment_index: SegmentIndex,
    ) -> Result<Option<SnapshotSegment>, SyncError> {
        let snapshots = self.inner.snapshots.lock();
        let payload = snapshots.get(&(table_id, segment_index)).cloned();
        Ok(payload.map(|p| SnapshotSegment {
            table_id,
            segment_index,
            payload: p,
            lsn_watermark: self.inner.current_lsn.load(Ordering::SeqCst),
        }))
    }

    fn write_snapshot_segment(
        &self,
        table_id: TableId,
        segment_index: SegmentIndex,
        payload: &[u8],
    ) -> Result<(), SyncError> {
        self.inner
            .snapshots
            .lock()
            .insert((table_id, segment_index), payload.to_vec());
        Ok(())
    }

    fn regenerate_snapshot(&self, table_id: TableId) -> Result<u32, SyncError> {
        let snapshots = self.inner.snapshots.lock();
        let count = snapshots.keys().filter(|(t, _)| *t == table_id).count() as u32;
        Ok(count)
    }

    fn set_paused(&self, paused: bool) -> Result<(), SyncError> {
        self.inner.paused.store(paused, Ordering::SeqCst);
        Ok(())
    }

    fn held_writer_state(
        &self,
        writer_epoch: WriterEpoch,
    ) -> Result<Option<WriterState>, SyncError> {
        Ok(self.inner.writer_states.lock().get(&writer_epoch).copied())
    }

    fn held_writer_is_contiguous(
        &self,
        writer_epoch: WriterEpoch,
    ) -> Result<Option<bool>, SyncError> {
        Ok(self.inner.contiguity.lock().get(&writer_epoch).copied())
    }

    fn own_writer(&self) -> Result<Option<OwnWriter>, SyncError> {
        Ok(*self.inner.own_writer.lock())
    }

    fn held_writers(&self) -> Result<Vec<WriterState>, SyncError> {
        let mut writers: Vec<WriterState> =
            self.inner.writer_states.lock().values().copied().collect();
        writers.sort_by_key(|writer| writer.writer_epoch);
        Ok(writers)
    }

    fn reader_row(
        &self,
        table_id: TableId,
        key_values: &[RowValue],
    ) -> Result<Option<ReaderRow>, SyncError> {
        Ok(self
            .inner
            .reader_rows
            .lock()
            .get(&(table_id, key_signature(key_values)))
            .cloned())
    }

    fn install_snapshot(&self, set: &SnapshotSet) -> Result<SnapshotInstallOutcome, SyncError> {
        // The mock holds no rows, so it cannot install a snapshot's rows.
        // It records the **cut**, because the cut is what a caller checks:
        // the watermark the reader advertises afterwards is the cut, and
        // never the writer's current position.
        *self.inner.installed_cut.lock() = Some(set.cut);
        Ok(SnapshotInstallOutcome {
            tables: set
                .segments
                .iter()
                .map(|segment| segment.table_id)
                .collect(),
            rows: 0,
            cut: set.cut,
        })
    }

    fn note_writer_start(&self, writer_epoch: WriterEpoch, start: u64) -> Result<(), SyncError> {
        // The mock records the opening, because the opening is what a
        // caller checks: the run opens where the writer said it opens.
        *self.inner.writer_starts.lock() = Some((writer_epoch, start));
        Ok(())
    }

    fn mission_id(&self) -> Result<MissionId, SyncError> {
        Ok(self.inner.mission_id)
    }

    fn node_id(&self) -> Result<NodeId, SyncError> {
        Ok(self.inner.node_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_identity() -> (MissionId, NodeId) {
        let mut mid = [0u8; 32];
        mid[0] = 0xAB;
        let mut nid = [0u8; 32];
        nid[0] = 0xCD;
        (mid, nid)
    }

    #[test]
    fn read_wal_range_with_gaps_carries_the_range_and_its_holes() {
        // The entries and the holes travel together: a peer that receives
        // the entries without the gaps cannot tell a short range from a whole
        // one.
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        a.append_wal_entry(1, b"entry1".to_vec());
        a.append_wal_entry(2, b"entry2".to_vec());

        let r = a.read_wal_range_with_gaps(0, 1, 2).unwrap();
        assert_eq!(r.entries.len(), 2);
        assert!(r.gaps.is_empty());
        assert!(r.is_contiguous());

        // An invalid range is refused, exactly as the plain read refuses it.
        assert!(matches!(
            a.read_wal_range_with_gaps(0, 3, 2),
            Err(SyncError::InvalidLsnRange { from: 3, to: 2 })
        ));
    }

    #[test]
    fn read_wal_range_filters_by_lsn() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        a.append_wal_entry(1, b"entry1".to_vec());
        a.append_wal_entry(2, b"entry2".to_vec());
        a.append_wal_entry(3, b"entry3".to_vec());

        let r = a.read_wal_range(0, 1, 2).unwrap();
        assert_eq!(r.entries.len(), 2);
        assert_eq!(r.entries[0], b"entry1");
        assert_eq!(r.entries[1], b"entry2");
        // The range names the writer it belongs to.
        assert_eq!(r.writer_epoch, 1);
    }

    #[test]
    fn read_wal_range_invalid_returns_err() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        let err = a.read_wal_range(0, 5, 2).unwrap_err();
        assert_eq!(err, SyncError::InvalidLsnRange { from: 5, to: 2 });
    }

    #[test]
    fn current_lsn_tracks_apply() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        assert_eq!(a.current_lsn().unwrap(), 0);
        a.apply_wal_entry(b"x").unwrap();
        assert_eq!(a.current_lsn().unwrap(), 1);
        a.apply_wal_entry(b"y").unwrap();
        assert_eq!(a.current_lsn().unwrap(), 2);
    }

    #[test]
    fn apply_then_read_wal_round_trip() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        a.apply_wal_entry(b"hello").unwrap();
        a.apply_wal_entry(b"world").unwrap();
        let served = a.read_wal_range(0, 1, 2).unwrap();
        assert_eq!(served.entries.len(), 2);
        assert_eq!(served.entries[0], b"hello");
        assert_eq!(served.entries[1], b"world");
    }

    #[test]
    fn read_snapshot_segment_returns_none_for_missing() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        let r = a.read_snapshot_segment(42, 7).unwrap();
        assert!(r.is_none());
    }

    #[test]
    fn write_then_read_snapshot_segment() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        a.put_snapshot(42, 7, b"segment-payload".to_vec());
        let r = a.read_snapshot_segment(42, 7).unwrap().unwrap();
        assert_eq!(r.table_id, 42);
        assert_eq!(r.segment_index, 7);
        assert_eq!(r.payload, b"segment-payload");
    }

    #[test]
    fn set_paused_toggles_flag() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        assert!(!a.is_paused());
        a.set_paused(true).unwrap();
        assert!(a.is_paused());
        a.set_paused(false).unwrap();
        assert!(!a.is_paused());
    }

    #[test]
    fn identity_methods_return_constructor_values() {
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        assert_eq!(a.mission_id().unwrap(), mid);
        assert_eq!(a.node_id().unwrap(), nid);
    }

    #[test]
    fn the_reader_records_the_attested_opening_of_a_run() {
        // The opening is what the writer published, and the reader's run
        // opens there — not where the reader first received an entry. A
        // reader that opened at the first entry it received would tell the
        // peer it holds the writer's whole state at that key, and a writer
        // whose log was truncated can no longer produce that state.
        //
        // See RFC-0978 §The requirements, R23.
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);

        assert_eq!(a.writer_start(), None, "no opening yet");
        a.note_writer_start(7, 500).expect("the opening is taken");
        assert_eq!(
            a.writer_start(),
            Some((7, 500)),
            "the reader holds the opening the writer published"
        );
    }

    #[test]
    fn the_reader_states_the_row_it_holds_under_a_key() {
        // The reader's own state, read **by key**. The key is the question:
        // a reader that could only be asked by row number could not say
        // which rows it holds, and the contract's vectors would be
        // unanswerable.
        //
        // See RFC-0978 §The requirements, R1 and R17.
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);

        let key = vec![RowValue::Text("alice".to_string())];
        a.put_reader_row(
            7,
            key.clone(),
            ReaderRow {
                values: vec![RowValue::Text("alice".to_string()), RowValue::Int(1)],
                origin: crate::types::RowOrigin::Peer,
                writer_epoch: 3,
                ordering_key: 11,
                deleted: false,
            },
        );

        let row = a.reader_row(7, &key).unwrap().expect("the row is held");
        assert_eq!(row.values.len(), 2);
        assert_eq!(row.value(0), Some(&RowValue::Text("alice".to_string())));
        assert_eq!(row.ordering_key, 11);
        assert_eq!(row.origin, crate::types::RowOrigin::Peer);

        // A key the reader holds nothing under is not a row: it is the
        // absence of one, and the two are different answers.
        assert_eq!(
            a.reader_row(7, &[RowValue::Text("bob".to_string())])
                .unwrap(),
            None
        );
        // And so is a key in a table the reader does not have.
        assert_eq!(a.reader_row(8, &key).unwrap(), None);
    }

    #[test]
    fn a_writer_the_reader_holds_nothing_of_is_absent() {
        // A writer the reader has never seen an entry from is not a writer it
        // holds a cut of. The two are different statements, and conflating
        // them would let an empty reader claim to hold a writer's state.
        //
        // See RFC-0978 §The requirements, R17.
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        assert_eq!(a.held_writer_state(7).unwrap(), None);
    }

    #[test]
    fn the_statement_says_whether_the_state_is_held() {
        // A reader that holds a cut of a writer's state says so: it reports
        // the cut it holds and that it does not hold the state itself. The
        // two travel together, because a reader that reported the cut alone
        // would let a peer read it as completeness.
        //
        // See RFC-0978 §The requirements, R10 and R17.
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);

        a.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 4,
            holds_state: false,
        });
        let state = a.held_writer_state(7).unwrap().expect("the writer is held");
        assert_eq!(state.writer_epoch, 7);
        assert_eq!(state.held_lsn, 4);
        assert!(
            !state.holds_state,
            "a reader whose run is torn by a hole must not claim to hold the state"
        );

        // And a reader that holds the whole run says that instead.
        a.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 9,
            holds_state: true,
        });
        let state = a.held_writer_state(7).unwrap().expect("the writer is held");
        assert_eq!(state.held_lsn, 9);
        assert!(state.holds_state);

        // A different writer is a different statement.
        assert_eq!(a.held_writer_state(8).unwrap(), None);
    }

    #[test]
    fn mock_is_send_and_sync() {
        // Compile-time check: MockAdapter can be shared across threads.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MockAdapter>();
        let (mid, nid) = sample_identity();
        let a = MockAdapter::new(mid, nid);
        // Use it as a trait object to exercise the 'static bound.
        let _boxed: Box<dyn DatabaseSyncAdapter> = Box::new(a);
    }
}
