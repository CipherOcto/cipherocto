//! Does the snapshot install path authenticate **where a set came from**?
//!
//! RFC-0957-A2's D12 records that a snapshot install is a second route to the
//! same revocation row, and R18 requires that a row arriving by snapshot be
//! verified exactly as one arriving over the WAL tail. This file settles what
//! the install path actually checks, by executing against the pinned engine on
//! the real `revocation_events` DDL.
//!
//! It lives in `octo-storage-core` rather than in `octo-ident-storage` because
//! it needs `table_id_for_name`, which is the pinned engine's and is
//! deliberately **not** re-exported through the substrate's `pub mod stoolap`
//! block (RFC-0206 §Substrate Re-export Block excludes the inner `Database`
//! type for the same reason). Reaching the registry instead would add a Layer A
//! → Layer C edge and invert the layer model.
//!
//! # What is established, and what is not
//!
//! **The install path is not unguarded.** A payload whose bytes were altered is
//! refused, a truncated payload is refused, and a set whose claimed cut
//! disagrees with its segment's own watermark is refused. Those are real
//! checks, and they are pinned below so they cannot be lost silently.
//!
//! **But the integrity check is an unkeyed CRC32, and the origin is not checked
//! at all.** The refusal names `CRC32` — a checksum, which detects corruption
//! and not forgery, because anyone can compute one. **That `set_integrity_key`
//! does not cover the snapshot path is demonstrated rather than inferred**: a
//! set produced under a **different** integrity key installs. And two further
//! facts are demonstrated rather than argued:
//!
//! - a set claiming a `writer_epoch` the reader never established **installs**;
//! - a set produced by a node of an **entirely different mission** **installs**,
//!   and the row it carries is held by the reader.
//!
//! # The substrate is not missing the primitive — it does not apply it here
//!
//! **The WAL path on the same engine IS authenticated with a keyed MAC.**
//! `stoolap::storage::mvcc::wal_manager::mac_entry` seals an entry under the
//! integrity key, and the reader verifies it against **its own** key: the same
//! entry bytes sealed with a foreign key are refused with `CorruptedWalEntry`
//! **before** the payload is decoded, while the same bytes sealed with the
//! reader's key pass the MAC and fail only at payload decode. So the refusal is
//! the MAC and not the payload, and the check is keyed rather than
//! self-consistent.
//!
//! **The snapshot path does not use that MAC at all.** Same engine, same adapter
//! trait, same integrity key — and the install path takes no key, no peer and no
//! origin. **That is what makes this a gap in the install path rather than a
//! limitation of the substrate**, and it is why closing it is a question for
//! RFC-0978 rather than for the engine.
//!
//! **What is NOT claimed.** This file does not demonstrate that a *forged*
//! segment — one whose bytes were rewritten and whose CRC32 was recomputed —
//! installs. That would require the fork's segment framing, and it is a
//! follow-up. What is claimed is narrower and sufficient: **the path has no
//! origin authentication, and its only integrity check is one an adversary can
//! satisfy.** The difference between "not demonstrated" and "not possible" is
//! the whole of the exposure, and it is stated here rather than assumed either
//! way.
//!
//! # Why it matters for a revocation row
//!
//! Under RFC-0977's Rule F5 and A2's D2, a revocation row whose signature does
//! not verify **still revokes** — only the attribution is withheld. Under R13a
//! a revocation row is never updated or deleted, and under D8 a revocation
//! cannot be revoked. **So a row installed by a party that is not the writer is
//! a permanent denial of the capability, which the holder cannot remove and is
//! not even named as having caused.** The WAL path is defended against this by
//! R15's keyed integrity check and by `apply_wal_entry_from`'s peer binding; the
//! snapshot path has neither.

use std::path::Path;
use std::sync::Arc;

use octo_sync::adapter::DatabaseSyncAdapter;
use octo_sync::types::{MissionId, NodeId, RowValue, SnapshotSet, SnapshotSetSegment, WriterEpoch};
use stoolap::sync_adapter::{table_id_for_name, SyncConfig};

const TABLE: &str = "revocation_events";
const WRITER_EPOCH: WriterEpoch = 1;
const TEST_KEY: [u8; 32] = [0x5Au8; 32];
/// An integrity key that is **not** the reader's, so a keyed check on the
/// snapshot path would refuse what the foreign node produces.
const FOREIGN_KEY: [u8; 32] = [0x11u8; 32];

