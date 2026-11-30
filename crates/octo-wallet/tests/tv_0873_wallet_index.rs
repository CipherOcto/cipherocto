//! RFC-0873 §Data Migration Mechanism — the wallet identity index's
//! version-1 to version-2 migration (A6).
//!
//! The vectors here are the wallet half of RFC-0873's migration vectors:
//!
//! - **TV-0873-7** — the migration is idempotent: migrating an
//!   already-migrated index is a no-op, and migrating twice equals
//!   migrating once byte for byte.
//! - **TV-0873-6** — a legacy operator DID still binds (the role
//!   binding half, exercised in `octo-role`; the wallet half is that a
//!   legacy DID in the index still resolves to its identity).
//! - The marking case — a record the migration **cannot canonicalize** is
//!   **marked** and the migration continues (RFC-0873 §Data Migration
//!   Mechanism item 5, as amended by RFC-0975, and RFC-0976 Rule G7): the
//!   record keeps its spelling, the mark is persisted in the index file, and
//!   every **other** record is migrated.
//!
//! The fixture is a **version-1** index written by hand: the legacy
//! bare-hex DID form in each record's `did`, in `active_did`, and in a
//! rotation event's `successor_did`.

use octo_wallet::error::WalletError;
use octo_wallet::identity_record::{Did, IdentityRotationEvent};
use octo_wallet::identity_store::{WalletIndex, WalletStore, WALLET_INDEX_VERSION};
use octo_wallet::index_migration::{
    canonical_did_of_legacy_hex, legacy_hex_key_of, LEGACY_WALLET_INDEX_VERSION,
};

/// A 32-byte key for a fixture identity.
const KEY_A: [u8; 32] = [0x11; 32];
/// A second 32-byte key, for a fixture identity.
const KEY_B: [u8; 32] = [0x22; 32];
/// A third key, used by the vector that needs a key no other record
/// uses.
const KEY_C: [u8; 32] = [0x33; 32];

/// The legacy bare-hex DID of a key — the form a version-1 index held.
fn legacy_did(key: &[u8; 32]) -> String {
    format!("did:octo:{}", hex::encode(key))
}

/// The **marked** retired hex spelling of a key — `did:octo:0x<hex>`.
fn marked_legacy_did(key: &[u8; 32]) -> String {
    format!("did:octo:0x{}", hex::encode(key))
}

/// The canonical DID of a key.
fn canonical_did(key: &[u8; 32]) -> String {
    octo_ident::did_forms::canonical_did_from_key(key).to_string()
}

/// Write a version-1 index to `root/store.json`.
///
/// The bytes are written by hand rather than through a serializer,
/// because the point of the fixture is that it is a file the **old**
/// code wrote — a serializer would emit the new fields.
fn write_version_1_index(root: &std::path::Path, index: &serde_json::Value) {
    std::fs::create_dir_all(root).expect("create root");
    let path = root.join("store.json");
    let bytes = serde_json::to_vec_pretty(index).expect("serialize fixture");
    std::fs::write(&path, bytes).expect("write fixture");
}

/// A byte array in the JSON form the store's serde adapters use.
///
/// The index stores its byte fields as JSON **arrays**, not hex
/// strings: `serde_bytes::Bytes` serialises a byte sequence as an
/// array of numbers. A fixture that wrote hex would not be a file the
/// old code wrote, and it would not parse.
fn json_bytes(bytes: &[u8]) -> serde_json::Value {
    serde_json::Value::Array(bytes.iter().map(|b| serde_json::json!(b)).collect())
}

/// The version-1 fixture: two records, an active pointer, and a rotation
/// event whose successor is the second record.
fn version_1_fixture() -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "active_did": legacy_did(&KEY_A),
        "records": [
            {
                "did": legacy_did(&KEY_A),
                "pubkey_bytes": json_bytes(&KEY_A),
                "lifecycle": 1,
                "hsm_slot": null,
                "registered_at_unix": 1_700_000_000i64,
                "rotation_history": [
                    {
                        "rotation_id": json_bytes(&[0x33u8; 32]),
                        "started_at_unix": 1_700_000_100i64,
                        "grace_expires_at_unix": 1_700_003_700i64,
                        "successor_did": legacy_did(&KEY_B),
                        "signature_proof": json_bytes(&[0x44u8; 64]),
                    }
                ],
                "deprecated": false,
                "verification_method_id": null,
            },
            {
                "did": legacy_did(&KEY_B),
                "pubkey_bytes": json_bytes(&KEY_B),
                "lifecycle": 1,
                "hsm_slot": null,
                "registered_at_unix": 1_700_000_100i64,
                "rotation_history": [],
                "deprecated": false,
                "verification_method_id": null,
            }
        ]
    })
}

