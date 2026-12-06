//! RFC-0978's test vectors, run against the substrate.
//!
//! The mission this file belongs to is `0978-the-replicated-apply-compliance`:
//! the tree's proof that the substrate meets the thirty-one requirements
//! RFC-0978 states. Every test below names the vector it carries, so a
//! reader can check the claim against RFC-0978 §Test Vectors.
//!
//! # What is proved here, and what is not
//!
//! **A blocked test is a fact, not a failure.** Where the substrate does not
//! yet meet a requirement, the test says it is blocked and writes down why,
//! rather than passing for the wrong reason. The house rule is mission
//! `0977b`'s, and it applies here for the same reason: a requirement that
//! is written down and never verified is an assumption.
//!
//! # The table is text-keyed, on purpose
//!
//! Over an `INTEGER PRIMARY KEY` table the physical row id **is** the key, so
//! a reader that installs a peer's row at the peer's row number passes every
//! vector the contract was written to catch. A text key makes the row id and
//! the key different things, which is the condition the contract is about.
//! Every table here is text-keyed.
//!
//! # The thing under test is the substrate
//!
//! The entries are applied through the substrate's own `apply_wal_entry` and
//! `apply_wal_entries`, and the reader's state is read through the trait's
//! own reader-state read — the read by key that RFC-0978 R17 asks for. The
//! reader's watermark is read through `held_writer_state`.
//!
//! See RFC-0978 §Test Vectors, §The requirements and §Adversarial Review.

use std::path::Path;
use std::sync::Arc;

use octo_protocol::revocation::REVOCATION_TV_FIXTURE;
use octo_sync::adapter::DatabaseSyncAdapter;
use octo_sync::error::SyncError;
use octo_sync::identity::SyncPeerId;
use octo_sync::types::{
    MissionId, NodeId, RowOrigin, RowValue, SnapshotSet, SnapshotSetSegment, WriterEpoch,
};

use stoolap::core::{DataType, Row, Schema, SchemaBuilder, Value};
use stoolap::storage::mvcc::engine::MVCCEngine;
use stoolap::storage::mvcc::persistence::serialize_row_version_with_names;
use stoolap::storage::mvcc::version_store::RowVersion;
use stoolap::storage::mvcc::wal_manager::{mac_entry, WALEntry, WALOperationType};
use stoolap::sync_adapter::{table_id_for_name, SyncConfig};

/// The key the entries are authenticated with.
///
/// The reader holds it, so the reader can verify what the writer served. A
/// reader without a key cannot verify, and a reader that cannot verify must
/// refuse the entry rather than apply it unverified (RFC-0978 R15).
const TEST_KEY: [u8; 32] = [0x5Au8; 32];

/// The writer whose entries the vectors carry.
///
/// One writer for the vectors that are about one writer's run; the vector
/// about a rotation names a second one.
const WRITER: WriterEpoch = 7;

/// The table the vectors write into.
const TABLE: &str = "users";

/// The peer the vectors' entries arrive from.
///
/// The reader's window is keyed by the writer's epoch **and** the peer that
/// established it, so the peer is part of the apply (RFC-0978 R24).
const PEER: SyncPeerId = SyncPeerId([0xE1u8; 32]);

/// The peer that did **not** establish the writer.
const OTHER_PEER: SyncPeerId = SyncPeerId([0xE2u8; 32]);

// ── The fixtures ────────────────────────────────────────────────────────────

fn mission_id() -> MissionId {
    [0xABu8; 32]
}

fn node_id() -> NodeId {
    [0xCDu8; 32]
}

/// The schema every vector's table uses: a **text** key.
///
/// A text key is what makes the row id and the key different things, and the
/// vectors are written over that difference on purpose.
fn text_schema(name: &str) -> Schema {
    SchemaBuilder::new(name)
        .column("id", DataType::Text, false, true)
        .column("name", DataType::Text, true, false)
        .build()
}

/// A node: a database with the adapter over it.
///
/// The database is **file-backed**, because one of the vectors is about a
/// reader that restarts, and a restart needs something to restart.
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

/// A reader with one text-keyed table, ready to be applied to.
fn reader(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    let (db, adapter) = node(dir, name);
    db.execute("CREATE TABLE users (id TEXT PRIMARY KEY, name TEXT)", ())
        .expect("the reader's table is created");
    (db, adapter)
}

/// A reader that is opened again: the same file, opened once more.
///
/// The restart vector needs a node whose table is already there, so this one
/// opens the file and creates nothing.
fn reopen(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    node(dir, name)
}

/// Put the integrity check on an entry, the way the serving side does.
///
/// The check travels with the entry and covers the header as well as the
/// payload, so a peer cannot change the flags that select the parse or the
/// ordering key without the change being detected (RFC-0978 R15).
fn seal(entry: WALEntry) -> Vec<u8> {
    let mut bytes = entry.encode();
    let check = mac_entry(&TEST_KEY, &bytes);
    bytes.extend_from_slice(&check);
    bytes
}

/// A replicated entry over a row, carrying the writer's key.
///
/// The entry carries the **column names**, because a replicated apply maps
/// the values by name (RFC-0978 R2).
fn row_entry(
    table: &str,
    epoch: WriterEpoch,
    lsn: u64,
    operation: WALOperationType,
    names: &[&str],
    values: Vec<Value>,
) -> Vec<u8> {
    let version = RowVersion::new(1, Row::from_values(values));
    let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    let data = serialize_row_version_with_names(&version, &names).expect("the row serializes");
    let mut entry = WALEntry::new(1, table.to_string(), 1, operation, data);
    entry.writer_epoch = epoch;
    entry.writer_lsn = lsn;
    seal(entry)
}

/// A replicated insert of one row into `users`.
fn insert(table: &str, epoch: WriterEpoch, lsn: u64, key: &str, name: &str) -> Vec<u8> {
    row_entry(
        table,
        epoch,
        lsn,
        WALOperationType::Insert,
        &["id", "name"],
        vec![Value::text(key), Value::text(name)],
    )
}

/// A replicated delete of one row of `users`.
///
/// A delete's payload is the row version of the row it removes, so it
/// carries the row's values — and the key among them (RFC-0978 R1).
fn delete(table: &str, epoch: WriterEpoch, lsn: u64, key: &str, name: &str) -> Vec<u8> {
    row_entry(
        table,
        epoch,
        lsn,
        WALOperationType::Delete,
        &["id", "name"],
        vec![Value::text(key), Value::text(name)],
    )
}

/// The reader's row under a key, or a panic that says which key.
fn row_at(
    adapter: &Arc<dyn DatabaseSyncAdapter>,
    table: &str,
    key: &str,
) -> Option<octo_sync::types::ReaderRow> {
    adapter
        .reader_row(table_id_for_name(table), &[RowValue::Text(key.to_string())])
        .unwrap_or_else(|e| panic!("the reader's state must be readable: {e}"))
}

// ── TV-0978-1: the reader holds the writer's rows, by key ──────────────────

