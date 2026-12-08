//! The composition root's gates.
//!
//! `crates/octo-network/src/sync/composition.rs` is the one place that composes
//! a session and a registry, and the two missions that named it —
//! `nothing-composes-a-sync-session-and-a-holder-registry` and
//! `the-revocation-row-channel-has-no-composition-root` — agree that landing two
//! roots is the failure mode. These tests pin what the root decides:
//!
//! - a composed node answers **through** the session's freshness source, so a
//!   caller cannot get a replicating registry that silently answers
//!   `Authoritative`;
//! - the advertisement record is **persisted** under the node's own directory,
//!   so a restart keeps the verdict instead of denying every capability
//!   verification until the node hears from the writer again;
//! - a node that **cannot sync** never answers authoritatively, which is
//!   RFC-0957-A2's R16 made enforceable;
//! - a caller that names its **own** record location is refused, because a
//!   second location is a second root.

use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};
use octo_cap_macaroon::{BearerCapsule, HolderRecord, HolderRegistry};
use octo_ident::did_forms::canonical_did_from_key;
use octo_network::sync::composition::{
    advertisement_record_path, open_replicating_registry, open_unsynced_registry, CompositionError,
    ReplicatingNode,
};
use octo_protocol::authorization::Ed25519SignatureBytes;
use octo_protocol::revocation::RevocationRecord;
use octo_protocol::staleness::Staleness;
use octo_sync::config::{SyncConfig, SyncRole};
use octo_sync::envelope::WalTailChunk;
use octo_sync::identity::SyncPeerId;
use octo_time::wall::FixedClock;

const MISSION: [u8; 32] = [0xAB; 32];
const ROOT_KEY: [u8; 32] = [0xCD; 32];
/// The clock the proofs read the holder records at.
///
/// A fixed instant, so that a proof is a fact about the registry and not about
/// the wall clock of the machine that ran it.
const NOW_MILLIS: u64 = 1_700_000_000_000;

fn config() -> SyncConfig {
    config_for(0x11)
}

/// A node's configuration. The key fixes the node's identity — its `SyncNodeId`
/// is derived from the public key and the mission — so **two nodes of one
/// fixture must not share one**, or the substrate is asked to hold two files
/// under one identity and the freshness source cannot tell a foreign writer
/// from the node's own.
fn config_for(key: u8) -> SyncConfig {
    SyncConfig::new(MISSION, SyncRole::Replicator, vec![key; 32])
}

/// A holder record whose `holder_did` is the **canonical** DID of its key.
///
/// The seed fixes the key pair, so the holder and the revocation that follows
/// are made by the same party, and the writer's authority check has something
/// true to compare.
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

/// Carry the writer's entries to the reader, the way the row channel does.
///
/// The writer serves its own range through its adapter; the reader applies it
/// through its **session**, which is what binds the peer that established the
/// writer's epoch (RFC-0978's R19 and R24). The chunk names the writer's own
/// epoch, which the writer states through `own_writer`.
fn deliver(writer: &ReplicatingNode, reader: &ReplicatingNode) {
    deliver_chunk(writer, reader, true);
}

/// Deliver the writer's entries in a chunk that does **not** claim the writer's
/// tip.
///
/// This is the relay's shape: the entries arrive, and nothing in them says where
/// the writer is. Under RFC-0978's R29 the session records no advertisement for
/// such a chunk, so the reader holds a writer it cannot compare against — which
/// is the state the gate must answer `Unknown` for.
fn deliver_without_tip(writer: &ReplicatingNode, reader: &ReplicatingNode) {
    deliver_chunk(writer, reader, false);
}

fn deliver_chunk(writer: &ReplicatingNode, reader: &ReplicatingNode, is_last: bool) {
    let adapter = writer.session.adapter();
    let own = adapter
        .own_writer()
        .expect("the writer states its own writer")
        .expect("a node that wrote rows is a writer");
    let to = adapter.current_lsn().expect("the writer has an LSN");
    let served = adapter
        .read_wal_range(0, 1, to)
        .expect("the writer serves its range");

    let chunk = WalTailChunk {
        from_lsn: 1,
        to_lsn: to,
        writer_epoch: own.writer_epoch,
        entries: served.entries,
        is_last,
    };
    reader
        .session
        .apply_wal_tail(SyncPeerId([0xE1; 32]), &chunk)
        .expect("the reader applies the writer's tail");
}