/// A temp directory that removes itself.
struct TempRoot(std::path::PathBuf);

impl TempRoot {
    fn new(tag: &str) -> Self {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "tv_0873_wallet_index_{tag}_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp root");
        Self(path)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// **TV-0873-7** — the migration is idempotent.
///
/// Migrating an already-migrated index is a no-op, and migrating twice
/// equals migrating once byte for byte. The index is opened, migrated,
/// written back, and opened again: the second open must not change a
/// byte, and the second migration must produce the same index.
#[test]
fn tv_0873_07_the_wallet_index_migration_is_idempotent() {
    let tmp = TempRoot::new("idem");
    write_version_1_index(&tmp.0, &version_1_fixture());

    // First open: the version-1 index is migrated and written back.
    let _ = WalletStore::open_at(&tmp.0).expect("open migrates");
    let after_first = std::fs::read(tmp.0.join("store.json")).expect("read index");
    let index_after_first = store_index(&tmp.0);

    // Second open: the index is already version 2, so nothing changes.
    let _ = WalletStore::open_at(&tmp.0).expect("second open");
    let after_second = std::fs::read(tmp.0.join("store.json")).expect("read index");

    assert_eq!(
        after_first, after_second,
        "opening an already-migrated index must not change a byte"
    );

    // And migrating the migrated index again is a no-op: the second
    // migration produces the SAME index, byte for byte, including the
    // old-to-new mapping it recorded. RFC-0873 §Data Migration Mechanism:
    // "running it twice produces the same state, and running it on
    // already-migrated state is a no-op."
    let outcome = octo_wallet::index_migration::migrate_index_to_v2(&index_after_first)
        .expect("migrate an already-migrated index");
    assert_eq!(
        outcome.index.version, WALLET_INDEX_VERSION,
        "the migrated index stays at the current version"
    );
    let twice = serde_json::to_vec(&outcome.index).expect("serialize the twice-migrated index");
    let once = serde_json::to_vec(&index_after_first).expect("serialize the once-migrated index");
    assert_eq!(
        once, twice,
        "migrating an already-migrated index must produce the same bytes"
    );
    assert_eq!(
        outcome.old_to_new, index_after_first.old_to_new,
        "the recorded old-to-new mapping must survive a second migration"
    );
    assert!(
        !outcome.old_to_new.is_empty(),
        "the mapping the first migration recorded is the artifact's only record of what a \
         legacy DID became, so it must not be empty"
    );

    // The migrated index contains no legacy form.
    //
    // The assertion is **equality with the canonical DID of the
    // record's own key**, not a `did:octo:z` prefix test: the
    // signature form carries the same prefix, so a prefix test cannot
    // tell the canonical form from the form this RFC retires
    // (RFC-0873 A2's note).
    for record in &index_after_first.records {
        let key: [u8; 32] = record
            .pubkey_bytes
            .as_slice()
            .try_into()
            .expect("a 32-byte key");
        assert_eq!(
            record.did.as_str(),
            canonical_did(&key),
            "record {} is not the canonical DID of its own key",
            record.did
        );
    }
}

/// A version-1 index whose two records carry the **same** public key
/// under two different retired spellings.
///
/// The two records re-mint to the same canonical DID, so rewriting them
/// would merge two records into one — which is not the migration's
/// decision to make: which record is the holder's is the operator's. The
/// reader also refuses an index that holds one DID twice, so a migration
/// that produced one would write a file it cannot read.
///
/// **Both are marked and neither is rewritten** (RFC-0976 Rule G7): the
/// doubt is recorded, the records are kept, and the migration continues.
#[test]
fn two_records_that_would_land_on_one_key_are_both_marked() {
    let tmp = TempRoot::new("dup");
    let mut fixture = version_1_fixture();
    // The second record is the **other** retired spelling of the first
    // record's key. Each record agrees with its own key, and the two
    // records are filed under different DIDs, so the file itself is
    // readable — but the two re-mint to the same canonical DID.
    fixture["records"][1]["did"] = serde_json::Value::String(marked_legacy_did(&KEY_A));
    fixture["records"][1]["pubkey_bytes"] = json_bytes(&KEY_A);
    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("the store opens");
    assert!(
        store.migration_abort().is_none(),
        "the migration finished: two records that would land on one key are \
         marked, not fatal"
    );

    // Both are marked, and the reason is the one the spend ledger's
    // migration uses for the same shape.
    let marks = store.unverified_identities();
    assert_eq!(marks.len(), 2, "both records are marked");
    for mark in marks {
        assert_eq!(
            mark.reason,
            octo_ident::unverified::UnverifiedReason::ContradictsItsKey,
            "the reason names the contradiction"
        );
    }

    // Neither is rewritten: the two keep their two spellings, so the
    // index holds one DID once and the reader accepts it.
    let index = store.index();
    let dids: Vec<&str> = index.records.iter().map(|r| r.did.as_str()).collect();
    assert!(
        dids.contains(&legacy_did(&KEY_A).as_str())
            && dids.contains(&marked_legacy_did(&KEY_A).as_str()),
        "neither record was rewritten: {dids:?}"
    );
    assert_eq!(index.records.len(), 2, "no record was merged away");
}

/// A version-1 index whose active pointer names **no** record.
///
/// The pointer cannot be rewritten — there is no key for it — so it
/// cannot be canonicalized. It is **marked** and kept, and the migration
/// continues (RFC-0873 §Data Migration Mechanism item 5): inventing a
/// target for it would be a second change smuggled into a migration, and
/// clearing it would destroy the operator's pointer rather than record
/// the doubt.
#[test]
fn a_dangling_active_pointer_is_marked_and_the_migration_continues() {
    let tmp = TempRoot::new("dangling");
    let mut fixture = version_1_fixture();
    fixture["active_did"] = serde_json::Value::String(legacy_did(&KEY_B));
    // And remove the record the pointer named, so it dangles.
    fixture["records"] = serde_json::json!([fixture["records"][0].clone()]);
    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("the store opens");
    assert!(
        store.migration_abort().is_none(),
        "the migration finished: a pointer that names nothing is marked, not fatal"
    );

    let marks = store.unverified_identities();
    assert_eq!(marks.len(), 1, "the pointer is marked");
    assert_eq!(marks[0].record_id, legacy_did(&KEY_B));
    assert_eq!(
        marks[0].reason,
        octo_ident::unverified::UnverifiedReason::NoKeyAvailable,
        "no key was available to re-derive it from"
    );

    // The record that IS there is migrated: the pointer's doubt did not
    // cost it its canonical form.
    let index = store.index();
    assert_eq!(
        index.records[0].did.as_str(),
        canonical_did(&KEY_A),
        "the record that is there is migrated"
    );
}

/// A version-1 record whose DID is in the **signature form** is
/// migrated, not refused.
///
/// The canonical form and the signature form are byte-indistinguishable
/// as identities (RFC-0873 Rule F8): the canonical form is the hash of
/// the key and the signature form is the key itself. A record filed
/// under the signature form therefore names its own key, and the
/// migration rewrites it to the canonical form. Refusing it would be
/// refusing a legitimate spelling of the identity it holds.
#[test]
fn a_signature_form_did_is_migrated_to_the_canonical_form() {
    let tmp = TempRoot::new("signature");
    let mut fixture = version_1_fixture();
    // The first record carries the signature form of its key, and the
    // active pointer names it in the same form.
    let signature = octo_ident::did_forms::signature_did_from_key(&KEY_A)
        .as_str()
        .to_owned();
    fixture["records"][0]["did"] = serde_json::Value::String(signature.clone());
    fixture["active_did"] = serde_json::Value::String(signature);
    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("the index opens");
    let index = store.index();
    let record = index
        .records
        .iter()
        .find(|r| r.pubkey_bytes.as_slice() == KEY_A)
        .expect("the record survives");
    assert_eq!(
        record.did.as_str(),
        canonical_did(&KEY_A),
        "the signature form is rewritten to the canonical form"
    );
}

/// A version-1 record whose DID names a **different key** than its
/// `pubkey_bytes` is **marked**, and the migration continues.
///
/// The rewrite derives a record's DID from its key, so a record that
/// contradicts itself would be silently overwritten — and the "this
/// record's DID and public key disagree" integrity check could never
/// fire again. The record is therefore **kept**, keeps its spelling, and
/// is **marked** (RFC-0976 Rule G7, reason `ContradictsItsKey`): the
/// index does not vouch for that record, and it does not destroy it.
#[test]
fn a_record_whose_did_contradicts_its_key_is_marked_and_the_migration_continues() {
    let tmp = TempRoot::new("mismatch");
    let mut fixture = version_1_fixture();
    // The record claims KEY_A but carries a third key — a key no other
    // record uses, so the contradiction is the only thing wrong.
    fixture["records"][0]["did"] = serde_json::Value::String(legacy_did(&KEY_A));
    fixture["records"][0]["pubkey_bytes"] = json_bytes(&KEY_C);
    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("the store opens");
    assert!(
        store.migration_abort().is_none(),
        "the migration finished: a record that contradicts itself is marked, not fatal"
    );

    let marks = store.unverified_identities();
    assert_eq!(marks.len(), 1, "the contradictory record is marked");
    assert_eq!(marks[0].record_id, legacy_did(&KEY_A));
    assert_eq!(
        marks[0].reason,
        octo_ident::unverified::UnverifiedReason::ContradictsItsKey
    );

    // It keeps its spelling, and the other record is migrated.
    let index = store.index();
    let contradictory = index
        .records
        .iter()
        .find(|r| r.pubkey_bytes.as_slice() == KEY_C)
        .expect("the record survives");
    assert_eq!(
        contradictory.did.as_str(),
        legacy_did(&KEY_A),
        "the marked record keeps the spelling it was found under"
    );
    let other = index
        .records
        .iter()
        .find(|r| r.pubkey_bytes.as_slice() == KEY_B)
        .expect("the other record survives");
    assert_eq!(
        other.did.as_str(),
        canonical_did(&KEY_B),
        "the other record is migrated to the canonical form"
    );
}

/// A version-1 index with **no records** opens, and holds no DID.
///
/// An empty index is not an error: a wallet that has registered nothing
/// yet has an index, and the migration has nothing to rewrite.
#[test]
fn an_empty_version_1_index_opens() {
    let tmp = TempRoot::new("empty");
    let fixture = serde_json::json!({
        "version": 1,
        "active_did": null,
        "records": [],
    });
    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("an empty index opens");
    let index = store.index();
    assert_eq!(index.version, WALLET_INDEX_VERSION);
    assert!(index.records.is_empty());
    assert!(index.active_did.is_none());
}

/// Read the on-disk index back as a `WalletIndex`.
fn store_index(root: &std::path::Path) -> WalletIndex {
    let bytes = std::fs::read(root.join("store.json")).expect("read index");
    serde_json::from_slice(&bytes).expect("parse index")
}

/// A version-1 index opens, and every DID in it is canonical afterwards.
#[test]
fn a_version_1_index_opens_and_holds_only_canonical_dids() {
    let tmp = TempRoot::new("open");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let _ = WalletStore::open_at(&tmp.0).expect("a version-1 index opens");
    let index = store_index(&tmp.0);

    assert_eq!(
        index.version, WALLET_INDEX_VERSION,
        "the index was written back at the current version"
    );
    assert_eq!(index.records.len(), 2, "both records survive the migration");

    for record in &index.records {
        // The DID is the canonical DID of the record's OWN key. The
        // assertion is **equality**, not a `did:octo:z` prefix test:
        // the signature form carries the same prefix, so a prefix test
        // cannot tell the canonical form from the form this RFC retires
        // (RFC-0873 A2's note).
        let key: [u8; 32] = record
            .pubkey_bytes
            .as_slice()
            .try_into()
            .expect("a 32-byte key");
        assert_eq!(
            record.did.as_str(),
            canonical_did(&key),
            "the record's DID must be the canonical DID of its own key"
        );
    }
}

/// The active pointer is rewritten through the same map.
#[test]
fn the_active_pointer_is_rewritten_to_the_canonical_did() {
    let tmp = TempRoot::new("active");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let _ = WalletStore::open_at(&tmp.0).expect("open migrates");
    let index = store_index(&tmp.0);

    let active = index
        .active_did
        .as_ref()
        .expect("the active pointer survives");
    assert_eq!(
        active.as_str(),
        canonical_did(&KEY_A),
        "the active pointer names the canonical DID of the identity it named"
    );
}

/// A rotation event whose successor IS among the records is rewritten and
/// stays lookup-bearing.
#[test]
fn a_rotation_event_whose_successor_is_a_record_is_rewritten() {
    let tmp = TempRoot::new("rotation");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let _ = WalletStore::open_at(&tmp.0).expect("open migrates");
    let index = store_index(&tmp.0);

    let event = &index.records[0].rotation_history[0];
    assert_eq!(
        event.successor_did.as_str(),
        canonical_did(&KEY_B),
        "the successor is rewritten through the same map"
    );
    assert!(
        event.lookup_bearing,
        "an event whose successor is a record stays lookup-bearing"
    );
}

/// A rotation event whose successor is NOT among the records keeps its
/// spelling and is marked not-lookup-bearing, so nothing resolves
/// through it.
#[test]
fn a_rotation_event_whose_successor_is_not_a_record_is_not_lookup_bearing() {
    let tmp = TempRoot::new("orphan");
    let mut fixture = version_1_fixture();
    // A successor that names no record in the index.
    let stranger = legacy_did(&[0x99u8; 32]);
    fixture["records"][0]["rotation_history"][0]["successor_did"] = serde_json::json!(stranger);

    write_version_1_index(&tmp.0, &fixture);
    let _ = WalletStore::open_at(&tmp.0).expect("open migrates");
    let index = store_index(&tmp.0);

    let event = &index.records[0].rotation_history[0];
    assert!(
        !event.lookup_bearing,
        "an event whose successor names no record must not be lookup-bearing"
    );
    assert_eq!(
        event.successor_did.as_str(),
        stranger,
        "the successor keeps the spelling it had — there was no key to re-mint it from"
    );
}

/// The old-to-new mapping is recorded **in the index file**, so a legacy
/// DID that arrives after the migration can be recognized.
#[test]
fn the_old_to_new_mapping_is_recorded_in_the_index_file() {
    let tmp = TempRoot::new("mapping");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let _ = WalletStore::open_at(&tmp.0).expect("open migrates");
    let index = store_index(&tmp.0);

    assert_eq!(
        index
            .old_to_new
            .get(&legacy_did(&KEY_A))
            .map(String::as_str),
        Some(canonical_did(&KEY_A).as_str()),
        "the mapping records the legacy DID and the canonical DID"
    );
    assert_eq!(
        index.old_to_new.len(),
        2,
        "both identities are in the mapping"
    );
}

/// A record whose key is **not 32 bytes** is **marked**, and the
/// migration continues.
///
/// RFC-0873 A1.1 (as amended by RFC-0976) defines no identity form for
/// a key of another width, so there is nothing to re-mint the record to
/// and it keeps its spelling. The record is **marked** and the migration
/// continues (RFC-0873 §Data Migration Mechanism item 5, as amended by
/// RFC-0975): one record's doubt must not cost every other record its
/// canonical form.
#[test]
fn a_record_whose_key_is_not_32_bytes_is_marked_and_the_migration_continues() {
    let tmp = TempRoot::new("marked");
    let mut fixture = version_1_fixture();
    // A 48-byte key: no identity form is defined for it.
    let wide = [0x77u8; 48];
    fixture["records"][1]["pubkey_bytes"] = json_bytes(&wide);
    fixture["records"][1]["did"] = serde_json::json!(format!("did:octo:{}", hex::encode(wide)));

    write_version_1_index(&tmp.0, &fixture);

    let store = WalletStore::open_at(&tmp.0).expect("the store opens");
    assert!(
        store.migration_abort().is_none(),
        "the migration finished: a record with no identity form is marked, not fatal"
    );

    // The doubtful record keeps its spelling.
    let index = store.index();
    let doubtful = index
        .records
        .iter()
        .find(|r| r.pubkey_bytes.as_slice() == wide.as_slice())
        .expect("the record survives");
    assert_eq!(
        doubtful.did.as_str(),
        format!("did:octo:{}", hex::encode(wide)),
        "the marked record keeps its spelling"
    );

    // And the **other** record IS migrated: the doubt cost it nothing.
    let other = index
        .records
        .iter()
        .find(|r| r.pubkey_bytes.as_slice() == KEY_A)
        .expect("the other record survives");
    assert_eq!(
        other.did.as_str(),
        canonical_did(&KEY_A),
        "the other record is migrated to the canonical form"
    );

    // The mark is reported, and it is persisted in the index file.
    let marks = store.unverified_identities();
    assert_eq!(marks.len(), 1, "the doubtful record is marked");
    assert_eq!(
        marks[0].record_id,
        format!("did:octo:{}", hex::encode(wide))
    );
    assert_eq!(
        marks[0].reason,
        octo_ident::unverified::UnverifiedReason::NoKeyAvailable,
        "no identity form was available for the key"
    );

    let index = store_index(&tmp.0);
    assert_eq!(
        index.version, WALLET_INDEX_VERSION,
        "the migration finished, so the index is written back as version 2"
    );
    assert_eq!(
        index.unverified.len(),
        1,
        "the mark survives the write: a marker that lives only in memory is a \
         marker a restart forgets"
    );
}

/// A mark **survives a reopen**, and the reopened index is not migrated
/// again.
///
/// RFC-0976 Rule G7: a marker that lives only in memory is a marker a
/// restart forgets. The mark rides in the index file, so a reopen still
/// knows the record is doubtful.
///
/// The second half matters as much: a marked record keeps a spelling that
/// is not canonical, so the reader's "does this index need migrating?"
/// predicate has to treat a marked record as settled. Without that, every
/// open would decide the index needed migrating again and re-run a
/// migration that had already finished.
#[test]
fn a_mark_survives_a_reopen_and_the_index_is_not_migrated_again() {
    let tmp = TempRoot::new("reopen");
    let mut fixture = version_1_fixture();
    let wide = [0x77u8; 48];
    fixture["records"][1]["pubkey_bytes"] = json_bytes(&wide);
    fixture["records"][1]["did"] = serde_json::json!(format!("did:octo:{}", hex::encode(wide)));
    write_version_1_index(&tmp.0, &fixture);

    let first = WalletStore::open_at(&tmp.0).expect("the store opens");
    assert_eq!(
        first.unverified_identities().len(),
        1,
        "the record is marked"
    );
    let after_first = std::fs::read(tmp.0.join("store.json")).expect("read the index");

    let second = WalletStore::open_at(&tmp.0).expect("the store opens again");
    assert_eq!(
        second.unverified_identities().len(),
        1,
        "the mark survives the reopen"
    );
    let after_second = std::fs::read(tmp.0.join("store.json")).expect("read the index");
    assert_eq!(
        after_first, after_second,
        "a reopened migrated index is not migrated again: the file is left byte for byte as it \
         was"
    );
}

/// A marked record cannot be **unlocked**, and the refusal says so.
///
/// The record is kept — a doubt is not a licence to destroy it — but it is
/// not an identity the wallet signs under: its stored identity could not be
/// re-derived from a key, so the wallet cannot say which identity a handle
/// would be reporting.
#[test]
fn a_marked_record_cannot_be_unlocked() {
    let tmp = TempRoot::new("unlock");
    let mut fixture = version_1_fixture();
    let wide = [0x77u8; 48];
    fixture["records"][1]["pubkey_bytes"] = json_bytes(&wide);
    fixture["records"][1]["did"] = serde_json::json!(format!("did:octo:{}", hex::encode(wide)));
    // The active pointer names the marked record.
    fixture["active_did"] = serde_json::json!(format!("did:octo:{}", hex::encode(wide)));
    write_version_1_index(&tmp.0, &fixture);

    let mut store = WalletStore::open_at(&tmp.0).expect("the store opens");
    let mut seed = Vec::new();
    let err = store
        .unlock("correct horse battery staple", &mut seed)
        .expect_err("a marked record cannot be unlocked");
    match err {
        WalletError::IdentityUnverified { did } => {
            assert_eq!(did, format!("did:octo:{}", hex::encode(wide)));
        }
        other => panic!("the refusal names the marked record: {other:?}"),
    }
}

/// A legacy DID still **selects**: the CLI's `identity select <DID>`
/// takes whatever the operator has, and after the migration the index
/// holds canonical DIDs. A raw string comparison would refuse a DID the
/// wallet holds a mapping for, and the operator's only remedy would be
/// to look up the canonical spelling by hand.
#[test]
fn a_legacy_did_still_selects_the_identity_it_names() {
    let tmp = TempRoot::new("select");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let mut store = WalletStore::open_at(&tmp.0).expect("open migrates");

    store
        .select(&Did::new(legacy_did(&KEY_A)))
        .expect("the legacy spelling selects the identity it names");

    let index = store_index(&tmp.0);
    assert_eq!(
        index.active_did.as_ref().map(octo_wallet::Did::as_str),
        Some(canonical_did(&KEY_A).as_str()),
        "the active pointer holds the canonical DID — an index field holds the canonical form"
    );
}

/// An unknown version is still refused, exactly as before the migration.
#[test]
fn an_unknown_version_is_still_refused() {
    let tmp = TempRoot::new("unknown");
    let mut fixture = version_1_fixture();
    fixture["version"] = serde_json::json!(99);
    write_version_1_index(&tmp.0, &fixture);

    let err = WalletStore::open_at(&tmp.0).expect_err("an unknown version is refused");
    match err {
        WalletError::KeystoreVersion { expected, got } => {
            assert_eq!(expected, WALLET_INDEX_VERSION.to_string());
            assert_eq!(got, "99");
        }
        other => panic!("expected KeystoreVersion, got {other:?}"),
    }
}

/// The legacy hex form carries the key, so a registry entry can be
/// re-minted by A2 **without** a key source from the wallet's index.
#[test]
fn a_legacy_hex_did_re_mints_by_a2_without_a_key_source() {
    let key = [0x5au8; 32];
    let legacy = legacy_did(&key);

    assert_eq!(
        legacy_hex_key_of(&legacy),
        Some(key),
        "the hex form carries the key"
    );
    assert_eq!(
        canonical_did_of_legacy_hex(&legacy).as_deref(),
        Some(canonical_did(&key).as_str()),
        "the legacy DID re-mints to the canonical DID of its key"
    );
    assert!(
        canonical_did_of_legacy_hex(&canonical_did(&key)).is_none(),
        "a canonical DID is not a legacy hex form, so there is nothing to re-mint"
    );
}

/// A legacy DID in the index still binds: the migration resolves it to
/// the identity it named (TV-0873-6's wallet half).
#[test]
fn tv_0873_06_a_legacy_did_in_the_index_still_binds() {
    let tmp = TempRoot::new("binds");
    write_version_1_index(&tmp.0, &version_1_fixture());

    let store = WalletStore::open_at(&tmp.0).expect("open migrates");

    // The legacy spelling resolves — through the recorded mapping — to
    // the same identity the canonical spelling names.
    let legacy = Did::new(legacy_did(&KEY_A));
    let canonical = Did::new(canonical_did(&KEY_A));

    let by_legacy = store
        .identity_record(&legacy)
        .expect("the legacy DID resolves");
    let by_canonical = store
        .identity_record(&canonical)
        .expect("the canonical DID resolves");

    assert_eq!(
        by_legacy.did, by_canonical.did,
        "both spellings name the same identity"
    );
    assert_eq!(
        by_legacy.pubkey_bytes, by_canonical.pubkey_bytes,
        "and the same key"
    );
}

/// The version constant the reader accepts for the legacy form.
#[test]
fn the_legacy_version_constant_is_one() {
    assert_eq!(LEGACY_WALLET_INDEX_VERSION, 1);
    assert_eq!(WALLET_INDEX_VERSION, 2);
}

/// A rotation event written by a writer that predates the distinction
/// still parses, and reads as lookup-bearing.
#[test]
fn a_rotation_event_without_the_flag_parses_as_lookup_bearing() {
    let event: IdentityRotationEvent = serde_json::from_value(serde_json::json!({
        "rotation_id": json_bytes(&[0x33u8; 32]),
        "started_at_unix": 1_700_000_100i64,
        "grace_expires_at_unix": 1_700_003_700i64,
        "successor_did": legacy_did(&KEY_B),
        "signature_proof": json_bytes(&[0x44u8; 64]),
    }))
    .expect("an event without the flag parses");
    assert!(
        event.lookup_bearing,
        "an event written before the distinction existed named a record"
    );
}
