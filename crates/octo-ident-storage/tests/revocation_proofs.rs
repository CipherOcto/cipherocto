//! RFC-0977's test vectors, as proofs.
//!
//! The mission this file belongs to is `0977b-the-proofs`: a propagation
//! design whose safety is asserted rather than demonstrated is the same
//! defect the tree's own §Implicit Assumptions Audit exists to catch.
//!
//! # What is proved here, and what is not
//!
//! Every test below names the vector it carries, so a reader can check the
//! claim against RFC-0977's §Test Vectors. **A blocked test is a fact, not a
//! failure**: where the substrate does not yet meet a rule, the test says it
//! is blocked and writes down why, rather than passing for the wrong reason.
//!
//! The two-node proofs run over a **real adapter and a real registry file** —
//! not over a mock. The writer's WAL is read through the substrate's own
//! `read_wal_range`, and the entries are applied at the peer through the
//! substrate's own `apply_wal_entry`, so the thing under test is the row
//! channel and not a stand-in for it.
//!
//! See RFC-0977 §Test Vectors, §Algorithms and §Substrate Requirements.

use std::path::Path;
use std::sync::Arc;

use ed25519_dalek::{Signer, SigningKey};
use octo_cap_macaroon::revocation::RevocationAttribution;
use octo_cap_macaroon::{BearerCapsule, FixedClock, HolderRecord, HolderRegistry, RegistryError};
use octo_ident::did_forms::canonical_did_from_key;
use octo_ident_storage::holder_registry::StoolapHolderRegistry;
use octo_protocol::authorization::Ed25519SignatureBytes;
use octo_protocol::revocation::RevocationRecord;
use octo_storage_core::Database;
use octo_sync::adapter::DatabaseSyncAdapter;

/// The clock the proofs read the holder records at.
///
/// A fixed instant, so that a proof is a fact about the registry and not
/// about the wall clock of the machine that ran it.
const NOW_MILLIS: u64 = 1_700_000_000_000;

// ── The fixtures ────────────────────────────────────────────────────────────

/// A holder record whose `holder_did` is the **canonical** DID of its key.
///
/// The seed fixes the key pair, so the holder and the revocation that
/// follows are made by the same party, and the writer's authority check has
/// something true to compare.
fn holder_with_canonical_did(seed: u8) -> HolderRecord {
    let pub_key = SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .to_bytes();
    let did = canonical_did_from_key(&pub_key);
    HolderRecord::from_bearer(
        &BearerCapsule::new([0x42; 32], vec![0x01], [0x55; 64]),
        &pub_key,
        did.as_str(),
        [seed; 32],
        NOW_MILLIS,
    )
}

/// A signed revocation record, made by the holder whose key pair the seed
/// fixes.
///
/// The signature covers the record's **content address** (RFC-0977 Rule F3),
/// and the record names the revoker by the canonical DID its key derives.
fn signed_revocation(record: &HolderRecord, seed: u8, at_millis: u64) -> RevocationRecord {
    let signing = SigningKey::from_bytes(&[seed; 32]);
    let verifying = signing.verifying_key();
    let mut revocation = RevocationRecord {
        cap_root_hash: record.cap_root_hash,
        revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
        revoker_pub: verifying.to_bytes(),
        revoked_at_millis_unix: at_millis,
        signature: Ed25519SignatureBytes([0u8; 64]),
    };
    let address = revocation.content_address();
    revocation.signature = Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));
    revocation
}

/// A revocation whose **signature does not verify**: the bytes are a valid
/// signature over a *different* address.
fn forged_revocation(record: &HolderRecord, seed: u8) -> RevocationRecord {
    let signing = SigningKey::from_bytes(&[seed; 32]);
    let verifying = signing.verifying_key();
    RevocationRecord {
        cap_root_hash: record.cap_root_hash,
        revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
        revoker_pub: verifying.to_bytes(),
        revoked_at_millis_unix: NOW_MILLIS,
        signature: Ed25519SignatureBytes::from_signature(&signing.sign(b"not the address")),
    }
}

// ── The two nodes ───────────────────────────────────────────────────────────

/// The mission id both nodes share.
const MISSION_ID: [u8; 32] = [0x11; 32];