/// **TV-0978-1.** A writer commits ten rows into a text-keyed table; a reader
/// applies the range. The reader's **contents**, looked up **by key**, equal
/// the writer's, and the reader's watermark is the writer's ordering key.
///
/// See RFC-0978 §The requirements, R1, R10 and R17.
#[test]
fn tv_0978_01_the_reader_holds_the_writers_rows_by_key() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    // The writer: ten rows, committed through the writer's own path.
    let (writer_db, writer) = node(dir.path(), "writer.db");
    writer_db
        .execute("CREATE TABLE users (id TEXT PRIMARY KEY, name TEXT)", ())
        .expect("the writer's table is created");
    for index in 0..10u32 {
        writer_db
            .execute(
                &format!("INSERT INTO users (id, name) VALUES ('k{index:02}', 'name {index}')"),
                (),
            )
            .expect("the row is committed");
    }

    // The range, as the writer's entries carry it.
    let entries: Vec<Vec<u8>> = (0..10u64)
        .map(|index| {
            insert(
                TABLE,
                WRITER,
                index + 1,
                &format!("k{index:02}"),
                &format!("name {index}"),
            )
        })
        .collect();

    // The reader applies it.
    let (_reader_db, reader) = reader(dir.path(), "reader.db");
    let outcome = reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect("the range applies");
    assert_eq!(outcome.applied, 10, "every entry of the range applied");

    // The reader's contents, looked up **by key**, are the writer's.
    for index in 0..10u32 {
        let key = format!("k{index:02}");
        let name = format!("name {index}");
        let writer_row = row_at(&writer, TABLE, &key).expect("the writer holds the row");
        let reader_row = row_at(&reader, TABLE, &key).expect("the reader holds the row");
        assert_eq!(
            writer_row.values, reader_row.values,
            "the row under {key} is the writer's row"
        );
        assert_eq!(
            reader_row.values,
            vec![RowValue::Text(key.clone()), RowValue::Text(name.clone())],
            "the row is the row the writer wrote, under its own key"
        );
    }

    // And the reader's watermark is the writer's ordering key.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 10, "the watermark is the writer's key");
    assert!(
        state.holds_state,
        "the reader applied the whole run, so it holds the writer's state"
    );
}

// ── TV-0978-2: the same range applied twice ────────────────────────────────

/// **TV-0978-2.** The same range applied twice leaves the state unchanged and
/// the watermark unmoved.
///
/// See RFC-0978 §The requirements, R4 and R5.
#[test]
fn tv_0978_02_the_same_range_applied_twice_changes_nothing() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let entries: Vec<Vec<u8>> = (0..10u64)
        .map(|index| {
            insert(
                TABLE,
                WRITER,
                index + 1,
                &format!("k{index:02}"),
                &format!("name {index}"),
            )
        })
        .collect();

    reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect("the range applies the first time");

    let before: Vec<_> = (0..10u32)
        .map(|index| {
            row_at(&reader, TABLE, &format!("k{index:02}"))
                .expect("the reader holds the row")
                .values
        })
        .collect();
    let watermark_before = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer")
        .held_lsn;

    // The second apply.
    reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect("the replay applies as a no-op");

    for (index, values) in before.iter().enumerate() {
        let after = row_at(&reader, TABLE, &format!("k{index:02}"))
            .expect("the reader still holds the row")
            .values;
        assert_eq!(&after, values, "the replay changed the state");
    }
    let watermark_after = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer")
        .held_lsn;
    assert_eq!(
        watermark_after, watermark_before,
        "a replay does not move the watermark"
    );
}

// ── TV-0978-3: an older post-image after a newer one ───────────────────────

/// **TV-0978-3.** An older post-image applied after a newer one is refused,
/// and the newer row stands.
///
/// See RFC-0978 §The requirements, R3 and R4.
#[test]
fn tv_0978_03_an_older_post_image_does_not_replace_a_newer_one() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 5, "alice", "new"))
        .expect("the newer post-image applies");

    // The older one arrives late.
    let outcome = reader.apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 3, "alice", "old"));
    assert!(
        outcome.is_err(),
        "the older post-image is refused, not applied"
    );

    let row = row_at(&reader, TABLE, "alice").expect("the reader holds the row");
    assert_eq!(
        row.values,
        vec![
            RowValue::Text("alice".to_string()),
            RowValue::Text("new".to_string())
        ],
        "the newer row stands: a row that arrives late cannot resurrect a fact the writer \
         has superseded"
    );
}

// ── TV-0978-4: a peer's row under a key the reader wrote ──────────────────

/// **TV-0978-4.** A replicated row whose key holds a local row does not
/// overwrite it: the local row stands.
///
/// See RFC-0978 §The requirements, R12 and R22.
#[test]
fn tv_0978_04_a_peers_row_does_not_overwrite_the_readers_own_row() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    db.execute(
        "INSERT INTO users (id, name) VALUES ('alice', 'the reader wrote this')",
        (),
    )
    .expect("the reader writes its own row");

    // The peer writes the same key.
    let outcome = reader.apply_wal_entry_from(
        &PEER,
        &insert(TABLE, WRITER, 1, "alice", "the peer wrote this"),
    );
    assert!(
        outcome.is_err(),
        "a peer's write under the reader's own key is refused"
    );

    let row = row_at(&reader, TABLE, "alice").expect("the reader holds the row");
    assert_eq!(
        row.values,
        vec![
            RowValue::Text("alice".to_string()),
            RowValue::Text("the reader wrote this".to_string())
        ],
        "the reader's own row stands: two writers wrote one key, and the reader keeps its fact"
    );
    assert_eq!(
        row.origin,
        RowOrigin::Local,
        "the row is still the reader's own"
    );
}

// ── TV-0978-5: a table the reader does not have ────────────────────────────

/// **TV-0978-5.** A replicated row for a table the reader does not have is
/// reported, the range **aborts** there, and the watermark does not advance.
///
/// See RFC-0978 §The requirements, R9 and R10.
#[test]
fn tv_0978_05_a_table_the_reader_lacks_aborts_the_range() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let entries = vec![
        insert(TABLE, WRITER, 1, "alice", "Alice"),
        insert("orders", WRITER, 2, "o1", "an order"),
        insert(TABLE, WRITER, 3, "bob", "Bob"),
    ];

    let failure = reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect_err("the range aborts at the table the reader lacks");
    assert_eq!(failure.applied, 1, "the first entry applied");
    assert_eq!(
        failure.failed_at, 1,
        "the second entry is the one that failed"
    );
    assert!(
        !failure.error.to_string().is_empty(),
        "the failure names a cause: the range must not abort silently"
    );

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable");
    if let Some(state) = state {
        assert_eq!(
            state.held_lsn, 1,
            "the watermark does not advance past the failure"
        );
    }
}

// ── TV-0978-6: a payload that does not decode ──────────────────────────────

