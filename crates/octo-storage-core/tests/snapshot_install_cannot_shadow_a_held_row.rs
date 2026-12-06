//! Whether a snapshot install can remove or shadow a row the reader already
//! holds — the shadow half of RFC-0957-A2's R18, and the whole of D12.
//!
//! The tree records this route as blocked: `revocation_proofs.rs`'s TV-0977-9
//! carries a `TODO(mission 0977b)` and a blocked reason saying "the reader has
//! no public path that installs a snapshot segment into a live reader and
//! advances its watermark to the snapshot's cut". **That is no longer true.**
//! `DatabaseSyncAdapter::install_snapshot` exists and TV-0978-12 proves a
//! snapshot installs into a live reader and sets its watermark to the cut.
//!
//! So the question this file answers is not whether the route exists — it does —
//! but what it does to a row the reader already holds. A revocation row that a
//! snapshot could remove or shadow is a capability that revives, which is the
//! one outcome RFC-0977's Rule L1 and A2's R13a exist to prevent.
//!
//! **The answer is that an older snapshot install does not remove a held row.**
//! Installing a set at an earlier cut succeeds and reports that cut, and the
//! rows the reader already holds from a later cut are still there. The install
//! is a merge, not a replace.
//!
//! **What does regress is the advertised cut, and that is recorded here rather
//! than passed over.** After re-installing the older set the reader holds a row
//! from cut 6 while advertising cut 4. No row is lost, so R18's shadow half
//! holds — but a reader that under-reports its own position is a separate
//! anomaly, and it is asserted here so it cannot be discovered later by
//! accident.

use std::path::Path;
use std::sync::Arc;

use octo_sync::adapter::{DatabaseSyncAdapter, SnapshotSegment};
use octo_sync::types::{MissionId, NodeId, RowValue, SnapshotSet, SnapshotSetSegment, WriterEpoch};
use stoolap::sync_adapter::{table_id_for_name, SyncConfig};

const TABLE: &str = "users";
const WRITER: WriterEpoch = 7;
const TEST_KEY: [u8; 32] = [0x5Au8; 32];

fn mission_id() -> MissionId {
    [0xABu8; 32]
}

fn node_id() -> NodeId {
    [0xCDu8; 32]
}

fn node(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    let dsn = format!("file://{}/{}", dir.display(), name);
    let (db, adapter) =
        stoolap::Database::open_with_sync(&dsn, SyncConfig::new(mission_id(), node_id()))
            .expect("the node opens");
    adapter
        .set_integrity_key(TEST_KEY)
        .expect("the integrity key is set");
    (db, adapter)
}

fn reader(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    let (db, adapter) = node(dir, name);
    db.execute("CREATE TABLE users (id TEXT PRIMARY KEY, name TEXT)", ())
        .expect("the reader's table is created");
    (db, adapter)
}

fn holds(adapter: &Arc<dyn DatabaseSyncAdapter>, key: &str) -> bool {
    adapter
        .reader_row(table_id_for_name(TABLE), &[RowValue::Text(key.to_string())])
        .unwrap_or_else(|e| panic!("the reader's state must be readable: {e}"))
        .is_some()
}

fn one_segment_set(index: u32, payload: Vec<u8>, cut: u64) -> SnapshotSet {
    SnapshotSet {
        segments: vec![SnapshotSetSegment {
            table_id: table_id_for_name(TABLE),
            segment_index: index,
            payload,
        }],
        cut,
        writer_epoch: WRITER,
    }
}

/// A writer with two generations of snapshot, and a reader that installs the
/// newer one and is then handed the older one.
///
/// The reader's `Database` handle is held for the fixture's lifetime: dropping
/// it closes the engine, and the adapter then answers `BackendNotReady`. The
/// temp dir is declared **last** so it outlives both databases — fields drop in
/// declaration order.
struct Fixture {
    _reader_db: stoolap::Database,
    reader: Arc<dyn DatabaseSyncAdapter>,
    older: SnapshotSegment,
    newer: SnapshotSegment,
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = reader(dir.path(), "writer.db");

    writer_db
        .execute("INSERT INTO users VALUES ('alice', 'first')", ())
        .expect("write alice");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("snapshot at the first cut");

    writer_db
        .execute("INSERT INTO users VALUES ('bob', 'second')", ())
        .expect("write bob");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("snapshot at the second cut");