/// The `revocation_events` DDL, verbatim from the registry's v002 migration —
/// including `APPEND ONLY` and the unique index on `cap_root_hash`.
const DDL: &str = "
CREATE TABLE revocation_events (
    event_id             BLOB PRIMARY KEY,
    cap_root_hash        BLOB NOT NULL,
    revoked_by_did       TEXT NOT NULL,
    revoker_pub          BLOB NOT NULL,
    revoked_at_millis_unix INTEGER NOT NULL,
    signature            BLOB NOT NULL
) APPEND ONLY";

const UNIQUE_INDEX: &str =
    "CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash)";

/// A mission id that is **not** the one the reader below belongs to.
const FOREIGN_MISSION: MissionId = [0x77; 32];
/// A node id that is **not** the reader's.
const FOREIGN_NODE: NodeId = [0x88; 32];

fn node(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    let dsn = format!("file://{}/{}", dir.display(), name);
    let (db, adapter) =
        stoolap::Database::open_with_sync(&dsn, SyncConfig::new([0xAB; 32], [0xCD; 32]))
            .expect("the node opens");
    adapter
        .set_integrity_key(TEST_KEY)
        .expect("the integrity key is set");
    db.execute(DDL, ()).expect("the DDL applies");
    db.execute(UNIQUE_INDEX, ())
        .expect("the unique index applies");
    (db, adapter)
}

/// A node of a **different mission**, with its own node id.
fn foreign_node(dir: &Path, name: &str) -> (stoolap::Database, Arc<dyn DatabaseSyncAdapter>) {
    let dsn = format!("file://{}/{}", dir.display(), name);
    let (db, adapter) =
        stoolap::Database::open_with_sync(&dsn, SyncConfig::new(FOREIGN_MISSION, FOREIGN_NODE))
            .expect("the foreign node opens");
    adapter
        .set_integrity_key(FOREIGN_KEY)
        .expect("the integrity key is set");
    db.execute(DDL, ()).expect("the DDL applies");
    db.execute(UNIQUE_INDEX, ())
        .expect("the unique index applies");
    (db, adapter)
}