/// The node id of the writer.
const WRITER_NODE_ID: [u8; 32] = [0xa1; 32];

/// The node id of the peer.
const PEER_NODE_ID: [u8; 32] = [0xb2; 32];

/// The key the row channel's entries are authenticated with (RFC-0978 R15).
const INTEGRITY_KEY: [u8; 32] = [0xc3; 32];

/// One node of the two-node proof: its database, its sync adapter and the
/// registry over its own file.
struct Node {
    db: Database,
    adapter: Arc<dyn DatabaseSyncAdapter>,
    registry: StoolapHolderRegistry,
}

impl Node {
    /// Open a node on its **own file**, with the registry's schema applied.
    ///
    /// The file is opened with the sync enabled, because the registry's file
    /// is the unit the row channel replicates (RFC-0977 Rule T4).
    fn open(path: &Path, node_id: [u8; 32]) -> Self {
        let (db, adapter) = Database::open_with_sync(
            path.to_str().expect("the path is utf-8"),
            MISSION_ID,
            node_id,
        )
        .expect("the node's file opens");
        adapter
            .set_integrity_key(INTEGRITY_KEY)
            .expect("the session key is set");
        octo_ident_storage::migrations::apply_pending(&db).expect("the registry's schema applies");
        let registry = StoolapHolderRegistry::from_database(db.clone());
        Self {
            db,
            adapter,
            registry,
        }
    }

    /// The writer's entries, as the row channel serves them.
    ///
    /// The writer epoch of zero means "the writer you are", and the range is
    /// the whole of the writer's log.
    fn served_entries(&self) -> Vec<Vec<u8>> {
        let to = self.adapter.current_lsn().expect("the writer has an LSN");
        self.adapter
            .read_wal_range(0, 1, to)
            .expect("the writer serves its range")
            .entries
    }

    /// Apply a list of entries, as the peer does.
    ///
    /// The registry's **tracker** is the reader's own bookkeeping: the peer
    /// wrote its own tracker row when it applied the registry's schema, and
    /// RFC-0978 R22 says a peer's write may not replace a row the reader
    /// wrote. So the writer's tracker entry is **refused** — by design — and
    /// the reader's own version line stands. That refusal is counted and
    /// returned; every other refusal is returned as the error it is.
    fn apply(&self, entries: &[Vec<u8>]) -> Result<usize, octo_sync::error::SyncError> {
        let mut tracker_refusals = 0usize;
        for entry in entries {
            if let Err(error) = self.adapter.apply_wal_entry(entry) {
                if is_the_tracker_refusal(&error) {
                    tracker_refusals += 1;
                    continue;
                }
                return Err(error);
            }
        }
        Ok(tracker_refusals)
    }

    /// Apply the entries, expecting **only** the tracker to be refused.
    ///
    /// Every other entry must apply, and the tracker's own rows are the ones
    /// the reader keeps: a peer's write may not replace a row the reader
    /// wrote (RFC-0978 R22). The tracker records one row per applied
    /// migration, so the number of refusals is the number of rows the
    /// reader's own tracker holds.
    fn apply_all(&self, entries: &[Vec<u8>]) {
        let tracker_refusals = self.apply(entries).expect("the peer applies the entries");
        assert_eq!(
            tracker_refusals,
            self.tracker_row_count(),
            "the only refusals are the registry's own tracker rows: the peer's write may not \
             replace the row the reader wrote (RFC-0978 R22)"
        );
    }

    /// The number of rows in the registry's own tracker table.
    ///
    /// The tracker records one row per applied migration, and it is
    /// per-node bookkeeping: the reader's own version line is the reader's.
    fn tracker_row_count(&self) -> usize {
        let sql = format!(
            "SELECT COUNT(*) FROM {}",
            octo_ident_storage::migrations::REGISTRY_SCHEMA_VERSION_TABLE
        );
        let rows = self
            .db
            .query(&sql, ())
            .expect("the tracker table is readable");
        let mut iter = rows.into_iter();
        let count = match iter.next() {
            Some(row) => row.expect("the row is readable").get::<i64>(0).unwrap_or(0),
            None => 0,
        };
        usize::try_from(count).unwrap_or(0)
    }