/// **TV-0978-6.** A replicated row whose payload does not decode is reported,
/// and the watermark does not advance.
///
/// See RFC-0978 §The requirements, R9.
#[test]
fn tv_0978_06_a_payload_that_does_not_decode_is_reported() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // An entry whose payload is not a row at all.
    let mut entry = WALEntry::new(
        1,
        TABLE.to_string(),
        1,
        WALOperationType::Insert,
        b"this is not a row payload".to_vec(),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    let broken = seal(entry);

    let outcome = reader.apply_wal_entry_from(&PEER, &broken);
    assert!(
        outcome.is_err(),
        "a payload that does not decode is reported, not applied"
    );

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable");
    if let Some(state) = state {
        assert_eq!(
            state.held_lsn, 0,
            "the watermark does not advance over an entry that was not applied"
        );
    }
    assert!(
        row_at(&reader, TABLE, "alice").is_none(),
        "the reader holds no row: the entry never landed"
    );
}

// ── TV-0978-7: a replicated delete of a row the reader wrote ───────────────

/// **TV-0978-7.** A replicated delete of a row the reader wrote is refused.
///
/// See RFC-0978 §The requirements, R12 and R22.
#[test]
fn tv_0978_07_a_replicated_delete_of_the_readers_own_row_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    db.execute(
        "INSERT INTO users (id, name) VALUES ('alice', 'the reader wrote this')",
        (),
    )
    .expect("the reader writes its own row");

    let outcome = reader.apply_wal_entry_from(
        &PEER,
        &delete(TABLE, WRITER, 1, "alice", "the reader wrote this"),
    );
    assert!(
        outcome.is_err(),
        "a peer's delete of the reader's own row is refused"
    );

    let row = row_at(&reader, TABLE, "alice").expect("the reader still holds the row");
    assert!(
        !row.deleted,
        "the reader's own row is not deleted by a peer's delete"
    );
}

// ── TV-0978-8: a replicated delete on an append-only table ─────────────────

/// **TV-0978-8.** A replicated delete of an append-only table is refused.
///
/// See RFC-0978 §The requirements, R12.
#[test]
fn tv_0978_08_a_replicated_delete_on_an_append_only_table_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // A second table, append-only: its rows are only ever inserted. It is
    // created the way a peer's table is created, so the reader holds it with
    // the kind the requirement is about.
    //
    // The positions are the writer's own: one writer has one position per
    // ordering key, so two different entries at one position would be an
    // equivocation and not a test of anything.
    let engine_schema = SchemaBuilder::new("events")
        .column("id", DataType::Text, false, true)
        .column("name", DataType::Text, true, false)
        .append_only()
        .build();
    let mut entry = WALEntry::new(
        1,
        "events".to_string(),
        1,
        WALOperationType::CreateTable,
        MVCCEngine::serialize_schema(&engine_schema),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    let create = seal(entry);
    reader
        .apply_wal_entry_from(&PEER, &create)
        .expect("the append-only table is created");

    reader
        .apply_wal_entry_from(&PEER, &insert("events", WRITER, 2, "e1", "an event"))
        .expect("the append applies");
    let outcome =
        reader.apply_wal_entry_from(&PEER, &delete("events", WRITER, 3, "e1", "an event"));
    assert!(
        outcome.is_err(),
        "a replicated delete on an append-only table is refused"
    );
}

// ── TV-0978-9 and TV-0978-10: a replicated CreateTable ─────────────────────

/// **TV-0978-9.** A replicated `CreateTable` for a table the reader has, with
/// a matching schema, leaves the reader's rows alone.
///
/// See RFC-0978 §The requirements, R7.
#[test]
fn tv_0978_09_a_replicated_create_table_leaves_the_readers_rows_alone() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    db.execute("INSERT INTO users (id, name) VALUES ('alice', 'Alice')", ())
        .expect("the reader writes its own row");

    // The peer creates the same table, with the same shape.
    let mut entry = WALEntry::new(
        1,
        TABLE.to_string(),
        1,
        WALOperationType::CreateTable,
        MVCCEngine::serialize_schema(&text_schema(TABLE)),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    let create = seal(entry);

    reader
        .apply_wal_entry_from(&PEER, &create)
        .expect("a create-table for a table the reader has, with the same shape, is a no-op");

    let row = row_at(&reader, TABLE, "alice").expect("the reader's row survived");
    assert_eq!(
        row.values,
        vec![
            RowValue::Text("alice".to_string()),
            RowValue::Text("Alice".to_string())
        ],
        "the reader's rows in that table survive the peer's create-table"
    );
}

/// **TV-0978-10.** A replicated `CreateTable` with a different schema is
/// reported as a drift, and the reader's schema is left alone.
///
/// See RFC-0978 §The requirements, R7 and R8.
#[test]
fn tv_0978_10_a_replicated_create_table_with_a_different_schema_is_a_drift() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    db.execute("INSERT INTO users (id, name) VALUES ('alice', 'Alice')", ())
        .expect("the reader writes its own row");

    // The peer's table has a column the reader's does not.
    let other = SchemaBuilder::new(TABLE)
        .column("id", DataType::Text, false, true)
        .column("name", DataType::Text, true, false)
        .column("extra", DataType::Text, true, false)
        .build();
    let mut entry = WALEntry::new(
        1,
        TABLE.to_string(),
        1,
        WALOperationType::CreateTable,
        MVCCEngine::serialize_schema(&other),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    let create = seal(entry);

    let outcome = reader.apply_wal_entry_from(&PEER, &create);
    assert!(
        outcome.is_err(),
        "a create-table with a different shape is a drift, and a drift is reported"
    );

    let row = row_at(&reader, TABLE, "alice").expect("the reader's row survived");
    assert_eq!(
        row.values.len(),
        2,
        "the reader's schema is left alone: the peer's third column did not become one"
    );
}

// ── TV-0978-11: a flipped header byte ──────────────────────────────────────

/// **TV-0978-11.** A byte of the entry's header flipped fails the integrity
/// check, and the entry is refused.
///
/// See RFC-0978 §The requirements, R15 and R25.
#[test]
fn tv_0978_11_a_flipped_header_byte_fails_the_integrity_check() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let mut entry = seal_entry(&insert(TABLE, WRITER, 1, "alice", "Alice"));
    // The header's first byte is the magic. Flip it.
    entry[0] ^= 0xFF;

    let outcome = reader.apply_wal_entry_from(&PEER, &entry);
    assert!(
        outcome.is_err(),
        "an entry whose header was changed does not verify, and is refused"
    );
    assert!(
        row_at(&reader, TABLE, "alice").is_none(),
        "the reader holds no row: the entry never landed"
    );
}

