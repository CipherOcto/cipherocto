//! Does `APPEND ONLY` constrain a snapshot install?
//!
//! `snapshot_install_cannot_shadow_a_held_row.rs` establishes the substrate's
//! behaviour on a **plain** table: a snapshot set shares one cut, and an older
//! install does not remove a row the reader already holds. That is why
//! RFC-0957-A2's R18 may not need implementing.
//!
//! **It is not a proof about `revocation_events`, because `revocation_events`
//! is not a plain table.** It is declared `APPEND ONLY`, which RFC-0978's
//! Rule R12 makes the substrate enforce by refusing `DELETE`, `TRUNCATE` and
//! `DROP`. Whether that same property also constrains a **snapshot install**
//! is the question this file answers, and it decides whether the route is
//! open, closed, or open-but-bounded for the table a revocation actually lives
//! in.
//!
//! This file lives in `octo-storage-core` rather than in `octo-ident-storage`
//! because it needs `table_id_for_name`, which is the pinned engine's and is
//! deliberately **not** re-exported through the substrate's `pub mod stoolap`
//! block (RFC-0206 §Substrate Re-export Block excludes the inner `Database`
//! type for the same reason). `octo-storage-core` already depends on the engine,
//! so the question is asked here without piercing the newtype or adding a
//! Layer A → Layer C edge to reach `octo-ident-storage`.
//!
//! **What it does NOT prove.** The table here is the real `revocation_events`
//! DDL, copied from `crates/octo-ident-storage/migrations/v002__create_revocation_events.sql`,
//! but it is created by this test rather than by the registry's migration
//! runner. A property of the DDL is a property of the DDL, so the append-only
//! interaction is settled; what remains for mission
//! `the-snapshot-route-to-a-revocation-row-is-uncovered` is the same proof
//! driven through `StoolapHolderRegistry`.

use std::path::Path;
use std::sync::Arc;

use octo_sync::adapter::DatabaseSyncAdapter;
use octo_sync::types::{MissionId, NodeId, RowValue, SnapshotSet, SnapshotSetSegment, WriterEpoch};
use stoolap::sync_adapter::{table_id_for_name, SyncConfig};

const TABLE: &str = "revocation_events";
const WRITER_EPOCH: WriterEpoch = 1;
const TEST_KEY: [u8; 32] = [0x5Au8; 32];

/// The `revocation_events` DDL, verbatim from the registry's v002 migration —
/// including `APPEND ONLY` and the unique index on `cap_root_hash`.
const DDL: &str = "
CREATE TABLE revocation_events (
    event_id             BLOB PRIMARY KEY,
    cap_root_hash        BLOB NOT NULL,
    revoked_by_did       TEXT NOT NULL CHECK (length(revoked_by_did) <= 54),
    revoker_pub          BLOB NOT NULL,
    revoked_at_millis_unix INTEGER NOT NULL,
    signature            BLOB NOT NULL
) APPEND ONLY";

const UNIQUE_INDEX: &str =
    "CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash)";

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
    db.execute(DDL, ())
        .expect("the revocation_events DDL applies");
    db.execute(UNIQUE_INDEX, ())
        .expect("the unique index applies");
    (db, adapter)
}

/// Insert a revocation row by its own `event_id` and `cap_root_hash`, so a test
/// can distinguish the two keys.
fn revoke(db: &stoolap::Database, event_id: u8, cap: u8, at_millis: i64) {
    db.execute(
        "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6)",
        (
            vec![event_id; 32],
            vec![cap; 32],
            "did:octo:probe".to_string(),
            vec![9u8; 32],
            at_millis,
            vec![7u8; 64],
        ),
    )
    .expect("the revocation row is written");
}

fn holds(adapter: &Arc<dyn DatabaseSyncAdapter>, cap: u8) -> bool {
    adapter
        .reader_row(table_id_for_name(TABLE), &[RowValue::Bytes(vec![cap; 32])])
        .unwrap_or_else(|e| panic!("the reader's state must be readable: {e}"))
        .is_some()
}

fn segment_of(
    adapter: &Arc<dyn DatabaseSyncAdapter>,
    index: u32,
) -> octo_sync::adapter::SnapshotSegment {
    adapter
        .read_snapshot_segment(table_id_for_name(TABLE), index)
        .expect("the segment is readable")
        .unwrap_or_else(|| panic!("segment {index} exists"))
}