/// **A composed node answers through the session's freshness source.**
///
/// A registry built without a source answers `Authoritative`, so this is the
/// gate that the composition did what it exists to do. **The discriminating
/// case is a node that holds a writer**: a node holding none answers
/// `Authoritative` *with* a source, because there is no writer it could be
/// behind — so asserting on a fresh node would pass whether or not the source
/// was attached, and a gate that cannot fail is not a gate. Once the node holds
/// a writer's entries it must stop claiming authority.
#[test]
fn a_composed_node_that_holds_a_writer_does_not_claim_authority() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = open_replicating_registry(
        dir.path().join("writer.db").to_str().expect("utf-8 path"),
        &dir.path().join("writer-home"),
        config(),
        &ROOT_KEY,
    )
    .expect("the writer composes");
    let reader = open_replicating_registry(
        dir.path().join("reader.db").to_str().expect("utf-8 path"),
        &dir.path().join("reader-home"),
        config(),
        &ROOT_KEY,
    )
    .expect("the reader composes");

    // A composed node already holds its **own** writer — opening the file with
    // the sync makes it one — and a node cannot be behind itself, so this is
    // `Authoritative` with or without a source. Asserting here would prove
    // nothing, which is why the gate is the next assertion.
    assert_eq!(
        reader.registry.staleness(),
        Staleness::Authoritative,
        "a node holding only its own writer is level by construction"
    );

    // The writer writes a row, and the reader takes the writer's entries.
    writer
        .registry
        .insert(holder_with_canonical_did(1))
        .expect("the writer writes its holder record");
    deliver(&writer, &reader);

    // The reader now holds everything the writer had, so it is level — and a
    // node that is level answers as authoritative. **That is correct**, and it
    // is why this gate cannot stop here: a source-less registry would answer
    // the same.
    assert_eq!(
        reader.registry.staleness(),
        Staleness::Authoritative,
        "a reader level with the writer may speak for it"
    );

    // The writer writes again, and the reader hears the writer's **own** tip —
    // an admissible advertisement, recorded by the peer that delivered the
    // entries. The reader's hold is now behind it.
    writer
        .registry
        .insert(holder_with_canonical_did(2))
        .expect("the writer writes a second record");
    let tip = writer
        .session
        .adapter()
        .own_writer()
        .expect("the writer states its own writer")
        .expect("the writer is a writer");
    reader
        .session
        .advertisements()
        .record(
            tip.writer_epoch,
            octo_sync::types::WriterLsn::from_writers_own_watermark(tip.writer_lsn),
            SyncPeerId([0xE1; 32]),
            false,
            true,
            NOW_MILLIS,
        )
        .expect("the writer's own tip is an admissible advertisement");

    assert_eq!(
        reader.registry.staleness(),
        Staleness::Stale,
        "a reader whose hold is below the writer's advertised tip must not \
         answer as authoritative: that is the fail-open the composition root \
         exists to close, and a source-less registry answers Authoritative here"
    );
}

/// **A revocation on node A reaches node B through the composed root.**
///
/// This is RFC-0957-A2's AC1 at the mechanism's own level: A commits a
/// revocation, A's row channel serves it, B's **session** applies it, and B's
/// registry refuses the capability. The two nodes are composed by the root this
/// module exists to be, so the path exercised is the one a node would take —
/// not a hand-built stand-in.
///
/// The elapsed time is measured and asserted against RFC-0957-A1's G4 window
/// (thirty seconds from the writer's commit to every peer in the peer set).
/// What this proves is the mechanism's latency over two in-process nodes; it is
/// **not** a measurement of a deployed peer set, and the mission records that
/// difference rather than rounding it up.
#[test]
fn a_revocation_on_one_node_reaches_the_other_through_the_composed_root() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = open_replicating_registry(
        dir.path().join("writer.db").to_str().expect("utf-8 path"),
        &dir.path().join("writer-home"),
        config(),
        &ROOT_KEY,
    )
    .expect("the writer composes");
    let reader = open_replicating_registry(
        dir.path().join("reader.db").to_str().expect("utf-8 path"),
        &dir.path().join("reader-home"),
        config(),
        &ROOT_KEY,
    )
    .expect("the reader composes");

    let record = holder_with_canonical_did(1);
    writer
        .registry
        .insert(record.clone())
        .expect("the writer holds the capability");

    // The writer commits the revocation, and the clock starts.
    let committed_at = std::time::Instant::now();
    writer
        .registry
        .revoke(&signed_revocation(&record, 1, NOW_MILLIS))
        .expect("the revocation is written");

    deliver(&writer, &reader);
    let elapsed = committed_at.elapsed();

    assert!(
        reader
            .registry
            .is_revoked(&record.cap_root_hash)
            .expect("the reader answers whether it is revoked"),
        "the reader holds the revocation event row"
    );

    let answer = reader
        .registry
        .lookup_active(&record.cap_root_hash, &FixedClock::new(NOW_MILLIS))
        .expect("the reader answers the lookup");
    assert!(
        answer.record.is_none(),
        "the reader refuses the capability: the revocation reached it"
    );

    // B's **holder record** carries no revocation state at all: the revocation
    // is an event row, and the record it was written against is untouched.
    let held = reader
        .registry
        .lookup_by_ask(
            record.ask_id.as_ref().expect("the record names an ask"),
            record.kind,
        )
        .expect("the reader answers the holder lookup")
        .expect("the reader still holds the holder record");
    assert_eq!(
        held.cap_root_hash, record.cap_root_hash,
        "the holder record itself is unchanged; the revocation is a separate row"
    );

    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "the delivery is inside RFC-0957-A1's G4 window of thirty seconds: {elapsed:?}"
    );
}

