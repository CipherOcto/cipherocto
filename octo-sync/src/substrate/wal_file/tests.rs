//! Tests for the disk-backed WAL.

use super::*;
use crate::substrate::ids::ShardKey;

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime")
        .block_on(future)
}

fn entry(entry_type: u8, shard: u8, payload: &[u8]) -> WalEntry {
    WalEntry::build_v13(entry_type, ShardKey([shard; 32]), payload.to_vec())
}

fn nonce(shard: u8, term: u64, n: u8) -> NonceRecord {
    NonceRecord {
        shard_key: ShardKey([shard; 32]),
        term,
        nonce: [n; 32],
    }
}

#[test]
fn a_restart_sees_what_was_written_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    assert_eq!(wal.tip_lsn(), 0);
    block_on(wal.append_entry(&entry(0x21, 7, b"register"))).unwrap();
    block_on(wal.append_entry(&entry(0x22, 7, b"revoke"))).unwrap();
    drop(wal);

    let reopened = FileWal::open(&path).unwrap();
    assert_eq!(reopened.tip_lsn(), 2);
    let entries = block_on(reopened.read_range(1, None)).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].payload, b"register");
    assert_eq!(entries[1].payload, b"revoke");
    assert_eq!(entries[1].previous_lsn, 1);
}

#[test]
fn the_lsn_chain_continues_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    block_on(wal.append_entry(&entry(0x21, 7, b"a"))).unwrap();
    drop(wal);

    let reopened = FileWal::open(&path).unwrap();
    let lsn = block_on(reopened.append_entry(&entry(0x21, 7, b"b"))).unwrap();
    assert_eq!(lsn, 2, "a reopened WAL must not restart the chain at 1");
    let entries = block_on(reopened.read_range(2, None)).unwrap();
    assert_eq!(entries[0].previous_lsn, 1);
}

#[test]
fn a_torn_final_frame_is_refused_not_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    block_on(wal.append_entry(&entry(0x21, 7, b"whole"))).unwrap();
    drop(wal);

    // Simulate a crash part-way through the next append.
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(&[0xFF, 0x00, 0x00, 0x00]);
    bytes.extend_from_slice(&[0x01, 0x02]);
    std::fs::write(&path, &bytes).unwrap();

    assert!(
        FileWal::open(&path).is_err(),
        "dropping a torn tail would leave the node behind itself"
    );
}

#[test]
fn a_tampered_payload_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    block_on(wal.append_entry(&entry(0x21, 7, b"original"))).unwrap();
    drop(wal);

    let mut bytes = std::fs::read(&path).unwrap();
    let needle = b"original";
    let at = bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("payload is in the file");
    bytes[at] = b'X';
    std::fs::write(&path, &bytes).unwrap();

    assert!(FileWal::open(&path).is_err());
}

#[test]
fn nonce_records_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    governance::WalAppender::append_nonce_record(&wal, &nonce(7, 3, 1)).unwrap();
    governance::WalAppender::append_nonce_record(&wal, &nonce(7, 3, 2)).unwrap();
    drop(wal);

    let reopened = FileWal::open(&path).unwrap();
    let scanned: Vec<NonceRecord> =
        governance::WalAppender::scan_nonce_records(&reopened).collect();
    assert_eq!(scanned.len(), 2);
    assert_eq!(scanned[0].nonce, [1u8; 32]);
    assert_eq!(scanned[1].nonce, [2u8; 32]);
    assert_eq!(
        reopened.tip_lsn(),
        2,
        "nonces are real entries, so they take LSNs"
    );
}

#[test]
fn read_range_honours_both_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    for i in 0..4u8 {
        block_on(wal.append_entry(&entry(0x21, 7, &[i]))).unwrap();
    }
    let middle = block_on(wal.read_range(2, Some(4))).unwrap();
    assert_eq!(middle.len(), 2);
    assert_eq!(middle[0].lsn, 2);
    assert_eq!(middle[1].lsn, 3);
}

#[test]
fn an_unknown_magic_is_a_version_this_reader_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wal.log");

    let wal = FileWal::open(&path).unwrap();
    block_on(wal.append_entry(&entry(0x21, 7, b"a"))).unwrap();
    drop(wal);

    let mut bytes = std::fs::read(&path).unwrap();
    // The entry's magic sits after the 4-byte frame length.
    bytes[4] = 0x99;
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        FileWal::open(&path),
        Err(WriterElectionError::WalVersionTooNew)
    ));
}