/// The sealed bytes of an entry, for the vector that tampers with them.
fn seal_entry(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

// ── TV-0978-12: a snapshot installed into a live reader ────────────────────

/// **TV-0978-12.** A snapshot installed into a live reader sets the watermark
/// to the snapshot's cut, and the gap after the cut is re-requestable.
///
/// The install is driven through the **trait**: the segments travel as
/// bytes, the cut they share is named, and the writer they are the writer's
/// is named. The reader's watermark afterwards is that cut — never the
/// writer's current position, which is ahead of the snapshot and would make
/// the reader claim entries it never received.
#[test]
fn tv_0978_12_a_snapshot_installs_into_a_live_reader() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    // The writer: a table with rows, and a snapshot of it.
    let (writer_db, writer) = reader(dir.path(), "writer.db");
    writer_db
        .execute(
            "INSERT INTO users (id, name) VALUES ('alice', 'the writer wrote this')",
            (),
        )
        .expect("the writer writes its own row");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots its table");
    let segment = writer
        .read_snapshot_segment(table_id_for_name(TABLE), 0)
        .expect("the writer serves its segment")
        .expect("the segment is there");

    // The reader installs it.
    let (_reader_db, reader) = reader(dir.path(), "reader.db");
    let outcome = reader
        .install_snapshot(&SnapshotSet {
            segments: vec![SnapshotSetSegment {
                table_id: table_id_for_name(TABLE),
                segment_index: 0,
                payload: segment.payload.clone(),
            }],
            cut: segment.lsn_watermark,
            writer_epoch: WRITER,
        })
        .expect("the snapshot installs into the live reader");

    assert_eq!(
        outcome.cut, segment.lsn_watermark,
        "the cut the reader advertises is the snapshot's cut"
    );
    assert_eq!(outcome.rows, 1, "the snapshot's row was installed");

    // The reader's watermark is the cut, and **never** the writer's current
    // position: the entries above the cut are the gap, and the reader has
    // not received them.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, segment.lsn_watermark,
        "the watermark is the snapshot's cut"
    );
    assert!(
        state.holds_state,
        "the reader holds the writer's state up to the cut, and says so"
    );

    // And the snapshot's row is the reader's row, under its own key.
    let row = row_at(&reader, TABLE, "alice").expect("the reader holds the snapshot's row");
    assert_eq!(
        row.values,
        vec![
            RowValue::Text("alice".to_string()),
            RowValue::Text("the writer wrote this".to_string())
        ],
        "the snapshot's row is the reader's row, addressed by its key"
    );
}

// ── TV-0978-13: the reader's own rows and the peer's rows ─────────────────

/// **TV-0978-13.** The reader's own local rows and the peer's rows,
/// interleaved, neither collide: both are present.
///
/// See RFC-0978 §The requirements, R1, R6 and R22.
#[test]
fn tv_0978_13_the_readers_rows_and_the_peers_rows_coexist() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    db.execute(
        "INSERT INTO users (id, name) VALUES ('alice', 'the reader wrote this')",
        (),
    )
    .expect("the reader writes its own row");

    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 1, "bob", "the peer wrote this"),
        )
        .expect("the peer's row applies");

    db.execute(
        "INSERT INTO users (id, name) VALUES ('carol', 'the reader wrote this too')",
        (),
    )
    .expect("the reader writes another row of its own");

    // Both are present, and each is the row it is.
    let alice = row_at(&reader, TABLE, "alice").expect("the reader's own row is there");
    assert_eq!(alice.origin, RowOrigin::Local);
    assert_eq!(
        alice.values[1],
        RowValue::Text("the reader wrote this".to_string())
    );

    let bob = row_at(&reader, TABLE, "bob").expect("the peer's row is there");
    assert_eq!(bob.origin, RowOrigin::Peer);
    assert_eq!(
        bob.values[1],
        RowValue::Text("the peer wrote this".to_string())
    );

    let carol = row_at(&reader, TABLE, "carol").expect("the reader's second row is there");
    assert_eq!(carol.origin, RowOrigin::Local);

    // And no key holds two rows: every row is under its own key.
    for key in ["alice", "bob", "carol"] {
        assert!(
            row_at(&reader, TABLE, key).is_some(),
            "the row under {key} is under that key and no other"
        );
    }
}

// ── TV-0978-14: an entry below the watermark, with different content ───────

/// **TV-0978-14.** A replicated entry at or below the applied watermark,
/// with different content, is reported as a regression, and the watermark
/// does not move.
///
/// See RFC-0978 §The requirements, R4.
#[test]
fn tv_0978_14_an_entry_below_the_watermark_is_a_regression() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let entries: Vec<Vec<u8>> = (1..=10u64)
        .map(|lsn| insert(TABLE, WRITER, lsn, &format!("k{lsn:02}"), "first"))
        .collect();
    reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect("the range applies");

    // An entry from below the watermark, with different content.
    let outcome = reader.apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 5, "k05", "second"));
    assert!(
        outcome.is_err(),
        "an entry below the watermark with different content is reported, not applied"
    );

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 10, "the watermark does not move");

    let row = row_at(&reader, TABLE, "k05").expect("the reader holds the row");
    assert_eq!(
        row.values[1],
        RowValue::Text("first".to_string()),
        "the content the reader holds is the content it applied"
    );
}

// ── TV-0978-15: a hole in the run ──────────────────────────────────────────

/// **TV-0978-15.** The reader applies entries 1 to 10 and then 12 to 20: the
/// watermark stops at 10, the hole is recorded, and the reader does not claim
/// to hold 20.
///
/// See RFC-0978 §The requirements, R10.
#[test]
fn tv_0978_15_the_watermark_stops_below_a_hole() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let first: Vec<Vec<u8>> = (1..=10u64)
        .map(|lsn| insert(TABLE, WRITER, lsn, &format!("k{lsn:02}"), "first"))
        .collect();
    reader
        .apply_wal_entries_from(&PEER, &first)
        .expect("the first run applies");

    // The hole: entry 11 never arrives.
    let second: Vec<Vec<u8>> = (12..=20u64)
        .map(|lsn| insert(TABLE, WRITER, lsn, &format!("k{lsn:02}"), "second"))
        .collect();
    reader
        .apply_wal_entries_from(&PEER, &second)
        .expect("the entries above the hole apply");

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, 10,
        "the watermark is the last **contiguous** entry: it stops below the hole"
    );
    assert!(
        !state.holds_state,
        "a reader whose run is torn by a hole does not claim to hold the writer's state"
    );
}

// ── TV-0978-16: a batch that stops at a missing table ─────────────────────

/// **TV-0978-16.** A batch whose third entry names a table the reader lacks
/// applies the first two, reports the third, sits the watermark at the
/// boundary, and reports a **distinguishable** cause.
///
/// See RFC-0978 §The requirements, R9 and R11.
#[test]
fn tv_0978_16_a_batch_stops_at_its_first_failure_and_says_where() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let entries = vec![
        insert(TABLE, WRITER, 1, "k01", "first"),
        insert(TABLE, WRITER, 2, "k02", "second"),
        insert("orders", WRITER, 3, "o1", "an order"),
        insert(TABLE, WRITER, 4, "k04", "fourth"),
    ];

    let failure = reader
        .apply_wal_entries_from(&PEER, &entries)
        .expect_err("the batch stops at the table the reader lacks");
    assert_eq!(failure.applied, 2, "the first two entries applied");
    assert_eq!(
        failure.failed_at, 2,
        "the third entry is the one that failed"
    );
    assert!(
        !failure.error.to_string().is_empty(),
        "the failure names a distinguishable cause"
    );

    // The watermark sits at the boundary: the second entry's key.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, 2,
        "the watermark sits at the failure boundary, not at the writer's current key"
    );

    // And the entry after the failure was not applied.
    assert!(
        row_at(&reader, TABLE, "k04").is_none(),
        "the entry after the failure was not applied"
    );
}