fn revoke(db: &stoolap::Database, event_id: u8, cap: u8, did: &str) {
    db.execute(
        "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6)",
        (
            vec![event_id; 32],
            vec![cap; 32],
            did.to_string(),
            vec![9u8; 32],
            1_700_000_000_000i64,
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

fn segment_of(adapter: &Arc<dyn DatabaseSyncAdapter>) -> octo_sync::adapter::SnapshotSegment {
    adapter
        .read_snapshot_segment(table_id_for_name(TABLE), 0)
        .expect("the segment is readable")
        .expect("segment 0 exists")
}

fn set_of(payload: Vec<u8>, cut: u64, writer_epoch: WriterEpoch) -> SnapshotSet {
    SnapshotSet {
        segments: vec![SnapshotSetSegment {
            table_id: table_id_for_name(TABLE),
            segment_index: 0,
            payload,
        }],
        cut,
        writer_epoch,
    }
}

/// **The integrity check is a CRC32 — corruption detection, not forgery
/// resistance.**
///
/// A payload with one byte altered is refused, and the refusal names `CRC32`.
/// That is the positive half: the path is not unguarded. It is also the limit:
/// a CRC32 is unkeyed, so it is a checksum and not a MAC. `set_integrity_key`
/// is set on both nodes in this file and does **not** authenticate the segment.
#[test]
fn an_altered_payload_is_refused_by_an_unkeyed_checksum() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");
    revoke(&writer_db, 1, 1, "did:octo:probe");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots");

    let seg = segment_of(&writer);
    let mut altered = seg.payload.clone();
    let mid = altered.len() / 2;
    altered[mid] ^= 0xFF;

    let (_reader_db, reader) = node(dir.path(), "reader.db");
    let err = reader
        .install_snapshot(&set_of(altered, seg.lsn_watermark, WRITER_EPOCH))
        .expect_err("an altered payload is refused");

    let text = format!("{err:?}");
    assert!(
        text.contains("CRC32"),
        "the refusal must name the checksum it used, so the strength of the \
         check is visible rather than assumed: {text}"
    );
    assert!(!holds(&reader, 1), "the altered payload installed no row");
}

/// **A truncated payload and an inflated cut are both refused.**
///
/// The second is the one that matters for a reader's honesty: a set that
/// claimed a cut above its own segment's watermark would make the reader
/// advertise a position it does not hold.
#[test]
fn a_truncated_payload_and_an_inflated_cut_are_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");
    revoke(&writer_db, 1, 1, "did:octo:probe");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots");
    let seg = segment_of(&writer);

    let (_r1, reader1) = node(dir.path(), "reader1.db");
    let truncated = seg.payload[..seg.payload.len() / 2].to_vec();
    let err = reader1
        .install_snapshot(&set_of(truncated, seg.lsn_watermark, WRITER_EPOCH))
        .expect_err("a truncated payload is refused");
    assert!(
        format!("{err:?}").contains("magic"),
        "the truncation is caught by the framing: {err:?}"
    );

    let (_r2, reader2) = node(dir.path(), "reader2.db");
    let inflated = reader2
        .install_snapshot(&set_of(
            seg.payload.clone(),
            seg.lsn_watermark + 1_000,
            WRITER_EPOCH,
        ))
        .expect_err("a set whose cut disagrees with its segment is refused");
    assert!(
        format!("{inflated:?}").contains("SchemaDrift"),
        "the set must not be allowed to claim a cut its segment does not carry: \
         {inflated:?}"
    );
    assert!(!holds(&reader2, 1), "nothing installed");
}

/// **A set claiming a `writer_epoch` the reader never established installs.**
///
/// `SnapshotSet::writer_epoch` is a field the **caller** supplies. Nothing in
/// the install path checks it against an epoch the reader established, so a set
/// can name any epoch at all. The WAL path's counterpart is
/// `apply_wal_entry_from(peer, entry)`, whose default **refuses** with
/// `PeerBindingUnsupported`; there is no `install_snapshot_from`.
#[test]
fn a_set_claiming_an_unestablished_writer_epoch_installs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (writer_db, writer) = node(dir.path(), "writer.db");
    revoke(&writer_db, 1, 1, "did:octo:probe");
    writer
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the writer snapshots");
    let seg = segment_of(&writer);

    let (_reader_db, reader) = node(dir.path(), "reader.db");
    let outcome = reader
        .install_snapshot(&set_of(seg.payload.clone(), seg.lsn_watermark, 999))
        .expect("the set installs, though the reader never established epoch 999");

    assert_eq!(outcome.rows, 1, "the row is installed");
    assert!(
        holds(&reader, 1),
        "the reader holds a row from an epoch it never established"
    );
}

/// **A snapshot produced by a node of a different mission, under a different
/// integrity key, installs — and its row is held.**
///
/// This is the sharpest form of the gap, and the key is what makes it decisive.
/// The foreign node has a different mission id, a different node id, and a
/// **different integrity key**, and it never spoke to this reader. If the
/// install path authenticated a set at all — by mission, by node, or by the key
/// R15 uses for WAL entries — this set would be refused. **It is accepted
/// whole.** So `set_integrity_key` does not cover the snapshot path, and the
/// CRC32 is the only check on it.
///
/// Under R13a the installed row can never be removed, and under D8 the
/// revocation cannot be revoked — so a party that can reach a reader's install
/// path can deny a capability there permanently, and under F5/D2 the victim is
/// not even named as the revoker.
#[test]
fn a_snapshot_from_a_foreign_mission_installs_and_its_row_is_held() {
    let dir = tempfile::tempdir().expect("temp dir");

    // The foreign node shares nothing with this reader: a different mission, a
    // different node, and a different integrity key.
    let (foreign_db, foreign) = foreign_node(dir.path(), "foreign.db");
    revoke(&foreign_db, 4, 4, "did:octo:attacker");
    foreign
        .regenerate_snapshot(table_id_for_name(TABLE))
        .expect("the foreign node snapshots");
    let foreign_seg = segment_of(&foreign);

    let (_reader_db, reader) = node(dir.path(), "reader.db");
    let outcome = reader
        .install_snapshot(&set_of(
            foreign_seg.payload.clone(),
            foreign_seg.lsn_watermark,
            WRITER_EPOCH,
        ))
        .expect("the foreign set installs into this mission's reader");

    assert_eq!(outcome.rows, 1, "the foreign row is installed");
    assert!(
        holds(&reader, 4),
        "the reader holds a revocation row written by a node of another mission, \
         under an integrity key this reader does not hold"
    );
}