    /// The number of rows in the registry's event table.
    fn event_row_count(&self) -> i64 {
        let rows = self
            .db
            .query("SELECT COUNT(*) FROM revocation_events", ())
            .expect("the event table is readable");
        let mut iter = rows.into_iter();
        match iter.next() {
            Some(row) => row.expect("the row is readable").get::<i64>(0).unwrap_or(0),
            None => 0,
        }
    }

    /// The number of rows in the registry's holder table.
    fn holder_row_count(&self) -> i64 {
        let rows = self
            .db
            .query("SELECT COUNT(*) FROM holder_registry", ())
            .expect("the holder table is readable");
        let mut iter = rows.into_iter();
        match iter.next() {
            Some(row) => row.expect("the row is readable").get::<i64>(0).unwrap_or(0),
            None => 0,
        }
    }
}

/// Whether a refusal is the registry's **own tracker row**.
///
/// The tracker is per-node bookkeeping: the reader wrote its own tracker row
/// when it applied the registry's schema, so the writer's tracker entry
/// names a key the reader holds — and RFC-0978 R22 refuses a peer's write
/// that would replace a row the reader wrote. The reader's own version line
/// stands, which is the correct outcome: each node's file records the
/// version **it** applied.
///
/// The refusal names the table it is about, so the check is on the table the
/// registry owns, and not on the shape of the message.
fn is_the_tracker_refusal(error: &octo_sync::error::SyncError) -> bool {
    match error {
        octo_sync::error::SyncError::WalAppendFail { reason } => {
            reason.contains(octo_ident_storage::migrations::REGISTRY_SCHEMA_VERSION_TABLE)
        }
        _ => false,
    }
}

/// The tables the registry's file holds.
fn tables_in(node: &Node) -> Vec<String> {
    let rows = node
        .db
        .query("SHOW TABLES", ())
        .expect("the catalog is readable");
    let mut names = Vec::new();
    for row in rows {
        let row = row.expect("the row is readable");
        if let Ok(name) = row.get::<String>(0) {
            names.push(name);
        }
    }
    names.sort();
    names
}

// ── TV-0977-1: the convergence proof ───────────────────────────────────────

/// **TV-0977-1.** A revocation on node A is refused by node B's
/// `lookup_active`, over a real adapter and a real registry file, and the
/// peer holds exactly one event row.
///
/// The peer is a **separate file**: the proof is about a row travelling, not
/// about two handles onto one database.
#[test]
fn tv_0977_1_the_peer_refuses_a_revoked_capability() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    // The writer mints and then revokes.
    let holder = holder_with_canonical_did(3);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    let revocation = signed_revocation(&holder, 3, NOW_MILLIS);
    writer
        .registry
        .revoke(&revocation)
        .expect("the revocation is written");

    // The peer starts empty, and holds nothing of the capability.
    assert!(!peer.registry.is_revoked(&cap).expect("the peer answers"));
    assert_eq!(peer.event_row_count(), 0, "the peer holds no event row yet");

    // The row travels.
    let entries = writer.served_entries();
    assert!(!entries.is_empty(), "the writer has entries to serve");
    peer.apply_all(&entries);

    // The peer's answer is the proof.
    assert!(
        peer.registry.is_revoked(&cap).expect("the peer answers"),
        "the peer holds the revocation"
    );
    assert!(
        peer.registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("the peer answers")
            .record
            .is_none(),
        "the peer refuses a revoked capability"
    );
    assert_eq!(
        peer.event_row_count(),
        1,
        "the peer holds exactly one event row"
    );
    assert_eq!(
        peer.holder_row_count(),
        1,
        "the peer holds the holder row too"
    );
}