    let older = writer
        .read_snapshot_segment(table_id_for_name(TABLE), 0)
        .expect("read segment 0")
        .expect("segment 0 exists");
    let newer = writer
        .read_snapshot_segment(table_id_for_name(TABLE), 1)
        .expect("read segment 1")
        .expect("segment 1 exists");

    let (reader_db, rd) = reader(dir.path(), "reader.db");
    Fixture {
        _reader_db: reader_db,
        reader: rd,
        older,
        newer,
        _dir: dir,
    }
}

#[test]
fn a_snapshot_set_shares_one_cut_and_refuses_a_mixed_set() {
    let f = fixture();
    // The two segments carry different cuts, and the substrate refuses a set
    // whose segments disagree — so a partial or stitched set cannot be used to
    // assemble a state the writer never published.
    let mixed = f.reader.install_snapshot(&SnapshotSet {
        segments: vec![
            SnapshotSetSegment {
                table_id: table_id_for_name(TABLE),
                segment_index: 0,
                payload: f.older.payload.clone(),
            },
            SnapshotSetSegment {
                table_id: table_id_for_name(TABLE),
                segment_index: 1,
                payload: f.newer.payload.clone(),
            },
        ],
        cut: f.newer.lsn_watermark,
        writer_epoch: WRITER,
    });
    let err = format!("{mixed:?}");
    assert!(
        err.contains("SchemaDrift") || err.contains("share one cut"),
        "a set whose segments carry different cuts must be refused: {err}"
    );
}

#[test]
fn installing_an_older_snapshot_does_not_remove_a_row_the_reader_holds() {
    let f = fixture();

    // The reader takes the older set, then the newer one.
    f.reader
        .install_snapshot(&one_segment_set(
            0,
            f.older.payload.clone(),
            f.older.lsn_watermark,
        ))
        .expect("the older set installs");
    assert!(holds(&f.reader, "alice"), "the older set carries alice");
    assert!(!holds(&f.reader, "bob"), "the older set does not carry bob");

    f.reader
        .install_snapshot(&one_segment_set(
            1,
            f.newer.payload.clone(),
            f.newer.lsn_watermark,
        ))
        .expect("the newer set installs");
    assert!(holds(&f.reader, "alice"), "alice survives the newer set");
    assert!(holds(&f.reader, "bob"), "the newer set adds bob");

    // The decisive step: the reader is handed the OLDER set again. If a
    // snapshot could remove or shadow a row the reader already holds, bob —
    // the stand-in for a revocation row — would be gone here.
    let outcome = f
        .reader
        .install_snapshot(&one_segment_set(
            0,
            f.older.payload.clone(),
            f.older.lsn_watermark,
        ))
        .expect("the older set installs again");

    assert!(
        holds(&f.reader, "bob"),
        "installing an older snapshot must NOT remove a row the reader already \
         holds — that is the whole of R18's shadow half, and a revocation row a \
         snapshot could remove is a capability that revives"
    );
    assert!(holds(&f.reader, "alice"), "alice is still held");

    // The install is a merge, not a replace: it reports what IT carried, which
    // is one row, while the reader's state is unchanged at two.
    assert_eq!(
        outcome.rows, 1,
        "the outcome reports the rows this set carried, not the reader's total"
    );
}

#[test]
fn an_older_snapshot_install_regresses_the_advertised_cut() {
    let f = fixture();
    f.reader
        .install_snapshot(&one_segment_set(
            1,
            f.newer.payload.clone(),
            f.newer.lsn_watermark,
        ))
        .expect("the newer set installs");

    let regressed = f
        .reader
        .install_snapshot(&one_segment_set(
            0,
            f.older.payload.clone(),
            f.older.lsn_watermark,
        ))
        .expect("the older set installs");

    // Recorded rather than passed over. No row is lost, so R18's shadow half
    // holds; but the reader now advertises an earlier cut while holding a row
    // from a later one. A reader that under-reports its own position is a
    // distinct anomaly from one that loses a revocation, and it is pinned here
    // so it cannot be found later by accident.
    assert_eq!(
        regressed.cut, f.older.lsn_watermark,
        "the reader advertises the older cut after the older install"
    );
    assert!(
        regressed.cut < f.newer.lsn_watermark,
        "the advertised cut went backwards"
    );
    assert!(
        holds(&f.reader, "bob"),
        "and yet the row from the later cut is still held"
    );
}
