//! The substrate's **sync-aware open**: a file-backed database, opened with
//! the sync, and the adapter the sync engine drives.
//!
//! The registry's own file is the unit the row channel replicates
//! (RFC-0977 Amendment 1). A file that is replicated is a file that is
//! opened **with** the sync — a file opened without it has no adapter, and a
//! node that serves authoritative answers from such a file is serving answers
//! it cannot back (RFC-0977 Rule F7).

use octo_storage_core::Database;

#[test]
fn a_file_backed_database_opens_with_the_sync_and_hands_back_an_adapter() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("registry.db");
    let path = path.to_str().expect("utf-8 path");

    let (_db, adapter) = Database::open_with_sync(path, [0x11; 32], [0x22; 32])
        .expect("a file-backed database opens with the sync");

    // The adapter is the trait object the sync engine holds, and it is the
    // adapter of *this* open.
    assert_eq!(
        adapter.mission_id().expect("the adapter's mission id"),
        [0x11; 32],
        "the adapter must be the one built for this open"
    );
    assert_eq!(
        adapter.node_id().expect("the adapter's node id"),
        [0x22; 32],
        "the adapter must be the one built for this open"
    );

    // The file is real: the open created it.
    assert!(
        std::path::Path::new(path).exists(),
        "the sync-aware open creates the file it opens"
    );
}

#[test]
fn the_sync_aware_open_reopens_the_same_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("registry.db");
    let path = path.to_str().expect("utf-8 path");

    let (_db, first) = Database::open_with_sync(path, [0x11; 32], [0x22; 32]).expect("first open");
    let (_db, second) =
        Database::open_with_sync(path, [0x11; 32], [0x22; 32]).expect("second open");

    // The file is the unit, not the handle: a second open of the same file
    // is the same file, with the same identity.
    assert_eq!(
        first.mission_id().expect("mission id"),
        second.mission_id().expect("mission id")
    );
    assert_eq!(
        first.node_id().expect("node id"),
        second.node_id().expect("node id")
    );
}

#[test]
fn a_sync_aware_open_creates_the_file_it_opens() {
    // The substrate's open is a **file** open, not a promise about the
    // world: the fork creates the parent directory and the file. A caller
    // that wants the file to be somewhere specific passes the path; the
    // substrate does not second-guess it.
    let dir = tempfile::tempdir().expect("tempdir");
    let nested = dir
        .path()
        .join("registry")
        .join("nested")
        .join("registry.db");
    let nested = nested.to_str().expect("utf-8 path");

    let (_db, adapter) = Database::open_with_sync(nested, [0x11; 32], [0x22; 32])
        .expect("the open creates the file it opens");
    assert_eq!(adapter.mission_id().expect("mission id"), [0x11; 32]);
    assert!(
        std::path::Path::new(nested).exists(),
        "the file is there after the open"
    );
}