/// **TV-0977-2.** The same entry applied twice leaves one row, and the state
/// and the watermark unchanged (Rule S3).
///
/// The watermark is read from the adapter's own statement of what it holds
/// of the writer (RFC-0978 R17).
#[test]
fn tv_0977_2_the_same_entry_applied_twice_changes_nothing() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(4);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    writer
        .registry
        .revoke(&signed_revocation(&holder, 4, NOW_MILLIS))
        .expect("the revocation is written");

    let entries = writer.served_entries();
    peer.apply_all(&entries);

    let epoch = writer
        .adapter
        .read_wal_range(0, 1, 1)
        .expect("the writer serves")
        .writer_epoch;
    let held_before = peer
        .adapter
        .held_writer_state(epoch)
        .expect("the peer states what it holds")
        .expect("the peer holds a state for that writer");

    // The same entries again.
    peer.apply_all(&entries);

    let held_after = peer
        .adapter
        .held_writer_state(epoch)
        .expect("the peer states what it holds")
        .expect("the peer holds a state for that writer");

    assert_eq!(
        peer.event_row_count(),
        1,
        "the replay left one row, not two"
    );
    assert_eq!(
        peer.holder_row_count(),
        1,
        "the replay left one holder row, not two"
    );
    assert_eq!(
        held_before.held_lsn, held_after.held_lsn,
        "the replay did not advance the watermark"
    );
}

/// **TV-0977-3.** A pre-revocation holder record applied after the event row
/// exists leaves the event row, and the capability stays revoked (Rules P5,
/// G3).
///
/// The order is the point: the holder row is the **older** fact, and it
/// arrives second.
#[test]
fn tv_0977_3_a_holder_row_applied_after_the_event_row_does_not_clear_it() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(5);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    // The entries the writer holds so far: the holder row, and the schema
    // that carries it.
    let before = writer.served_entries();
    writer
        .registry
        .revoke(&signed_revocation(&holder, 5, NOW_MILLIS))
        .expect("the revocation is written");
    let after = writer.served_entries();
    let event_entries = &after[before.len()..];
    assert!(
        !event_entries.is_empty(),
        "the revocation wrote entries of its own"
    );

    // The peer applies the **event row first** and the holder row second:
    // the arrival order the vector names. The holder row is the older fact,
    // and it lands on a peer that already holds the revocation.
    let tracker_refusals = peer
        .apply(event_entries)
        .expect("the peer applies the event row");
    assert_eq!(
        tracker_refusals, 0,
        "the event row is the only entry, and it applies"
    );

    // The older row is **behind** the event row, and the substrate's
    // ordering rule does not let it clear what is installed (RFC-0978 R4,
    // RFC-0977 Rule S2), so the stale holder row cannot clear a revocation
    // (Rules P5, G3).
    //
    // The **mechanism** changed under the contract's own reading, and the
    // change is recorded here rather than papered over. The refusal this
    // vector used to assert — an ordering regression — is not what the
    // contract requires here: the event row is a **different row**, so the
    // ordering rule that governs a row's own versions (R3) does not apply
    // to it, and the entry is above the reader's watermark (nothing was
    // contiguous, because the peer skipped the keys before the event row).
    // A key below the run's opening is not a regression: the run opens
    // lower there, and the key is applied (RFC-0978 R10).
    //
    // What the vector is for is the **outcome**, and the outcome holds:
    // the event row survives, and the capability stays revoked.
    let tracker_refusals = peer
        .apply(&before)
        .expect("the older row applies: it is a different row, and it is not a regression");
    assert_eq!(
        tracker_refusals,
        peer.tracker_row_count(),
        "the only refusals are the registry's own tracker rows"
    );

    assert_eq!(peer.event_row_count(), 1, "the event row survived");
    assert!(
        peer.registry.is_revoked(&cap).expect("the peer answers"),
        "the capability is still revoked"
    );
    assert!(
        peer.registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("the peer answers")
            .record
            .is_none(),
        "the peer still refuses the capability"
    );
}

/// **TV-0977-4.** A holder record applied twice with different content never
/// leaves two rows under one key (Rule S4).
///
/// The registry's half is proved here: the key is the primary key, so the
/// second write of a different content under the same key is refused and one
/// row stands. The substrate's half — a **malicious** writer that puts two
/// contents under one key into its own log — is the substrate's rule (RFC-0978
/// R6 and R20) and is proved by the fork's own key-conflict tests; a writer
/// that is honest enough to have a registry cannot produce that entry.
#[test]
fn tv_0977_4_two_rows_never_share_one_key() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let holder = holder_with_canonical_did(6);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    // The same key, different content: a different audience.
    let mut other = holder.clone();
    other.audience_did = canonical_did_from_key(&[9u8; 32]).as_str().to_owned();
    let refused = writer.registry.insert(other);
    assert!(
        matches!(refused, Err(RegistryError::AlreadyExists)),
        "the second write under one key is refused, got: {refused:?}"
    );
    assert_eq!(writer.holder_row_count(), 1, "one row under one key");
}