/// **The advertisement record is persisted under the node's own directory.**
///
/// The path is the composition root's decision — `<octo_home>/network/` — and a
/// record written through the session's store lands on disk there, so a restart
/// reads it back rather than starting with no memory of it.
#[test]
fn the_advertisement_record_is_persisted_and_read_back_after_a_restart() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let record = advertisement_record_path(dir.path());
    assert!(
        record.ends_with("network/sync-advertisement-record.bin"),
        "the record lives under the node's own network directory: {record:?}"
    );

    let registry_path = dir.path().join("registry.db");
    let node = open_replicating_registry(
        registry_path.to_str().expect("utf-8 path"),
        dir.path(),
        config(),
        &ROOT_KEY,
    )
    .expect("the node composes");

    // An admissible advertisement: a real writer, the writer's own tip, and the
    // node's own writer vouching for it.
    node.session
        .advertisements()
        .record(
            7,
            octo_sync::types::WriterLsn::from_writers_own_watermark(42),
            octo_sync::identity::SyncPeerId([0xE1; 32]),
            true,
            true,
            1_700_000_000_000,
        )
        .expect("the advertisement is admissible and is written down");

    assert!(
        record.exists(),
        "the record is on disk, so a restart can read it: {record:?}"
    );

    // The restart: a second node over the same directory reads the record back.
    let restarted = open_replicating_registry(
        registry_path.to_str().expect("utf-8 path"),
        dir.path(),
        config(),
        &ROOT_KEY,
    )
    .expect("the restarted node composes");
    assert!(
        restarted.session.advertisement(7).is_some(),
        "a restarted node keeps the advertisement it recorded, so its verdict \
         survives the restart instead of denying every verification until it \
         hears from the writer again"
    );
}

/// **A node that cannot sync never answers authoritatively.**
///
/// RFC-0957-A2's R16: a node that holds the registry and serves requests
/// against it MUST open the file with the sync, and a node that cannot sync
/// MUST NOT serve authoritative answers. Before the composition root, the only
/// way to build a registry that does not sync answered `Authoritative`.
#[test]
fn a_node_that_cannot_sync_never_answers_authoritatively() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let registry =
        open_unsynced_registry(dir.path().join("registry.db").to_str().expect("utf-8 path"))
            .expect("the unsynced node opens");

    assert_eq!(
        registry.staleness(),
        Staleness::Unknown,
        "a node that cannot sync may not claim authority: Unknown is the \
         verdict that says it does not know what it is missing"
    );
}

/// **A caller that names its own advertisement record is refused.**
///
/// Two locations for a node's memory is two roots with two ideas of where that
/// memory lives, and the second would silently reopen the decision the first
/// settled.
#[test]
fn a_second_advertisement_location_is_refused() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let elsewhere = dir.path().join("somewhere-else.bin");
    let error = open_replicating_registry(
        dir.path().join("registry.db").to_str().expect("utf-8 path"),
        dir.path(),
        config().with_advertisement_path(elsewhere.clone()),
        &ROOT_KEY,
    )
    .expect_err("a caller-supplied record location is refused");

    assert!(
        matches!(error, CompositionError::AdvertisementPathAlreadySet(_)),
        "the refusal must name the conflict rather than silently pick one: {error:?}"
    );
    assert!(
        !elsewhere.exists(),
        "the refused call must not have written anything"
    );
}