// ── TV-0978-17: equivocation ───────────────────────────────────────────────

/// **TV-0978-17.** Two different entries arrive for one writer and one
/// ordering key: they are reported as equivocation, and the reader does not
/// resolve the conflict by arrival order.
///
/// **The vector's wording and R20 disagree, and R20 governs.** The vector
/// table says "neither is applied"; R20 says "The reader **refuses** the
/// second entry and **keeps** the first", and the substrate does exactly
/// that. The first entry was applied before the second arrived, and a reader
/// that un-applied it would have to forget a fact it already holds. So this
/// test asserts R20's rule, and the disagreement is recorded here rather
/// than papered over.
///
/// See RFC-0978 §The requirements, R20.
#[test]
fn tv_0978_17_two_different_entries_at_one_position_are_equivocation() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 3, "alice", "the first word"))
        .expect("the first entry applies");

    // The peer says something else about the same place in its own log.
    let outcome =
        reader.apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 3, "alice", "the second word"));
    assert!(
        outcome.is_err(),
        "the second entry at the same position is refused, not applied"
    );

    // The reader keeps the first, and does not resolve by arrival order.
    let row = row_at(&reader, TABLE, "alice").expect("the reader holds the row");
    assert_eq!(
        row.values[1],
        RowValue::Text("the first word".to_string()),
        "the reader keeps the first entry: R20 says it refuses the second"
    );
}

// ── TV-0978-18: a row whose authority does not verify ─────────────────────

/// **TV-0978-18.** A row whose revoker's signature does not verify is not
/// attributed, and is not applied as though it were.
///
/// See RFC-0978 §The requirements, R18.
#[test]
fn tv_0978_18_a_row_whose_authority_does_not_verify_is_not_applied() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // The reader's table carries the authority column.
    let mut entry = WALEntry::new(
        1,
        "revocations".to_string(),
        1,
        WALOperationType::CreateTable,
        MVCCEngine::serialize_schema(
            &SchemaBuilder::new("revocations")
                .column("id", DataType::Text, false, true)
                .column("authority", DataType::Blob, true, false)
                .build(),
        ),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    reader
        .apply_wal_entry_from(&PEER, &seal(entry))
        .expect("the table is created");

    // A signed record with one byte of its signature changed: the authority
    // does not verify.
    let mut authority = REVOCATION_TV_FIXTURE.to_vec();
    let last = authority.len() - 1;
    authority[last] ^= 0xFF;

    let row = row_entry(
        "revocations",
        WRITER,
        2,
        WALOperationType::Insert,
        &["id", "authority"],
        vec![Value::text("r1"), Value::blob(authority)],
    );
    let outcome = reader.apply_wal_entry_from(&PEER, &row);
    assert!(
        outcome.is_err(),
        "a row whose authority does not verify is refused, not applied as though it were"
    );
    assert!(
        row_at(&reader, "revocations", "r1").is_none(),
        "the reader holds no such row: the entry never landed"
    );
}

// ── TV-0978-19: a content address that does not match its bytes ────────────

/// **TV-0978-19.** A row whose content address does not match its bytes is
/// refused.
///
/// See RFC-0978 §The requirements, R18.
#[test]
fn tv_0978_19_a_row_whose_content_address_does_not_match_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let mut entry = WALEntry::new(
        1,
        "revocations".to_string(),
        1,
        WALOperationType::CreateTable,
        MVCCEngine::serialize_schema(
            &SchemaBuilder::new("revocations")
                .column("id", DataType::Text, false, true)
                .column("authority", DataType::Blob, true, false)
                .build(),
        ),
    );
    entry.writer_epoch = WRITER;
    entry.writer_lsn = 1;
    reader
        .apply_wal_entry_from(&PEER, &seal(entry))
        .expect("the table is created");

    // The record's bytes change, so the address they hash to changes with
    // them: the signature no longer signs the address the bytes carry.
    let mut authority = REVOCATION_TV_FIXTURE.to_vec();
    authority[8] ^= 0xFF;

    let row = row_entry(
        "revocations",
        WRITER,
        2,
        WALOperationType::Insert,
        &["id", "authority"],
        vec![Value::text("r1"), Value::blob(authority)],
    );
    let outcome = reader.apply_wal_entry_from(&PEER, &row);
    assert!(
        outcome.is_err(),
        "a row whose content address does not match its bytes is refused"
    );
    assert!(
        row_at(&reader, "revocations", "r1").is_none(),
        "the reader holds no such row: the entry never landed"
    );
}

// ── TV-0978-20: the reader restarts ────────────────────────────────────────

/// **TV-0978-20.** The reader restarts, and the watermark is the one it had
/// before the restart, not zero.
///
/// The watermark is **persisted across restarts**, and it is persisted in the
/// reader's own log: the log is what a restart replays, and the entries of
/// the writer the reader holds are in it. A second file would be a second
/// thing that can be lost, and a reader whose statement about what it holds
/// depends on it would be a reader whose statement is true only sometimes.
///
/// The rows survive with it: a restart that lost the peer's rows would lose
/// the facts they carry.
///
/// See RFC-0978 §The requirements, R14 and R16.
#[test]
fn tv_0978_20_the_watermark_survives_a_restart() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    {
        let (_db, reader) = reader(dir.path(), "reader.db");
        let entries: Vec<Vec<u8>> = (1..=10u64)
            .map(|lsn| insert(TABLE, WRITER, lsn, &format!("k{lsn:02}"), "first"))
            .collect();
        reader
            .apply_wal_entries_from(&PEER, &entries)
            .expect("the range applies");
        let state = reader
            .held_writer_state(WRITER)
            .expect("the reader's state is readable")
            .expect("the reader holds the writer");
        assert_eq!(state.held_lsn, 10, "the watermark before the restart");
    }

    // The reader restarts: the same file, opened again.
    let (_db, reader) = reopen(dir.path(), "reader.db");
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer after the restart");
    assert_eq!(
        state.held_lsn, 10,
        "the watermark after the restart is the one it had, not zero"
    );
    assert!(
        state.holds_state,
        "the reader still holds the writer's state, and says so"
    );

    // And the peer's rows are still the reader's rows.
    for index in 1..=10u32 {
        let key = format!("k{index:02}");
        let row =
            row_at(&reader, TABLE, &key).expect("the reader still holds the row it was given");
        assert_eq!(
            row.values[1],
            RowValue::Text("first".to_string()),
            "the row under {key} survived the restart"
        );
    }
}

// ── TV-0978-21: the writer is rotated ──────────────────────────────────────