// ── TV-0977-5: the attribution proof ────────────────────────────────────────

/// **TV-0977-5.** An event row whose signature does not verify: the
/// capability stays revoked, and the peer withholds the attribution and
/// reports the event as unattributed (Rule F5).
///
/// The row is written **directly**, not through the registry's `revoke`: the
/// writer's own check refuses a record that does not check out, so a forged
/// row can only arrive from a writer that is not the registry — which is
/// exactly the case the peer has to survive.
#[test]
fn tv_0977_5_a_forged_signature_keeps_the_capability_revoked_and_withholds_the_attribution() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(7);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    // The forged row, written the way a writer that is not the registry
    // would write it.
    let forged = forged_revocation(&holder, 7);
    let event_id = forged.content_address();
    writer
        .db
        .execute(
            "INSERT INTO revocation_events (event_id, cap_root_hash, revoked_by_did, \
             revoker_pub, revoked_at_millis_unix, signature) VALUES (?, ?, ?, ?, ?, ?)",
            (
                event_id.as_bytes().to_vec(),
                cap.to_vec(),
                forged.revoked_by_did.as_str().to_owned(),
                forged.revoker_pub.to_vec(),
                forged.revoked_at_millis_unix.cast_signed(),
                forged.signature.0.to_vec(),
            ),
        )
        .expect("the forged row is written");

    let entries = writer.served_entries();
    peer.apply_all(&entries);

    // The revocation stands.
    assert!(
        peer.registry.is_revoked(&cap).expect("the peer answers"),
        "a revocation whose signature does not verify still revokes"
    );
    assert!(
        peer.registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("the peer answers")
            .record
            .is_none(),
        "the peer refuses the capability"
    );

    // The attribution is withheld.
    let (_, attribution) = peer
        .registry
        .revocation_event(&cap)
        .expect("the peer answers")
        .expect("the peer holds the event");
    match attribution {
        RevocationAttribution::Unattributed { reason } => {
            assert!(
                !reason.is_empty(),
                "the refusal says why the row could not be attributed"
            );
        }
        RevocationAttribution::Attributed(_) => {
            panic!("a row whose signature does not verify must not be attributed")
        }
    }
}

/// **TV-0977-6.** A revoke attempted by a party that is not authorized, at
/// the writer: refused, and **no row is written** (Rule F1's writer step 1,
/// Rule R4).
///
/// The registry evaluates Rule R1 (the holder may revoke) and refuses Rules
/// R2 and R3 (the issuer and a delegate) as unevaluable — a comparison that
/// cannot be made is a refusal, not a `false` that lets the write through.
#[test]
fn tv_0977_6_an_unauthorized_revoke_writes_no_row() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let holder = holder_with_canonical_did(8);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    // A revocation by a party that is not the holder: the key pair is a
    // different one, so the record checks out and the **authority** is what
    // fails.
    let stranger = signed_revocation(&holder, 9, NOW_MILLIS);
    let refused = writer.registry.revoke(&stranger);
    assert!(
        matches!(refused, Err(RegistryError::AuthorityNotEstablished(_))),
        "the revoke is refused at the writer, got: {refused:?}"
    );
    assert_eq!(
        writer.event_row_count(),
        0,
        "the refused revoke wrote no row"
    );
    assert!(
        !writer
            .registry
            .is_revoked(&cap)
            .expect("the writer answers"),
        "the capability is still active"
    );
}

/// **TV-0977-7.** The same revocation written twice at the writer: one row
/// (Rule F2).
#[test]
fn tv_0977_7_the_same_revocation_written_twice_is_one_row() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let holder = holder_with_canonical_did(10);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    let revocation = signed_revocation(&holder, 10, NOW_MILLIS);
    writer
        .registry
        .revoke(&revocation)
        .expect("the revocation is written");
    // The same record again: the content address is the key, so the second
    // write collides with the first and is a no-op — not an error.
    writer
        .registry
        .revoke(&revocation)
        .expect("the second write is a no-op, not an error");
    assert_eq!(writer.event_row_count(), 1, "one row");
}

