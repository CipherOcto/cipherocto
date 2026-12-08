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
use octo_cap_macaroon::{
    BearerCapsule, HolderRecord, HolderRegistry, LookupAnswer, RegistryError,
};
use octo_time::wall::FixedClock;
use octo_ident::did_forms::canonical_did_from_key;
use octo_ident_storage::holder_registry::StoolapHolderRegistry;
use octo_protocol::authorization::Ed25519SignatureBytes;
use octo_protocol::revocation::RevocationRecord;
use octo_protocol::staleness::Staleness;
use octo_storage_core::Database;
use octo_sync::adapter::DatabaseSyncAdapter;
use octo_sync::advertisement::AdvertisementStore;
use octo_sync::error::SyncError;
use octo_sync::freshness::HeldStateFreshness;
use octo_sync::identity::SyncPeerId;
use octo_sync::types::{SnapshotSet, WriterEpoch, WriterLsn, WriterState};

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
    /// The registry's **tracker** is node-local: it records the version
    /// **this** node applied, and a peer's version line is not this node's.
    /// So the writer's tracker entries are **refused** — by design — and the
    /// substrate consumes their positions as permanently inapplicable, so the
    /// writer's run is not held open over them (RFC-0978 R30).
    ///
    /// That refusal is counted and returned; every other refusal is returned
    /// as the error it is.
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
    /// the reader keeps: the tracker is node-local, so a peer's write names a
    /// table whose rows are never replicated (RFC-0978 R30). The tracker
    /// records one row per applied migration, and the writer's log carries one
    /// further tracker entry — the `CREATE TABLE` that made the table — so the
    /// refusals are the reader's own tracker rows **plus that one**.
    fn apply_all(&self, entries: &[Vec<u8>]) {
        let tracker_refusals = self.apply(entries).expect("the peer applies the entries");
        assert_eq!(
            tracker_refusals,
            self.tracker_row_count() + 1,
            "the only refusals are the registry's own tracker rows and the tracker's own \
             creation: the tracker is node-local, and a peer's version line is not this \
             node's (RFC-0978 R30)"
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
/// The tracker is node-local: it records the version **this** node applied,
/// and a peer's version line is not this node's. The substrate refuses a
/// replicated entry naming it and consumes the position as permanently
/// inapplicable, so the writer's run is not held open (RFC-0978 R30).
///
/// The refusal is a cause of its own — `EntryInapplicable`, not a generic
/// append failure — so the check is on the cause and not on the shape of a
/// message.
fn is_the_tracker_refusal(error: &octo_sync::error::SyncError) -> bool {
    match error {
        octo_sync::error::SyncError::EntryInapplicable { reason } => {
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

// ── The staleness gate, end to end ──────────────────────────────────────────

/// The composition the first cut could not make: a registry whose rows arrive
/// over the row channel, answering `lookup_active` with a verdict derived from
/// what this node holds of the writer **and** from what the writer advertised.
/// Both numbers are in the writer's own number space.
///
/// The peer is an ordinary node: it opened the registry and applied the
/// migrations itself, so it wrote its own tracker rows. That used to make its
/// hold of the writer **permanently torn**, and the fixture used a
/// schema-arrives-over-the-channel peer to get an unbroken hold instead. The
/// tracker is now **node-local** (RFC-0978 R30), so the writer's tracker entries
/// are consumed as permanently inapplicable and the ordinary peer holds an
/// unbroken run — which is the topology a real node is actually in.
///
/// See RFC-0977's Rule F7, RFC-0978 R29 and R30, and mission `0977c`.
struct Gate {
    /// The directory both nodes' files live in, kept alive for the fixture.
    dir: tempfile::TempDir,
    /// The peer whose hold the gate is asked about.
    peer: Node,
    /// The writer's epoch, as the row channel states it.
    epoch: WriterEpoch,
    /// What the peer states it holds of that writer.
    held: WriterState,
    /// The capability the writer minted, which stays **active**.
    cap: [u8; 32],
    /// The peer that established the writer.
    owner: SyncPeerId,
}

impl Gate {
    /// A writer holding one **active** capability, and a peer that has applied
    /// the whole of the writer's log over the row channel.
    ///
    /// The capability stays active on purpose: the verdict is about how much of
    /// the writer's log this node has applied, and a revocation would make the
    /// record absent and the question moot.
    fn new(seed: u8) -> Self {
        let dir = tempfile::tempdir().expect("the temp dir is made");
        let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
        let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

        let holder = holder_with_canonical_did(seed);
        writer
            .registry
            .insert(holder.clone())
            .expect("the holder row is written");

        // The row travels, so the peer holds the writer's state and its cut.
        let entries = writer.served_entries();
        assert!(!entries.is_empty(), "the writer has entries to serve");
        peer.apply(&entries).expect("the peer applies the entries");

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
        assert_eq!(
            peer.adapter
                .held_writer_is_contiguous(epoch)
                .expect("the peer states its contiguity"),
            Some(true),
            "a peer that applied the migrations itself holds an unbroken run: the writer's \
             tracker entries are node-local and are consumed as permanently inapplicable"
        );

        Self {
            cap: holder.cap_root_hash,
            owner: SyncPeerId(WRITER_NODE_ID),
            dir,
            peer,
            epoch,
            held,
        }
    }

    /// The directory the fixture's files live in.
    fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// The instant the fixture's record is read at.
    ///
    /// The record is minted at zero with a ttl of `NOW_MILLIS`, so it is active
    /// at any instant strictly before that. The proof is about the **verdict**,
    /// and reading at an instant where the record has expired would ask a
    /// different question.
    fn clock() -> FixedClock {
        FixedClock::new(NOW_MILLIS - 1)
    }

    /// A registry over the peer's own file, gated by the advertisements in
    /// `store`.
    fn registry(&self, store: Arc<AdvertisementStore>) -> StoolapHolderRegistry {
        StoolapHolderRegistry::from_database(self.peer.db.clone()).with_freshness(Arc::new(
            HeldStateFreshness::with_advertisements(self.peer.adapter.clone(), store),
        ))
    }

    /// The peer's answer, which must carry the record — so that the only
    /// question left is the verdict.
    fn answer(&self, store: Arc<AdvertisementStore>) -> LookupAnswer {
        let answer = self
            .registry(store)
            .lookup_active(&self.cap, &Self::clock())
            .expect("the peer answers");
        assert!(
            answer.record.is_some(),
            "the peer holds the active record, so the only question left is the verdict"
        );
        answer
    }
}

/// **A node behind the writer's own tip is stale, and the safe read yields
/// nothing.**
///
/// The advertisement is the writer's own watermark, above what the peer holds.
/// An answer from here can serve a capability the writer has since revoked, so
/// the verdict is `Stale` and the safe read yields nothing.
#[test]
fn a_node_behind_the_writers_own_tip_answers_stale() {
    let gate = Gate::new(21);
    let store = AdvertisementStore::new();
    store
        .record(
            gate.epoch,
            WriterLsn::from_writers_own_watermark(gate.held.held_lsn + 1),
            gate.owner,
            false,
            true,
            0,
        )
        .expect("the writer's own tip is admissible");

    let answer = gate.answer(Arc::new(store));
    assert_eq!(
        answer.staleness,
        Staleness::Stale,
        "a node behind the writer's own tip is stale"
    );
    assert!(
        answer.authoritative_record().is_none(),
        "the safe read yields nothing for a node that is behind"
    );
}

/// **A node level with the writer's own tip answers normally.**
#[test]
fn a_node_level_with_the_writers_own_tip_answers_authoritatively() {
    let gate = Gate::new(21);
    let store = AdvertisementStore::new();
    store
        .record(
            gate.epoch,
            WriterLsn::from_writers_own_watermark(gate.held.held_lsn),
            gate.owner,
            false,
            true,
            0,
        )
        .expect("the writer's own tip is admissible");

    let answer = gate.answer(Arc::new(store));
    assert_eq!(
        answer.staleness,
        Staleness::Authoritative,
        "a node level with the writer's own tip answers normally"
    );
    assert!(
        answer.authoritative_record().is_some(),
        "a level node serves the capability it holds"
    );
}

/// **A relay's cut cannot promote a behind node.**
///
/// A chunk that does not claim the writer's own tip carries no advertisement,
/// so nothing is recorded and the node cannot claim to be level. It is refused
/// rather than recorded, and the verdict is `Unknown` — never authoritative,
/// and never a promotion.
#[test]
fn a_relays_cut_cannot_promote_a_behind_node() {
    let gate = Gate::new(21);
    let store = AdvertisementStore::new();
    assert!(
        store
            .record(
                gate.epoch,
                WriterLsn::from_writers_own_watermark(gate.held.held_lsn + 1000),
                SyncPeerId(PEER_NODE_ID),
                false,
                false,
                0
            )
            .is_err(),
        "a chunk that does not claim the tip is not an advertisement"
    );

    let answer = gate.answer(Arc::new(store));
    assert_eq!(
        answer.staleness,
        Staleness::Unknown,
        "an inadmissible advertisement cannot make a behind node level"
    );
    assert!(answer.authoritative_record().is_none());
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

/// **A peer that wrote its own tracker holds an unbroken state, and the gate
/// answers authoritatively.**
///
/// This is the topology that was **permanently torn** before R30. A node that
/// applied the registry's migrations itself wrote its own tracker rows, and the
/// writer's tracker entries then named keys the reader already wrote. R22
/// refused them — a peer's write may not replace a row the reader wrote — and
/// those refusals were permanent, so the holes they left could never be filled
/// and the substrate reported the hold as not contiguous for good.
///
/// The tracker is now declared **node-local**: its rows are this node's own and
/// are never replicated. The writer still serves the entries, so the reader
/// learns the positions exist, and the reader consumes them as permanently
/// inapplicable instead of applying them. The run is not held open, and the
/// hold is contiguous.
///
/// The gate therefore answers `Authoritative` here rather than `Torn` — which
/// is the difference between a wallet that verifies capabilities at this peer
/// and a wallet that denies every one of them, permanently.
///
/// See RFC-0978 R30, and mission `0977c`'s C4.
#[test]
fn a_peer_that_wrote_its_own_tracker_holds_an_unbroken_state() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(23);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    let entries = writer.served_entries();
    peer.apply_all(&entries);

    let epoch = writer
        .adapter
        .read_wal_range(0, 1, 1)
        .expect("the writer serves")
        .writer_epoch;
    assert_eq!(
        peer.adapter
            .held_writer_is_contiguous(epoch)
            .expect("the peer states its contiguity"),
        Some(true),
        "the writer's tracker entries are consumed as permanently inapplicable, so the \
         positions they hold are not holes the reader can never fill"
    );

    // The hold is unbroken, so an advertisement saying the peer is level makes
    // the gate answer authoritatively — where before it answered `Torn` for
    // ever and the wallet denied every capability verification at this peer.
    let held = peer
        .adapter
        .held_writer_state(epoch)
        .expect("the peer states what it holds")
        .expect("the peer holds a state for that writer");
    let store = AdvertisementStore::new();
    store
        .record(
            epoch,
            WriterLsn::from_writers_own_watermark(held.held_lsn),
            SyncPeerId(WRITER_NODE_ID),
            false,
            true,
            0,
        )
        .expect("the writer's own tip is admissible");
    let registry = StoolapHolderRegistry::from_database(peer.db.clone()).with_freshness(Arc::new(
        HeldStateFreshness::with_advertisements(peer.adapter.clone(), Arc::new(store)),
    ));
    let verdict = registry.staleness();
    assert_eq!(
        verdict,
        octo_protocol::staleness::Staleness::Authoritative,
        "a peer whose tracker is node-local holds an unbroken run and answers normally"
    );
    assert!(verdict.is_authoritative());
}

/// **The gate's verdict survives a restart.**
///
/// The wallet denies every non-authoritative verdict, so a node that forgot its
/// advertisement on restart would deny every capability verification until it
/// heard from the writer again. The record is persisted, and this proves it
/// over the real path: a second store opened on the same file still
/// discriminates a behind node from a level one.
#[test]
fn the_staleness_gate_survives_a_restart() {
    let gate = Gate::new(22);
    let path = gate.dir().join("advertisements");

    // The node records what the writer advertised, then the process ends.
    {
        let store = AdvertisementStore::open(&path).expect("a first start is an empty record");
        store
            .record(
                gate.epoch,
                WriterLsn::from_writers_own_watermark(gate.held.held_lsn),
                gate.owner,
                false,
                true,
                0,
            )
            .expect("the writer's own tip is admissible");
    }

    // A restart: a new store over the same file, and a registry built over it.
    let reopened = AdvertisementStore::open(&path).expect("the record is read back");
    let answer = gate.answer(Arc::new(reopened));
    assert_eq!(
        answer.staleness,
        octo_protocol::staleness::Staleness::Authoritative,
        "a restarted node that is level still answers normally"
    );
    assert!(answer.authoritative_record().is_some());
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
        peer.tracker_row_count() + 1,
        "the only refusals are the registry's own tracker rows and the tracker's own creation: \
         the tracker is node-local (RFC-0978 R30)"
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

/// **RFC-0957-A2's AC2.** A peer can say **which node revoked** a capability
/// it holds by replication, and it can **check the claim** — the signature
/// covers the record's content address (Rule R6), not its canonical bytes.
///
/// This is the half `a_genuine_row_is_attributed` does not reach: that test
/// attributes a row the same registry wrote, and this one attributes a row that
/// **travelled** — written at the writer, applied at a peer over the row
/// channel, and read back at the peer.
///
/// What the test does **not** claim is R20's limit: a verifying signature is
/// not evidence that the named DID acted. The peer can check that the record
/// verifies and that its key derives the DID it names; it cannot check that the
/// key was used by that party.
#[test]
fn a_peer_attributes_a_revocation_it_received_and_can_check_the_claim() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(32);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    let revocation = signed_revocation(&holder, 32, NOW_MILLIS);
    writer
        .registry
        .revoke(&revocation)
        .expect("the revocation is written");

    let entries = writer.served_entries();
    peer.apply_all(&entries);

    let (event_id, attribution) = peer
        .registry
        .revocation_event(&cap)
        .expect("the peer answers")
        .expect("the peer holds the event row");

    let record = match attribution {
        RevocationAttribution::Attributed(record) => record,
        RevocationAttribution::Unattributed { reason } => {
            panic!("a genuine replicated row must be attributed, got unattributed: {reason}")
        }
    };

    assert_eq!(
        record.cap_root_hash, cap,
        "the record names the capability it revokes"
    );
    assert_eq!(
        record.revoked_by_did.as_str(),
        revocation.revoked_by_did.as_str(),
        "the peer names the revoker the writer named"
    );
    assert_eq!(
        record.revoker_pub, revocation.revoker_pub,
        "the peer holds the key the claim is made under"
    );
    // The claim is checkable: the event id the peer holds **is** the record's
    // content address, and the signature verifies over that address.
    assert_eq!(
        event_id.as_bytes(),
        record.content_address().as_bytes(),
        "the event id the peer holds is the record's content address (R6)"
    );
    record
        .check()
        .expect("the record verifies: the signature covers the content address, and the key derives the DID it names");
}

/// **RFC-0957-A2's AC5, first half.** A plain holder record from a peer is
/// never applied **as a revocation** (Design Goals' G5: "a non-revocation row
/// is never accepted as one").
///
/// The writer's log carries a holder row and nothing else — it never revokes —
/// and the peer applies the whole of it. The peer holds the holder row, holds
/// **no** revocation row, and answers the capability active.
///
/// The property is structural today: a `HolderRecord` carries no revocation
/// state, and a holder row is written to the holder table. That is exactly why
/// it is worth pinning — the failure mode is a read or apply path that begins
/// treating a holder record as revocation state, and this test fails when one
/// does. It is the half AC5's second half (`tv_0977_5`) does not reach: that
/// test is about a revocation row whose signature does not verify, and this one
/// is about a row that is not a revocation at all.
#[test]
fn a_plain_holder_record_from_a_peer_is_never_applied_as_a_revocation() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(31);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    // The writer never revokes: its log is the schema, the holder row, and the
    // tracker's own rows.
    let entries = writer.served_entries();
    peer.apply_all(&entries);

    assert_eq!(peer.holder_row_count(), 1, "the peer holds the holder row");
    assert_eq!(
        peer.event_row_count(),
        0,
        "a plain holder record wrote no revocation row"
    );
    assert!(
        !peer.registry.is_revoked(&cap).expect("the peer answers"),
        "the capability is active at the peer: a holder record is not a revocation"
    );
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

/// **A second revoke of the same capability reuses the first row, and is a
/// no-op** (RFC-0977 Rule F2.1).
///
/// F2.1 requires that a second revoke of the same capability **reuse** the
/// first event row's `revoked_at_millis_unix` and its signature, so the second
/// write is byte-identical and the duplicate insert is a no-op rather than a
/// violation. The fixture revokes twice at **different instants**, so the two
/// records the caller signs are genuinely different: without the reuse the
/// second write would carry a different wall clock, hash to a different
/// address, and collide with `UNIQUE(cap_root_hash)` as a violation.
///
/// **The proof asserts on the stored row, not only on the return value.** The
/// row must still carry the **first** revocation's timestamp and the **first**
/// record's content address. A second row would be caught by the count, but a
/// write that was refused and reported as a success would not be — which is why
/// the return value is asserted as well, and why this gate fails when the reuse
/// is removed: without it `revoke()` writes the caller's own record, the
/// substrate refuses it, and the read-back reports a key conflict.
///
/// **What this replaced.** The gate here used to assert that a second,
/// different revocation of the same capability is a `RevocationKeyConflict`.
/// That is the model **before** F2.1's reuse: with the reuse implemented, a
/// second revoke of the same capability is a no-op by rule, so the writer's
/// conflict arm is no longer reachable through `revoke()` — it needs a row this
/// method did not write. The arm stays as a reported cause rather than being
/// deleted, and the peer-side cause it belongs to is owned by the mission
/// `a-peer-can-hold-two-revocation-rows-for-one-capability`.
#[test]
fn a_second_revoke_of_the_same_capability_reuses_the_first_row() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let holder = holder_with_canonical_did(12);
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");

    let first = signed_revocation(&holder, 12, NOW_MILLIS);
    writer
        .registry
        .revoke(&first)
        .expect("the first revocation is written");

    // The same authority, over the same capability, a second later: the record
    // the caller signs is a different one, and its content address differs.
    let second = signed_revocation(&holder, 12, NOW_MILLIS + 1_000);
    assert_ne!(
        first.content_address(),
        second.content_address(),
        "the fixture must actually differ, or this proof proves nothing"
    );
    writer
        .registry
        .revoke(&second)
        .expect("the second revoke is a no-op, not a violation and not a conflict");

    assert_eq!(writer.event_row_count(), 1, "one row");

    let rows = writer
        .db
        .query(
            "SELECT event_id, revoked_at_millis_unix FROM revocation_events WHERE cap_root_hash = ?",
            (holder.cap_root_hash.to_vec(),),
        )
        .expect("the event table is readable");
    let row = rows
        .into_iter()
        .next()
        .expect("the row is there")
        .expect("the row is readable");
    let event_id = row.get::<Vec<u8>>(0).expect("the event_id reads");
    let at = row.get::<i64>(1).expect("the timestamp reads");

    assert_eq!(
        event_id,
        first.content_address().as_bytes().to_vec(),
        "the stored row is the FIRST revocation's content address: the second \
         revoke reused it rather than writing its own"
    );
    assert_eq!(
        at,
        i64::try_from(NOW_MILLIS).expect("the fixture timestamp fits"),
        "the stored row still carries the FIRST revocation's timestamp: F2.1's reuse"
    );
}

/// **A peer holds two revocation rows for one capability, and the apply says
/// nothing.**
///
/// This pins today's behaviour, and it is a defect rather than a property. Two
/// writers revoke the same capability at different instants, so the two event
/// rows differ in `event_id` — the primary key — and agree on `cap_root_hash`,
/// which `idx_unique_revocation_cap` declares UNIQUE. The writer refuses the
/// second write; **the peer's replicated apply installs it**, because the apply
/// enforces a primary-key conflict and not a unique-index one. The peer then
/// holds two rows for one capability and no cause is reported.
///
/// **The capability stays revoked**, so no capability is revived by this: the
/// read predicate is presence-only (RFC-0977 Rule F6). What breaks is the
/// per-capability bound and the attribution, which reads one of the two rows.
/// The mission `a-peer-can-hold-two-revocation-rows-for-one-capability` owns
/// the fix, which is the substrate's; this gate is here so that the day the
/// A peer that holds two revocation rows for one capability **says so**.
///
/// The gate above pins the defect: the second row is installed with no cause
/// reported. This one pins the mitigation, which is narrower than a refusal and
/// must not be mistaken for one — the registry cannot refuse a row the substrate
/// has already installed, so what it does is refuse to be silent. The capability
/// stays revoked, and the bound violation reaches the operator under its own
/// target.
#[test]
fn a_peer_holding_two_rows_for_one_capability_reports_the_bound_violation() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer_a = Node::open(&dir.path().join("a"), WRITER_NODE_ID);
    let writer_b = Node::open(&dir.path().join("b"), [9u8; 32]);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(12);
    writer_a
        .registry
        .insert(holder.clone())
        .expect("writer A holds the holder row");
    writer_b
        .registry
        .insert(holder.clone())
        .expect("writer B holds the holder row");

    let first = signed_revocation(&holder, 12, NOW_MILLIS);
    writer_a.registry.revoke(&first).expect("writer A revokes");
    let second = signed_revocation(&holder, 12, NOW_MILLIS + 1_000);
    writer_b.registry.revoke(&second).expect("writer B revokes");

    peer.apply_all(&writer_a.served_entries());
    for entry in writer_b.served_entries() {
        let _ = peer.adapter.apply_wal_entry(&entry);
    }
    assert_eq!(
        peer.event_row_count(),
        2,
        "the fixture must reach the state the mitigation is about"
    );

    // Before the sweep the channel knows nothing: detection is a pass, not a
    // property of the rows.
    assert_eq!(
        peer.registry.unattributed_report_summary().duplicated,
        0,
        "nothing is reported until the sweep runs"
    );

    let summary = peer
        .registry
        .report_unattributed_revocations()
        .expect("the peer sweeps");
    assert_eq!(
        summary.duplicated, 1,
        "the peer must name the capability holding two revocation rows"
    );
    assert_eq!(summary.duplicates_suppressed, 0);

    // The revocation still stands: two rows answer revoked exactly as one does,
    // and the mitigation must not revive anything.
    assert!(
        peer.registry
            .is_revoked(&holder.cap_root_hash)
            .expect("the peer answers"),
        "the capability is revoked at the peer"
    );

    // A second sweep reports nothing new: the trigger is once per capability.
    let again = peer
        .registry
        .report_unattributed_revocations()
        .expect("the peer sweeps again");
    assert_eq!(again.duplicated, 1);
}

/// substrate enforces the index, it fails and says so.
#[test]
fn a_peer_holds_two_revocation_rows_for_one_capability_when_two_writers_revoke() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer_a = Node::open(&dir.path().join("a"), WRITER_NODE_ID);
    let writer_b = Node::open(&dir.path().join("b"), [9u8; 32]);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(12);
    writer_a
        .registry
        .insert(holder.clone())
        .expect("writer A holds the holder row");
    writer_b
        .registry
        .insert(holder.clone())
        .expect("writer B holds the holder row");

    let first = signed_revocation(&holder, 12, NOW_MILLIS);
    writer_a.registry.revoke(&first).expect("writer A revokes");
    let second = signed_revocation(&holder, 12, NOW_MILLIS + 1_000);
    writer_b.registry.revoke(&second).expect("writer B revokes");

    peer.apply_all(&writer_a.served_entries());
    assert_eq!(peer.event_row_count(), 1, "the peer holds A's revocation");

    // B's log is applied entry by entry. Two kinds of refusal are expected and
    // are not this defect: the tracker entries, which are node-local and
    // refused by design, and B's **holder** row, which collides with A's on the
    // primary key and is refused as not orderable. What must not happen — and
    // does — is a refusal naming `revocation_events`: the conflicting
    // revocation row is installed with no cause reported.
    let mut other_refusals = Vec::new();
    for entry in writer_b.served_entries() {
        if let Err(error) = peer.adapter.apply_wal_entry(&entry) {
            if !is_the_tracker_refusal(&error) {
                other_refusals.push(format!("{error:?}"));
            }
        }
    }
    assert!(
        !other_refusals
            .iter()
            .any(|refusal| refusal.contains("revocation_events")),
        "the substrate reported a cause for the conflicting revocation row, so \
         the per-capability bound is enforced on the apply path and this gate is \
         out of date: {other_refusals:?}"
    );

    assert_eq!(
        peer.event_row_count(),
        2,
        "the peer holds TWO revocation rows for one capability: the unique index \
         is not enforced on the replicated apply path"
    );
    assert!(
        peer.registry
            .is_revoked(&holder.cap_root_hash)
            .expect("the peer answers"),
        "the capability is revoked at the peer: the defect does not revive it"
    );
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

// ── TV-0977-9 and TV-0977-10: the snapshot route and the staleness mark ────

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
/// **TV-0977-9.** A peer that missed the WAL window converges by snapshot.
///
/// **This vector used to assert that the route was blocked, and it was wrong.**
/// It carried a reason string saying "the reader has no public path that
/// installs a snapshot segment into a live reader and advances its watermark to
/// the snapshot's cut", and its only assertion was that the string contained
/// `"R13"` — **a property of its own literal, which no change to the tree could
/// ever fail.** A gate that cannot fail is not a gate, and a vector that says
/// *blocked* when the route has landed is as false as one that passes for the
/// wrong reason. `DatabaseSyncAdapter::install_snapshot` exists, and
/// `octo-storage-core`'s TV-0978-12 proves a snapshot installs into a live
/// reader and sets its watermark to the cut.
///
/// **What is executed here is the half this crate can reach.** The reader this
/// proof opens is a **live** one, and its install path is asserted to be the
/// adapter's own rather than the trait's default refusal: an adapter that could
/// not install would answer
/// [`SyncError::SnapshotInstallUnsupported`], and this reader does not — it
/// reaches the substrate and is refused there, for a reason about the bytes.
/// **That assertion can fail**: delete the override and it does.
///
/// **What is still blocked, and why, is stated rather than dressed up.** The
/// full convergence proof — a peer that missed the window taking the registry's
/// own `revocation_events` snapshot and converging — needs the engine's
/// `table_id_for_name` to build a [`SnapshotSet`] for that table. That function
/// is engine-only and `octo-storage-core` **deliberately does not re-export it**
/// (RFC-0206 §Substrate Re-export Block excludes the inner `Database`), so
/// reaching it from here would either take a direct `stoolap` dependency from a
/// Layer C crate or invert the layer model. **That is a substrate API decision,
/// not a missing feature**, and it is the same blocker AC10 records. The proof
/// that the route works therefore lives in `octo-storage-core`, which may name
/// the engine: `revocation_snapshot_on_append_only` and
/// `snapshot_install_cannot_shadow_a_held_row`.
///
/// So this vector does not claim convergence, and does not claim a block that
/// has been lifted. It pins the one fact it can stand behind.
#[test]
fn tv_0977_9_the_live_reader_has_a_snapshot_install_path_and_the_registry_proof_is_blocked() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    // A set with no segments. The substrate refuses it — but **where** it is
    // refused is the fact under test: an adapter with no install path answers
    // `SnapshotInstallUnsupported` from the trait default, and never reaches the
    // engine at all.
    let empty = SnapshotSet {
        segments: vec![],
        cut: 0,
        writer_epoch: 0,
    };
    let refused = peer
        .adapter
        .install_snapshot(&empty)
        .expect_err("an empty set is refused");

    assert!(
        !matches!(refused, SyncError::SnapshotInstallUnsupported { .. }),
        "the live reader must have a real install path; the trait's default \
         refusal would mean no snapshot can reach this reader at all, which is \
         the claim this vector used to make and the tree has since disproved: \
         got {refused:?}"
    );

    // And the refusal it does give is the substrate's own, about the bytes —
    // not a wrapper around an unimplemented path.
    let reason = format!("{refused:?}");
    assert!(
        reason.contains("install_snapshot_bytes"),
        "the refusal must come from the substrate's install, got: {reason}"
    );
}

/// **TV-0977-10.** A peer that is behind the writer refuses or marks its
/// answer stale until it has caught up (Rule F7).
///
/// **Executed.** This vector was blocked on Rule S10 — "the registry has no
/// watermark to compare and cannot mark an answer stale" — and that is no
/// longer true: the peer tracks what it holds of the writer, the writer's own
/// advertised watermark is recorded when it is admissible, and the comparison
/// marks the answer. A vector that says *blocked* when it is met is as false as
/// one that passes for the wrong reason, so it is executed here.
///
/// The **snapshot-restore** half of the vector's wording is a different
/// question. TV-0977-9 above records where it stands: the install route exists
/// and is wired, and what is still blocked is driving it through the registry's
/// own table from this crate. What is proved here is the marking, over a peer
/// that is behind the writer's advertised watermark.
#[test]
fn tv_0977_10_a_peer_behind_the_writer_marks_its_answer_stale() {
    use octo_sync::advertisement::AdvertisementStore;
    use octo_sync::freshness::HeldStateFreshness;
    use octo_sync::identity::SyncPeerId;

    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let peer = Node::open(&dir.path().join("peer"), PEER_NODE_ID);

    let holder = holder_with_canonical_did(24);
    let cap = holder.cap_root_hash;
    writer
        .registry
        .insert(holder.clone())
        .expect("the holder row is written");
    let entries = writer.served_entries();
    peer.apply(&entries).expect("the peer applies the entries");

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

    // The writer has moved past what the peer holds: its own advertised
    // watermark is above the peer's cut.
    let store = AdvertisementStore::new();
    store
        .record(
            epoch,
            WriterLsn::from_writers_own_watermark(held.held_lsn + 1),
            SyncPeerId(WRITER_NODE_ID),
            false,
            true,
            0,
        )
        .expect("the writer's own tip is admissible");
    let registry = StoolapHolderRegistry::from_database(peer.db.clone()).with_freshness(Arc::new(
        HeldStateFreshness::with_advertisements(peer.adapter.clone(), Arc::new(store)),
    ));

    // The record is there and active — the peer holds it — and the answer is
    // still marked, because a node that is behind cannot vouch for it.
    let answer = registry
        .lookup_active(&cap, &FixedClock::new(NOW_MILLIS - 1))
        .expect("the peer answers");
    assert!(
        answer.record.is_some(),
        "the peer holds the record: the verdict is about how much it has applied, \
         not about whether the row is there"
    );
    assert_eq!(
        answer.staleness,
        octo_protocol::staleness::Staleness::Stale,
        "a peer behind the writer's advertised watermark marks its answer"
    );
    assert!(
        answer.authoritative_record().is_none(),
        "the safe read refuses a node that is behind"
    );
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

// ── The node-local tracker ──────────────────────────────────────────────────

/// **The per-node table in the synced file is node-local, and the lint that
/// guards the file can see it.**
///
/// The registry's file is the unit the row channel replicates (RFC-0977 Rule
/// T2), and it holds three tables. The third — the migration **tracker** — is
/// per-node bookkeeping: it records the version **this** node applied, and every
/// node that opens the registry applies the migrations itself. So every node
/// writes its own tracker rows, and the writer's tracker entries name keys the
/// reader already wrote.
///
/// It is declared **NODE LOCAL**, so the substrate consumes those entries as
/// permanently inapplicable instead of applying them, and the hold stays
/// unbroken — which is what
/// `a_peer_that_wrote_its_own_tracker_holds_an_unbroken_state` proves.
///
/// The sync allowlist forbids a table in a synced file that is not accounted
/// for, and this table is accounted for by its kind and not by the allowlist:
/// the allowlist is the set of tables that **replicate**, and a node-local table
/// does not. The lint that guards it used to be blind here — it read SQL
/// catalogs and scanned only `crates/octo-audit` for DDL declared in Rust, and
/// the tracker is created by `octo_storage_core`'s `apply_pending` through
/// `with_tracker_table`. It now reads the crates that can create a table in a
/// synced file, and a `CREATE TABLE` whose name is not a literal must declare
/// `NODE LOCAL`.
///
/// See RFC-0978 R30, and mission `0977c`'s C4.
#[test]
fn the_per_node_table_in_the_synced_file_is_node_local() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = Node::open(&dir.path().join("writer"), WRITER_NODE_ID);
    let tables = tables_in(&writer);
    let tracker = octo_ident_storage::migrations::REGISTRY_SCHEMA_VERSION_TABLE;

    assert!(
        tables.iter().any(|t| t == tracker),
        "the synced file holds the per-node tracker {tracker}: {tables:?}"
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the workspace root is two levels up");
    let lint = std::fs::read_to_string(root.join("scripts/lint-sync-allowlist.py"))
        .expect("the lint is there");
    assert!(
        !lint.contains(tracker),
        "the sync allowlist names the tracker {tracker}: a node-local table is accounted \
         for by its kind, and the allowlist is the set of tables that replicate"
    );
    assert!(
        lint.contains("NODE LOCAL"),
        "the lint no longer enforces that a CREATE TABLE it cannot name declares NODE LOCAL, \
         so the next per-node table walks straight through the gap this one did"
    );
}