fn set_of(index: u32, seg: &octo_sync::adapter::SnapshotSegment, cut: u64) -> SnapshotSet {
    SnapshotSet {
        segments: vec![SnapshotSetSegment {
            table_id: table_id_for_name(TABLE),
            segment_index: index,
            payload: seg.payload.clone(),
        }],
        cut,
        writer_epoch: WRITER_EPOCH,
    }
}

/// **Does `APPEND ONLY` refuse a snapshot install?**
///
/// If it did, the snapshot route to a revocation row would be closed by the
/// substrate, D12 would be moot rather than open, and RFC-0957-A2's R18 would
/// be satisfied for free. This is the first thing to settle.
#[test]
fn append_only_does_not_refuse_a_snapshot_install() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");

    revoke(&writer_db, 1, 1, 1_700_000_000_000);
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots the append-only table");

    let seg0 = segment_of(&writer, 0);
    let (_reader_db, reader) = node(dir.path(), "reader.db");

    let outcome = reader
        .install_snapshot(&set_of(0, &seg0, seg0.lsn_watermark))
        .expect("the snapshot installs into the live reader");

    assert!(
        outcome.rows >= 1,
        "the append-only property did NOT refuse the install, so the snapshot \
         route to a revocation row is OPEN and D12 is a real gap rather than a \
         closed door"
    );
    assert!(
        holds(&reader, 1),
        "the reader holds the snapshot-installed revocation row"
    );
}

/// **R18's shadow half, on an append-only table.**
///
/// The reader holds revocation rows from a later cut, and is then handed an
/// older snapshot set. A revocation row a snapshot could remove is a capability
/// that revives — the outcome RFC-0977's Rule L1 and R13a exist to prevent.
#[test]
fn an_older_snapshot_install_does_not_remove_a_revocation_row() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");

    revoke(&writer_db, 1, 1, 1_700_000_000_000);
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("snapshot at the first cut");

    revoke(&writer_db, 2, 2, 1_700_000_001_000);
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("snapshot at the second cut");

    let older = segment_of(&writer, 0);
    let newer = segment_of(&writer, 1);
    assert!(
        newer.lsn_watermark > older.lsn_watermark,
        "the second cut is later than the first"
    );

    let (_reader_db, reader) = node(dir.path(), "reader.db");
    reader
        .install_snapshot(&set_of(0, &older, older.lsn_watermark))
        .expect("the older set installs");
    reader
        .install_snapshot(&set_of(1, &newer, newer.lsn_watermark))
        .expect("the newer set installs");

    assert!(holds(&reader, 1), "the first revocation is held");
    assert!(holds(&reader, 2), "the second revocation is held");

    // The decisive step: re-install the OLDER set.
    reader
        .install_snapshot(&set_of(0, &older, older.lsn_watermark))
        .expect("the older set installs again");

    assert!(
        holds(&reader, 2),
        "installing an older snapshot MUST NOT remove a revocation row the \
         reader already holds — a revocation a snapshot can remove is a \
         capability that revives. The append-only property is consistent with \
         the merge behaviour: R18's shadow half holds on this table."
    );
    assert!(holds(&reader, 1), "the first revocation is still held");
}

/// **The unique index survives a snapshot install.**
///
/// `UNIQUE(cap_root_hash)` is the per-capability bound R11a relies on, and
/// `substrate_uniqueness_behaviour.rs` shows the substrate enforces it through
/// a plain `INSERT`. This confirms the bound is not bypassed by the snapshot
/// route — the other way a second row for one capability could appear.
#[test]
fn the_unique_index_still_refuses_a_duplicate_after_a_snapshot_install() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");

    revoke(&writer_db, 1, 1, 1_700_000_000_000);
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots");

    let seg0 = segment_of(&writer, 0);
    let (reader_db, reader) = node(dir.path(), "reader.db");
    reader
        .install_snapshot(&set_of(0, &seg0, seg0.lsn_watermark))
        .expect("the snapshot installs");

    // A second revocation of the SAME capability, with a different event_id.
    // The unique index on cap_root_hash must still refuse it.
    let err = reader_db.execute(
        "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6)",
        (
            vec![3u8; 32],
            vec![1u8; 32],
            "did:octo:probe".to_string(),
            vec![9u8; 32],
            1_700_000_002_000i64,
            vec![7u8; 64],
        ),
    );

    let text = format!("{err:?}");
    assert!(
        text.contains("UniqueConstraint"),
        "the per-capability bound must survive a snapshot install, so a second \
         revocation of one capability is refused by the index and not by an \
         error-text guess: {text}"
    );
}