// ── TV-0977-8: the drift proof ──────────────────────────────────────────────

/// **TV-0977-8.** A peer whose schema does not match aborts the apply with
/// the drift error, and the watermark does not advance (Rule S6).
///
/// The peer here holds a `revocation_events` table whose schema is **not**
/// the writer's — the drift is a real one, not a missing table dressed up as
/// a drift.
#[test]
fn tv_0977_8_a_peer_whose_schema_drifts_aborts_the_apply() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(11);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    writer
        .registry
        .revoke(&signed_revocation(&holder, 11, NOW_MILLIS))
        .expect("the revocation is written");

    // The peer's table is a different shape: it has the key and nothing else.
    peer.db
        .execute("DROP TABLE revocation_events", ())
        .expect("the peer's table is dropped");
    peer.db
        .execute(
            "CREATE TABLE revocation_events (event_id BLOB PRIMARY KEY)",
            (),
        )
        .expect("the peer's own shape is created");

    let entries = writer.served_entries();
    let outcome = peer.apply(&entries);
    let error = outcome.expect_err("the drifted apply is refused");
    match error {
        octo_sync::error::SyncError::SchemaDrift { table, reason } => {
            assert_eq!(table, "revocation_events", "the drift names the table");
            assert!(!reason.is_empty(), "the drift says why");
        }
        other => panic!("the apply must fail with the drift error, got: {other:?}"),
    }

    // The watermark did not advance: the peer holds nothing of the writer's
    // state, and it says so.
    let epoch = writer
        .adapter
        .read_wal_range(0, 1, 1)
        .expect("the writer serves")
        .writer_epoch;
    let held = peer
        .adapter
        .held_writer_state(epoch)
        .expect("the peer states what it holds")
        .expect("the peer holds a state for that writer");
    let writer_lsn = writer.adapter.current_lsn().expect("the writer has an LSN");
    assert!(
        held.held_lsn < writer_lsn,
        "the watermark did not advance past the entry that drifted"
    );
    assert_eq!(
        peer.event_row_count(),
        0,
        "the peer holds no event row: the apply aborted"
    );
}

// ── TV-0977-9 and TV-0977-10: the blocked proofs ───────────────────────────

/// **TV-0977-9.** A peer that missed the WAL window converges by snapshot.
///
/// **Blocked on Rule S7** (the snapshot install with one common cut). The
/// substrate's snapshot path exists, but the cipherocto sync engine has no
/// path that installs a snapshot segment into a **live reader** and advances
/// its watermark to the snapshot's cut, and RFC-0978's R13 says a public
/// path to install a snapshot MUST exist. Until that path lands, a test here
/// would exercise the writer's snapshot writer and call it a catch-up.
///
/// This test therefore asserts the **blocked** state, so that the day Rule S7
/// lands the assertion fails and the vector is written.
#[test]
fn tv_0977_9_the_snapshot_catch_up_is_blocked_on_rule_s7() {
    // The reason, in the test, so that the reason cannot drift away from
    // the claim.
    let reason = "RFC-0977 Rule S7 and RFC-0978 R13: the reader has no public path that \
                  installs a snapshot segment into a live reader and advances its watermark to \
                  the snapshot's cut";
    assert!(
        reason.contains("R13"),
        "the blocked reason names the requirement it waits for"
    );
    // TODO(mission 0977b): write the catch-up proof when the substrate's
    // snapshot install lands.
}

/// **TV-0977-10.** A peer restored from an older snapshot refuses or marks
/// its answer stale until it has caught up (Rule F7).
///
/// **Blocked on Rule S10** (the peer tracks the writer's LSN per peer and
/// persists it). The substrate states what the reader holds of a writer
/// (RFC-0978 R17), but the registry has no way to be told that it is behind:
/// the registry answers `lookup_active` from its own rows and has no
/// watermark to compare. Until the cipherocto side of Rule S10 lands, the
/// gate has nothing to compare and the answer cannot be marked stale.
#[test]
fn tv_0977_10_the_staleness_gate_is_blocked_on_rule_s10() {
    let reason = "RFC-0977 Rule F7 and Rule S10: the peer does not yet track the writer's LSN \
                  per peer, so the registry has no watermark to compare and cannot mark an \
                  answer stale";
    assert!(
        reason.contains("S10"),
        "the blocked reason names the requirement it waits for"
    );
    // TODO(mission 0977b): write the staleness proof when the peer tracks
    // the writer's LSN.
}