/// **TV-0978-21.** The writer is rotated, and the new writer's first entry is
/// applied, not refused as a regression.
///
/// See RFC-0978 §The requirements, R19.
#[test]
fn tv_0978_21_a_rotated_writer_starts_a_new_number_space() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let first: Vec<Vec<u8>> = (1..=5u64)
        .map(|lsn| {
            insert(
                TABLE,
                WRITER,
                lsn,
                &format!("a{lsn:02}"),
                "the first writer",
            )
        })
        .collect();
    reader
        .apply_wal_entries_from(&PEER, &first)
        .expect("the first writer's run applies");

    // The writer is rotated: the next writer starts again at one.
    let rotated = WRITER + 1;
    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, rotated, 1, "b01", "the second writer"),
        )
        .expect("the new writer's first entry is applied, not refused as a regression");

    let state = reader
        .held_writer_state(rotated)
        .expect("the reader's state is readable")
        .expect("the reader holds the rotated writer");
    assert_eq!(state.held_lsn, 1, "the new writer's run starts at one");

    let row = row_at(&reader, TABLE, "b01").expect("the reader holds the new writer's row");
    assert_eq!(
        row.values[1],
        RowValue::Text("the second writer".to_string()),
        "the new writer's row is the new writer's"
    );
}

// ── TV-0978-22: a column the reader's table does not have ──────────────────

/// **TV-0978-22.** The peer's table has a column the reader's does not: the
/// entry is refused or mapped by name, and it is **never** mapped by
/// position.
///
/// See RFC-0978 §The requirements, R2.
#[test]
fn tv_0978_22_a_peers_extra_column_is_never_mapped_by_position() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // The peer's row carries three columns; the reader's table has two.
    let entry = row_entry(
        TABLE,
        WRITER,
        1,
        WALOperationType::Insert,
        &["id", "name", "extra"],
        vec![
            Value::text("alice"),
            Value::text("Alice"),
            Value::text("the extra column"),
        ],
    );

    match reader.apply_wal_entry_from(&PEER, &entry) {
        Err(_) => {
            // Refused: the reader's schema is left alone.
            assert!(
                row_at(&reader, TABLE, "alice").is_none(),
                "the refused entry landed nowhere"
            );
        }
        Ok(()) => {
            // Or mapped **by name**: the reader's own two columns hold the
            // writer's own two columns, and the third column is not the
            // reader's second column.
            let row = row_at(&reader, TABLE, "alice").expect("the row is there");
            assert_eq!(row.values.len(), 2, "the reader's table has two columns");
            assert_eq!(
                row.values[1],
                RowValue::Text("Alice".to_string()),
                "the reader's second column holds the writer's second column, by name"
            );
        }
    }
}

// ── TV-0978-23: a table name that is not an identifier ─────────────────────

/// **TV-0978-23.** A replicated table named `../../somewhere/else` is refused
/// as an invalid identifier, and no directory is created outside the
/// database's own.
///
/// See RFC-0978 §The requirements, R21.
#[test]
fn tv_0978_23_a_name_that_is_not_an_identifier_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    let outside = dir.path().parent().expect("the temp dir has a parent");
    let escape = format!("{}/somewhere", outside.display());

    let outcome =
        reader.apply_wal_entry_from(&PEER, &insert("../../somewhere/else", WRITER, 1, "x", "y"));
    assert!(
        outcome.is_err(),
        "a name that is not an identifier is refused"
    );
    assert!(
        !std::path::Path::new(&escape).exists(),
        "no directory is created outside the database's own"
    );
}

// ── TV-0978-24: the opening the reader merely received ───────────────────

/// **TV-0978-24.** The reader joined the writer's stream at key 500, and
/// nothing attests that 500 is a cut the writer published: the run opens at
/// the first entry the reader received, the reader does **not** report that
/// it holds the writer's state there, and the keys below the opening are
/// named as missing.
///
/// The opening is the reader's own assumption, and the reader cannot tell
/// what it assumed from what the writer said. It does not know that the keys
/// below 500 are the writer's retired history, so it names them and asks for
/// them — and it does not claim to hold the writer's state, because it does
/// not know that it holds everything from 500 on.
///
/// See RFC-0978 §The requirements, R10, R17 and R23.
#[test]
fn tv_0978_24_an_opening_the_reader_assumed_is_not_the_writers_state() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect("the entry the reader joined at applies");
    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 501, "k501", "the writer's next row"),
        )
        .expect("the next entry applies");

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 501, "the watermark after key 501 is 501");
    assert!(
        !state.holds_state,
        "the opening was an entry the reader merely received: it does not hold the writer's \
         state there"
    );

    // And the keys below the opening are named as missing: the reader does
    // not know that they are the writer's retired history.
    let missing = db.engine().missing_writer_keys(WRITER);
    assert_eq!(
        missing.len(),
        499,
        "the keys below the opening are named: the reader does not know that they are retired"
    );
    assert_eq!(
        missing.first(),
        Some(&1),
        "the naming starts at the epoch's first key"
    );
    assert_eq!(
        missing.last(),
        Some(&499),
        "the naming stops below the opening"
    );
}

// ── TV-0978-25: the opening the writer attested ──────────────────────────

/// **TV-0978-25.** The writer publishes where its run starts, the served
/// range carries it, and the reader that takes it opens its run there: the
/// opening is **attested**, the reader reports that it holds the writer's
/// state, and the keys below the opening are the writer's retired history —
/// not the reader's holes.
///
/// The two vectors are one requirement: the opening of a run must be a cut
/// the writer attested, and a reader that opened at an entry it merely
/// received cannot say that it holds the writer's state there.
///
/// See RFC-0978 §The requirements, R10, R17 and R23.
#[test]
fn tv_0978_25_the_opening_the_writer_published_is_attested() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    // The writer: the node that holds the writer's entries.
    let (_writer_db, writer) = reader(dir.path(), "writer.db");
    writer
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect("the writer's entry applies");
    writer
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 501, "k501", "the writer's next row"),
        )
        .expect("the writer's next entry applies");

    // The peer asks for the writer's range, and the writer publishes where
    // its run starts.
    let served = writer
        .read_wal_range(WRITER, 500, 501)
        .expect("the writer's range is served");
    assert_eq!(served.writer_epoch, WRITER, "the range names the writer");
    assert_eq!(
        served.published_start,
        Some(500),
        "the writer publishes where its run starts"
    );

    // The reader takes the published start, and then applies the entries.
    let (reader_db, reader) = reader(dir.path(), "reader.db");
    reader
        .note_writer_start(
            WRITER,
            served
                .published_start
                .expect("the writer published where its run starts"),
        )
        .expect("the published start is taken");
    let outcome = reader
        .apply_wal_entries_from(&PEER, &served.entries)
        .expect("the range applies");
    assert_eq!(outcome.applied, 2, "every entry of the range applied");

    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 501, "the watermark is the writer's key");
    assert!(
        state.holds_state,
        "the opening is attested, so the reader holds the writer's state"
    );
    assert!(
        reader_db.engine().missing_writer_keys(WRITER).is_empty(),
        "the keys below the opening are the writer's history, not the reader's holes"
    );
}

// ── TV-0978-26: the delete that can never be applied ─────────────────────