/// **A record that exists and does not decode is refused, not read as empty.**
///
/// Starting with no memory of a record this node wrote would turn a corrupt file
/// into a fail-open gate, which is the opposite of what persisting is for. This
/// gate is why the composition root's persistence is worth having: the refusal
/// is the store's, and the root does not paper over it.
#[test]
fn a_record_that_does_not_decode_refuses_the_node() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let record = advertisement_record_path(dir.path());
    std::fs::create_dir_all(record.parent().expect("the record has a parent"))
        .expect("the network directory is made");
    std::fs::write(&record, b"this is not an advertisement record").expect("the file is written");

    let error = open_replicating_registry(
        dir.path().join("registry.db").to_str().expect("utf-8 path"),
        dir.path(),
        config(),
        &ROOT_KEY,
    )
    .expect_err("a record that does not decode refuses the node");

    assert!(
        matches!(error, CompositionError::Session(_)),
        "the refusal must come from building the session, which is where the \
         record is read: {error:?}"
    );
}

/// The record's directory is created by the root, so a node whose
/// `<octo_home>` has no `network/` yet still composes.
#[test]
fn the_node_directory_is_created_by_the_composition_root() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let octo_home: &Path = dir.path();
    assert!(
        !octo_home.join("network").exists(),
        "the fixture starts without the node's network directory"
    );

    open_replicating_registry(
        dir.path().join("registry.db").to_str().expect("utf-8 path"),
        octo_home,
        config(),
        &ROOT_KEY,
    )
    .expect("the node composes");

    assert!(
        octo_home.join("network").is_dir(),
        "the composition root created the directory its record lives in"
    );
}

/// **A node holding a writer it cannot compare against answers `Unknown`, and
/// a restart keeps the comparison once it has heard the writer.**
///
/// This is what a node answers *before* it hears from a writer again, which is
/// the window the gate exists for. The first half is the fail-closed
/// consequence: a node that holds another writer's entries but no advertisement
/// for that writer cannot tell whether it is behind, so it answers `Unknown` —
/// never authoritative — and the wallet's `authoritative_record()` yields
/// nothing until the node hears from the writer. The second half is why the
/// record is persisted at all: a restart keeps what the node heard, so the
/// comparison is not thrown away.
#[test]
fn a_node_holding_a_writer_it_cannot_compare_answers_unknown() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = open_replicating_registry(
        dir.path().join("writer.db").to_str().expect("utf-8 path"),
        &dir.path().join("writer-home"),
        config_for(0x51),
        &ROOT_KEY,
    )
    .expect("the writer composes");
    let reader = open_replicating_registry(
        dir.path().join("reader.db").to_str().expect("utf-8 path"),
        &dir.path().join("reader-home"),
        config_for(0x61),
        &ROOT_KEY,
    )
    .expect("the reader composes");

    // The writer writes, and the reader takes the entries in a chunk that does
    // **not** claim the tip — so no advertisement is recorded, and nothing told
    // the reader where the writer says it is.
    writer
        .registry
        .insert(holder_with_canonical_did(1))
        .expect("the writer writes its holder record");
    deliver_without_tip(&writer, &reader);

    assert_eq!(
        reader.registry.staleness(),
        Staleness::Unknown,
        "a node holding another writer's entries with no advertisement for that \
         writer cannot tell whether it is behind, so it may not claim authority"
    );

    // The reader hears the writer's own tip, and the comparison becomes
    // possible. The record is written down, so a restart keeps it.
    let tip = writer
        .session
        .adapter()
        .own_writer()
        .expect("the writer states its own writer")
        .expect("the writer is a writer");
    reader
        .session
        .advertisements()
        .record(
            tip.writer_epoch,
            octo_sync::types::WriterLsn::from_writers_own_watermark(tip.writer_lsn),
            SyncPeerId([0xE1; 32]),
            false,
            true,
            NOW_MILLIS,
        )
        .expect("the writer's own tip is an admissible advertisement");

    assert_eq!(
        reader.registry.staleness(),
        Staleness::Authoritative,
        "a reader whose hold is at the writer's advertised tip may speak for it"
    );

    let restarted = open_replicating_registry(
        dir.path().join("reader.db").to_str().expect("utf-8 path"),
        &dir.path().join("reader-home"),
        config_for(0x61),
        &ROOT_KEY,
    )
    .expect("the restarted node composes");
    assert!(
        restarted.session.advertisement(tip.writer_epoch).is_some(),
        "the restart kept what the node heard, so the comparison survives it"
    );
}