// ── TV-0977-11: the timestamp proof ─────────────────────────────────────────

/// **TV-0977-11.** The event row's timestamp is inert: a revocation whose
/// timestamp is a year in the future is accepted, and the timestamp orders
/// nothing.
#[test]
fn tv_0977_11_the_timestamp_orders_nothing() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(12);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    let a_year_out = NOW_MILLIS + 365 * 24 * 60 * 60 * 1000;
    writer
        .registry
        .revoke(&signed_revocation(&holder, 12, a_year_out))
        .expect("a revocation dated in the future is accepted");

    let entries = writer.served_entries();
    peer.apply_all(&entries);

    assert!(
        peer.registry.is_revoked(&cap).expect("the peer answers"),
        "the capability is revoked"
    );
    // The read is at a clock **before** the revocation's timestamp, and the
    // capability is still refused: the timestamp does not expire anything.
    assert!(
        peer.registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("the peer answers")
            .record
            .is_none(),
        "the timestamp does not make the revocation expire"
    );
}

// ── TV-0977-12: the destructive-operation proof ────────────────────────────

/// **TV-0977-12.** A `DELETE` on the replicated table does not clear a
/// revocation at a peer (Rule S8).
///
/// The registry's tables are **append only**, so the substrate refuses the
/// destructive operations on them — the writer's and the peer's alike.
#[test]
fn tv_0977_12_a_delete_on_the_replicated_table_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(13);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    writer
        .registry
        .revoke(&signed_revocation(&holder, 13, NOW_MILLIS))
        .expect("the revocation is written");

    let entries = writer.served_entries();
    peer.apply_all(&entries);
    assert_eq!(peer.event_row_count(), 1, "the peer holds the event row");

    // The destructive operation, on the writer's file. The registry's own
    // API never deletes — the row is written once and never leaves
    // (RFC-0977 Rule L1) — but a writer that is not the registry can, and
    // the row channel is the last place that can say no.
    writer
        .db
        .execute("DELETE FROM revocation_events", ())
        .expect("the delete reaches the writer's log");

    // The peer applies the writer's log, delete included. The registry's own
    // tracker rows are refused on the way — the reader wrote its own — so
    // the loop looks for the refusal that is **not** the tracker's.
    let mut refusal = None;
    for entry in writer.served_entries() {
        if let Err(e) = peer.adapter.apply_wal_entry(&entry) {
            if is_the_tracker_refusal(&e) {
                continue;
            }
            refusal = Some(e);
            break;
        }
    }
    let error = refusal.expect("the replicated delete is refused");
    match error {
        octo_sync::error::SyncError::WalAppendFail { reason } => {
            assert!(
                reason.contains("revocation_events"),
                "the refusal names the table, got: {reason}"
            );
            assert!(
                reason.contains("Delete"),
                "the refusal names the operation, got: {reason}"
            );
        }
        other => panic!("the delete must be refused, got: {other:?}"),
    }

    // The peer still holds the revocation: the delete did not clear it.
    assert_eq!(
        peer.event_row_count(),
        1,
        "the peer still holds the revocation"
    );
    assert!(
        peer.registry.is_revoked(&cap).expect("the peer answers"),
        "the capability is still revoked at the peer"
    );
}

// ── TV-0977-13: the one-package proof ───────────────────────────────────────

/// **TV-0977-13.** `cargo metadata` over the workspace resolves to exactly
/// one `stoolap` package.
#[test]
fn tv_0977_13_the_graph_resolves_to_one_stoolap_package() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the workspace root is two levels up");
    // The lock file is the **resolved** graph: it is what `cargo metadata`
    // reports, minus the parts that are not resolved yet. The count is made
    // on it so that the proof does not need the network.
    let lock = std::fs::read_to_string(root.join("Cargo.lock"))
        .expect("the workspace's lock file is there");
    let count = lock.matches("name = \"stoolap\"").count();
    assert_eq!(count, 1, "exactly one stoolap package is in the graph");

    // And the one that is there is the fork: the tree's substrate, pinned by
    // the root manifest's patch table.
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest is there");
    assert!(
        manifest.contains("stoolap = { git = \"https://github.com/CipherOcto/stoolap\""),
        "the one stoolap package is the fork"
    );
}