/// **TV-0978-26.** The writer published where its run starts, and the reader
/// took that point. The run then carries a delete for a row the reader does
/// not hold and may not hold: the row was created below the opening, or
/// never existed, and the writer's own state does not hold it either.
///
/// The delete can never be applied, and the reader says so with a cause of
/// its own. The position is consumed: the watermark moves over it, the
/// reader does not ask for it again, and it does not hold the writer's run
/// open.
///
/// See RFC-0978 §The requirements, R9, R10, R23 and R27.
#[test]
fn tv_0978_26_a_delete_that_can_never_be_applied_does_not_hold_the_run_open() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    // The writer published where its run starts, and the reader took it.
    reader
        .note_writer_start(WRITER, 500)
        .expect("the published start is taken");
    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect("the first entry applies");

    // The delete names a row the reader does not hold and may not hold.
    let failure = reader
        .apply_wal_entry_from(
            &PEER,
            &delete(TABLE, WRITER, 501, "k999", "a row the reader never held"),
        )
        .expect_err("the delete is refused");
    assert!(
        matches!(failure, SyncError::EntryInapplicable { .. }),
        "the refusal has a cause of its own: {failure:?}"
    );

    // The position is consumed: the watermark moves over it, and the reader
    // does not claim a hole it can never fill.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 501, "the watermark moves over the position");
    assert!(state.holds_state, "the run is not held open");
    assert!(
        db.engine().missing_writer_keys(WRITER).is_empty(),
        "the reader does not claim a hole it can never fill"
    );
    assert_eq!(
        db.engine().inapplicable_writer_positions(WRITER),
        vec![501],
        "the position is recorded as permanently inapplicable"
    );
}

// ── TV-0978-27: the delete of a row the reader may hold ──────────────────

/// **TV-0978-27.** The reader joined the writer's stream at key 500 with
/// nothing attesting the opening, and the run carries the same delete. The
/// reader cannot tell that the row is out of reach: the writer's log may go
/// back further, and the row may still arrive. So the position is a hole:
/// it is named, it is asked for again, and the watermark stays below it.
///
/// The two vectors are one requirement: an entry that can never be applied
/// is recorded as such, and an entry that may still be applied is not.
///
/// See RFC-0978 §The requirements, R9, R10 and R27.
#[test]
fn tv_0978_27_a_delete_of_a_row_the_reader_may_hold_is_a_hole() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, reader) = reader(dir.path(), "reader.db");

    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect("the first entry applies");

    let failure = reader
        .apply_wal_entry_from(
            &PEER,
            &delete(TABLE, WRITER, 501, "k999", "a row the reader never held"),
        )
        .expect_err("the delete is refused");
    assert!(
        !matches!(failure, SyncError::EntryInapplicable { .. }),
        "the refusal is not the permanent one: {failure:?}"
    );

    // The position is a hole: it is named, and the watermark stays below it.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, 500,
        "the watermark does not move over a hole"
    );
    assert!(
        db.engine().missing_writer_keys(WRITER).contains(&501),
        "the position is named, and the peer is asked for it again"
    );
    assert!(
        db.engine().inapplicable_writer_positions(WRITER).is_empty(),
        "the position is not permanently inapplicable"
    );
}

// ── TV-0978-28: the entry whose identity is no longer retained ───────────

/// **TV-0978-28.** The writer truncated its log and published where its run
/// starts now, and the entry for the position it retired arrives. The
/// reader kept the identity of that position only for as long as the writer
/// might serve it, and the writer said it will not: the identity is gone,
/// and the entry cannot be told apart from an equivocation against an entry
/// the reader no longer holds.
///
/// So the entry is refused, the refusal has a **cause of its own**, and the
/// reader's state does not move. A position the reader never applied is not
/// refused this way — it is a hole, and the peer is asked for it again.
///
/// See RFC-0978 §The requirements, R9 and R26.
#[test]
fn tv_0978_28_an_entry_below_the_retention_floor_cannot_be_verified() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // The writer published where its run starts, and the reader took it.
    reader
        .note_writer_start(WRITER, 500)
        .expect("the published start is taken");
    reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect("the first entry applies");

    // The writer truncated its log, and published where its run starts now.
    reader
        .note_writer_start(WRITER, 600)
        .expect("the new floor is taken");

    // The entry for the retired position arrives.
    let failure = reader
        .apply_wal_entry_from(
            &PEER,
            &insert(TABLE, WRITER, 500, "k500", "the writer's row"),
        )
        .expect_err("the entry is refused");
    assert!(
        matches!(failure, SyncError::EntryUnverifiable { .. }),
        "the refusal has a cause of its own: {failure:?}"
    );

    // The reader's state did not move: the entry was not applied.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, 500,
        "the watermark did not move over a refused entry"
    );
}

// ── TV-0978-29: the identity of an applied position survives a restart ──

/// **TV-0978-29.** The reader restarts, and a **different** entry arrives
/// for a position it had applied. The identity of that position is what
/// tells a replay from an equivocation, and it survived the restart: it is
/// rebuilt from the reader's **own log**, which is where the reader's state
/// is persisted already.
///
/// A reader that forgot the identity would accept the second entry, and its
/// state would then depend on which of the two arrived last.
///
/// See RFC-0978 §The requirements, R14, R20 and R26.
#[test]
fn tv_0978_29_the_identity_of_an_applied_position_survives_a_restart() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    {
        let (_db, reader) = reader(dir.path(), "reader.db");
        reader
            .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 1, "k01", "the writer's row"))
            .expect("the first entry applies");
    }

    // The reader restarts: the same file, opened again.
    let (_db, reader) = reopen(dir.path(), "reader.db");

    // The same entry again is a replay, and it is not applied twice.
    reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 1, "k01", "the writer's row"))
        .expect("the replay is a no-op");

    // A different entry at the same position is an equivocation, and the
    // reader still sees it after the restart.
    let failure = reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 1, "k01", "a different row"))
        .expect_err("the entry is refused");
    assert!(
        matches!(failure, SyncError::Equivocation { .. }),
        "the position's identity survived the restart: {failure:?}"
    );
}

// ── TV-0978-30: the entry from a peer that did not establish the writer ──

/// **TV-0978-30.** One writer has one number space, and the epoch that names
/// it arrives from a peer. The peer that first delivered the writer's
/// entries established it, and another peer that learned the epoch must not
/// be able to install its own entries as that writer's facts: the reader's
/// state would then depend on which peer spoke first.
///
/// The entry is refused, the refusal has a **cause of its own**, and the
/// reader's state does not move.
///
/// See RFC-0978 §The requirements, R9, R19 and R24.
#[test]
fn tv_0978_30_an_entry_from_another_peer_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    // The first peer delivers the writer's entries, and it establishes the
    // writer.
    reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 1, "k01", "the writer's row"))
        .expect("the peer's entry applies");

    // Another peer sends an entry under the same epoch.
    let failure = reader
        .apply_wal_entry_from(
            &OTHER_PEER,
            &insert(TABLE, WRITER, 2, "k02", "somebody else's row"),
        )
        .expect_err("the entry is refused");
    assert!(
        matches!(failure, SyncError::EntryFromAnotherPeer { .. }),
        "the refusal has a cause of its own: {failure:?}"
    );

    // The reader's state did not move: the entry was not applied.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(
        state.held_lsn, 1,
        "the watermark did not move over a refused entry"
    );
}

// ── TV-0978-31: the relay of the same entry is not a forgery ─────────────