/// A composed node **reports** the revocations it holds and cannot attribute
/// (RFC-0957-A2's R19).
///
/// The rows that arrive over the row channel are applied by the substrate and
/// never pass through `revoke()`, so the composition root is the only place a
/// composed node can be made to look at them. Without the sweep at open, a peer
/// holding an unattributed revocation would deny the capability permanently and
/// tell the operator nothing.
#[test]
fn a_composed_node_reports_an_unattributed_revocation_it_holds() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let registry_path = dir.path().join("registry.db");

    // A row that arrived by a path other than a local revoke: its `event_id` is
    // not the content address of the record it carries, so it cannot be
    // attributed. The registry's own `revoke()` refuses such a record, which is
    // why the row is written directly here.
    {
        let db = octo_storage_core::Database::open(registry_path.to_str().expect("utf-8 path"))
            .expect("the registry file opens");
        octo_ident_storage::migrations::apply_pending(&db).expect("the schema applies");
        db.execute(
            "INSERT INTO revocation_events (event_id, cap_root_hash, revoked_by_did, \
             revoker_pub, revoked_at_millis_unix, signature) VALUES (?, ?, ?, ?, ?, ?)",
            (
                vec![0xEE; 32],
                [0xA1; 32].to_vec(),
                "did:example:forged".to_owned(),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .expect("the row is written");
    }

    let node = open_replicating_registry(
        registry_path.to_str().expect("utf-8 path"),
        dir.path(),
        config(),
        &ROOT_KEY,
    )
    .expect("the node composes");

    let summary = node.registry.unattributed_report_summary();
    assert_eq!(
        summary.reported, 1,
        "a composed node must report the unattributed revocation it already holds"
    );
    assert_eq!(summary.suppressed, 0);
}

/// A node that **cannot sync** owes the same report: it holds revocations, and
/// R19's obligation does not depend on whether the node replicates.
#[test]
fn an_unsynced_node_reports_an_unattributed_revocation_it_holds() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let registry_path = dir.path().join("registry.db");

    {
        let db = octo_storage_core::Database::open(registry_path.to_str().expect("utf-8 path"))
            .expect("the registry file opens");
        octo_ident_storage::migrations::apply_pending(&db).expect("the schema applies");
        db.execute(
            "INSERT INTO revocation_events (event_id, cap_root_hash, revoked_by_did, \
             revoker_pub, revoked_at_millis_unix, signature) VALUES (?, ?, ?, ?, ?, ?)",
            (
                vec![0xEE; 32],
                [0xB1; 32].to_vec(),
                "did:example:forged".to_owned(),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .expect("the row is written");
    }

    let registry = open_unsynced_registry(registry_path.to_str().expect("utf-8 path"))
        .expect("the unsynced node opens");

    assert_eq!(
        registry.unattributed_report_summary().reported,
        1,
        "a node that cannot sync still owes the operator the report"
    );
}

/// A row that arrives over the row channel **while the node is running** is
/// reported, not left until the next open.
///
/// This is the residual that kept RFC-0957-A2's AC11 unchecked: the substrate
/// applies those rows and they never pass through `revoke()`. The composition
/// root registers an applied-rows observer on the session, so the sweep runs
/// after any apply.
#[test]
fn a_row_that_arrives_while_the_node_runs_is_reported() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let writer = open_replicating_registry(
        dir.path().join("writer.db").to_str().expect("utf-8 path"),
        &dir.path().join("writer-home"),
        config_for(0x11),
        &ROOT_KEY,
    )
    .expect("the writer composes");
    let reader = open_replicating_registry(
        dir.path().join("reader.db").to_str().expect("utf-8 path"),
        &dir.path().join("reader-home"),
        config_for(0x21),
        &ROOT_KEY,
    )
    .expect("the reader composes");

    // The writer's file gains a row it cannot attribute — the shape a
    // compromised or malformed writer leaves behind. It is written through a
    // second handle because `revoke()` refuses a record that does not check
    // out, which is exactly why such a row can only arrive by another path.
    {
        let db = octo_storage_core::Database::open(
            dir.path().join("writer.db").to_str().expect("utf-8 path"),
        )
        .expect("the writer's file opens a second handle");
        db.execute(
            "INSERT INTO revocation_events (event_id, cap_root_hash, revoked_by_did, \
             revoker_pub, revoked_at_millis_unix, signature) VALUES (?, ?, ?, ?, ?, ?)",
            (
                vec![0xEE; 32],
                [0xC1; 32].to_vec(),
                "did:example:forged".to_owned(),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .expect("the row is written");
    }

    deliver(&writer, &reader);

    assert_eq!(
        reader.registry.unattributed_report_summary().reported,
        1,
        "a row that arrived while the node was running must be reported"
    );
}