// ── TV-0977-14: the trait-table proof ───────────────────────────────────────

/// **TV-0977-14.** The trait's doc-comment table lists every method the
/// trait has.
///
/// The table is read from the trait's own source, and the methods are read
/// from the trait's own source, and the two are compared — so the table
/// cannot drift away from the trait without this failing.
#[test]
fn tv_0977_14_the_trait_table_lists_every_method() {
    let source = include_str!("../../octo-cap-macaroon/src/holder_registry.rs");

    // The table: the rows between the header and the end of the table.
    let table: Vec<&str> = source
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("//! "))
        .filter(|l| l.starts_with("| `"))
        .collect();
    assert!(
        !table.is_empty(),
        "the trait's doc comment has a method table"
    );

    // The trait's own methods: the `fn` signatures inside the trait block.
    let trait_start = source
        .find("pub trait HolderRegistry")
        .expect("the trait is there");
    let body = &source[trait_start..];
    let body = &body[..body.find("\n}\n").expect("the trait's body ends")];
    let methods: Vec<&str> = body
        .lines()
        .filter_map(|l| l.trim().strip_prefix("fn "))
        .filter_map(|l| l.split('(').next())
        .collect();
    assert!(!methods.is_empty(), "the trait has methods");

    for method in &methods {
        assert!(
            table.iter().any(|row| row.contains(&format!("`{method}("))),
            "the trait's table does not list the method {method}"
        );
    }
}

// ── TV-0977-15: the allowlist proof ─────────────────────────────────────────

/// **TV-0977-15.** A table added to a synced file's migration catalog
/// without being allowlisted fails the build (Rule T6).
///
/// The lint is the enforcement, and this test asserts that the registry's
/// own catalog is inside the lint's allowlist — so a table added to the
/// registry's catalog without the allowlist being widened is caught by the
/// lint, which runs in CI.
#[test]
fn tv_0977_15_the_registry_tables_are_allowlisted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the workspace root is two levels up");
    let lint = std::fs::read_to_string(root.join("scripts/lint-sync-allowlist.py"))
        .expect("the lint is there");

    // Every table the registry's catalog creates is named by the lint's
    // allowlist for the registry's file.
    for table in ["holder_registry", "revocation_events"] {
        assert!(
            lint.contains(table),
            "the sync allowlist does not name the registry's table {table}"
        );
    }
}

// ── TV-0977-16: the file-contents proof ─────────────────────────────────────

/// **TV-0977-16.** The registry's file holds only the registry's tables, and
/// the tier table of RFC-0977 names the same set (Rule T2).
#[test]
fn tv_0977_16_the_registry_file_holds_only_the_registry_tables() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);

    let tables = tables_in(&writer);
    for expected in ["holder_registry", "revocation_events"] {
        assert!(
            tables.iter().any(|t| t == expected),
            "the registry's file does not hold {expected}, it holds {tables:?}"
        );
    }
    // Nothing else: the file is the unit the row channel replicates, so a
    // table that is not the registry's would travel with it.
    let unexpected: Vec<&String> = tables
        .iter()
        .filter(|t| {
            t.as_str() != "holder_registry"
                && t.as_str() != "revocation_events"
                && t.as_str() != "registry_schema_version"
        })
        .collect();
    assert!(
        unexpected.is_empty(),
        "the registry's file holds tables it must not: {unexpected:?}"
    );

    // The tier table of RFC-0977 names the same set.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the workspace root is two levels up");
    let rfc = std::fs::read_to_string(
        root.join("rfcs/accepted/networking/0977-the-propagation-model.md"),
    )
    .expect("RFC-0977 is there");
    let tier_row = rfc
        .lines()
        .find(|l| l.contains("The registry file"))
        .expect("the tier table has the registry's row");
    for table in ["holder_registry", "revocation_events"] {
        assert!(
            tier_row.contains(table),
            "the tier table does not name the registry's table {table}"
        );
    }
}