/// **TV-0978-31.** In a chain relay (A → B → C) the reader at C receives
/// writer W's entries from B, but the epoch was established by A. A
/// faithful relay carries **the same content**, and the reader's own record
/// of the applied position says so — so the entry is allowed.
///
/// The two vectors are one requirement: an entry from a peer that did not
/// establish the writer is refused, and a relay of the same entry is not.
///
/// See RFC-0978 §The requirements, R19, R20 and R24.
#[test]
fn tv_0978_31_a_relay_of_the_same_entry_is_allowed() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    reader
        .apply_wal_entry_from(&PEER, &insert(TABLE, WRITER, 1, "k01", "the writer's row"))
        .expect("the peer's entry applies");

    // The same entry, from another peer: a relay.
    reader
        .apply_wal_entry_from(
            &OTHER_PEER,
            &insert(TABLE, WRITER, 1, "k01", "the writer's row"),
        )
        .expect("a relay of the same entry is not a forgery");

    // The reader still holds what it applied.
    let state = reader
        .held_writer_state(WRITER)
        .expect("the reader's state is readable")
        .expect("the reader holds the writer");
    assert_eq!(state.held_lsn, 1, "the reader still holds what it applied");
}

// ── The keyed check, against a key the reader does not hold ────────────────

/// **The integrity check is keyed against the reader's OWN key, not merely
/// self-consistent.**
///
/// TV-0978-11 above tampers with a sealed entry and shows the change is caught.
/// That does not settle whether the check is a keyed MAC: a plain checksum over
/// the same bytes would also catch a flipped byte. This vector settles it by
/// changing the **key** instead of the bytes.
///
/// The same entry bytes are sealed twice — once under a key the reader does not
/// hold, once under the reader's own key — and the two results are told apart:
///
/// - sealed under a **foreign** key: refused with `CorruptedWalEntry`, and the
///   refusal happens **before** the payload is looked at;
/// - sealed under the **reader's** key: the MAC passes and the entry is refused
///   later, at payload decode, for a reason about the payload.
///
/// The second is the control that makes the first meaningful: both entries carry
/// the same deliberately-undecodable payload, so a refusal that differs between
/// them can only be the MAC. **An adversary who does not hold the reader's
/// integrity key cannot author a WAL entry this reader will apply.**
///
/// This is also the contrast that makes the snapshot route's gap specific: the
/// same engine, adapter trait and integrity key authenticate WAL entries with
/// this MAC, and `install_snapshot` takes no key, no peer and no origin at all
/// — see `snapshot_install_has_no_origin_authentication.rs`.
///
/// See RFC-0978 §The requirements, R15.
#[test]
fn tv_0978_11b_an_entry_sealed_under_a_foreign_key_is_refused_by_the_mac() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, reader) = reader(dir.path(), "reader.db");

    /// The same entry, sealed under the given key. The payload is deliberately
    /// not a decodable row, so a MAC-passing entry fails later and differently.
    fn sealed_under(key: &[u8; 32], lsn: u64) -> Vec<u8> {
        let mut entry = WALEntry::new(
            1,
            TABLE.to_string(),
            1,
            WALOperationType::Insert,
            b"not a row payload".to_vec(),
        );
        entry.writer_epoch = WRITER;
        entry.writer_lsn = lsn;
        let mut bytes = entry.encode();
        let check = mac_entry(key, &bytes);
        bytes.extend_from_slice(&check);
        bytes
    }

    let foreign = reader.apply_wal_entry_from(&PEER, &sealed_under(&[0x11u8; 32], 1));
    let own = reader.apply_wal_entry_from(&PEER, &sealed_under(&TEST_KEY, 2));

    assert!(
        matches!(foreign, Err(SyncError::CorruptedWalEntry)),
        "an entry sealed under a key this reader does not hold must be refused \
         by the MAC, got: {foreign:?}"
    );
    assert!(
        !matches!(own, Err(SyncError::CorruptedWalEntry)),
        "the same bytes sealed under the reader's own key must PASS the MAC, so \
         that the foreign-key refusal is attributable to the key and not to the \
         payload: got {own:?}"
    );
    assert!(
        own.is_err(),
        "the control entry still does not apply — its payload is not a row — so \
         the two refusals are distinguishable: got {own:?}"
    );
}

/// **TV-0978-32 — a snapshot set that arrived from a peer is refused by an
/// adapter that cannot authenticate its origin, while the same set installs
/// through the peer-less form.**
///
/// This vector is R31's tree limb, and it is written to make the gap visible
/// rather than to hide it. The pinned adapter implements the **peer-less**
/// `install_snapshot` and does not implement the peer-bound form, so the
/// default refusal is what answers. The second half — the same bytes installing
/// through `install_snapshot` — is what makes the first half mean something: a
/// set from a peer is installable today, and the only thing that will refuse it
/// is a form the substrate does not yet implement.
///
/// **The refusal must name the peer binding, not the install.** An adapter that
/// refuses because it cannot install a snapshot at all would answer this vector
/// for the wrong reason and would be read as "the route is closed".
///
/// See RFC-0978 §The requirements, R31, and §Test Vectors.
#[test]
fn tv_0978_32_a_snapshot_set_from_a_peer_is_refused_by_an_adapter_that_cannot_authenticate_it() {
    let dir = tempfile::tempdir().expect("the temp dir is made");

    let (writer_db, writer) = reader(dir.path(), "writer.db");
    writer_db
        .execute(
            "INSERT INTO users (id, name) VALUES ('alice', 'the writer wrote this')",
            (),
        )
        .expect("the writer writes its own row");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots its table");
    let segment = writer
        .read_snapshot_segment(table_id_for_name(TABLE), 0)
        .expect("the writer serves its segment")
        .expect("the segment is there");

    let set = SnapshotSet {
        segments: vec![SnapshotSetSegment {
            table_id: table_id_for_name(TABLE),
            segment_index: 0,
            payload: segment.payload.clone(),
        }],
        cut: segment.lsn_watermark,
        writer_epoch: WRITER,
    };

    // The peer-bound form refuses, and says why.
    let (_reader_db, bound) = reader(dir.path(), "bound.db");
    let refused = bound.install_snapshot_from(&PEER, &set);
    assert!(
        matches!(refused, Err(SyncError::PeerBindingUnsupported { .. })),
        "an adapter that cannot authenticate a set's origin must refuse the \
         peer-bound install rather than install it, and the refusal must name \
         the peer binding rather than the install: got {refused:?}"
    );
    assert!(
        row_at(&bound, TABLE, "alice").is_none(),
        "the refused install must leave the reader holding nothing"
    );

    // The same set installs through the peer-less form: that is the exposure
    // R31 exists to close, and pinning it keeps the first half honest.
    let (_unbound_db, unbound) = reader(dir.path(), "unbound.db");
    unbound
        .install_snapshot(&set)
        .expect("the peer-less form installs the same set, which is the gap R31 names");
    assert!(
        row_at(&unbound, TABLE, "alice").is_some(),
        "the peer-less install really did install the row, so the bound form's \
         refusal is the only thing standing between a peer's set and the reader"
    );
}
