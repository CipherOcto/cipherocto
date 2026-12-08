//! The read predicate and the attribution are separate questions.
//!
//! RFC-0977's Rule F6 says a capability is revoked **iff** a revocation event
//! row exists for it, and its §Algorithms note is explicit that "`is_revoked`
//! says so **without verifying anything**".
//!
//! `is_revoked` used to answer `self.revocation_event(..)?.is_some()`, which
//! rebuilt the record from the row, checked the row's key against the record's
//! content address and verified the Ed25519 signature — then discarded all of
//! it, because only `.is_some()` survived. `lookup_active` answers revocation
//! through `is_revoked`, so **every capability lookup that hit a revoked
//! capability paid a signature verification for a verdict that does not depend
//! on it.**
//!
//! These two tests pin the separation from both sides: the read predicate must
//! answer from presence alone, and the attribution must still verify. A future
//! change that "simplifies" `is_revoked` back into `revocation_event` fails
//! here, and so does one that stops verifying on the attribution path.
//!
//! The distinction is not a performance nicety. A row's presence is what makes
//! a capability revoked; its signature decides only **who is named**. Collapsing
//! the two is how an unverifiable row would come to be treated as an ordinary
//! revocation — which is the thing R19 exists to report.

use ed25519_dalek::{Signer, SigningKey};
use octo_cap_macaroon::revocation::RevocationAttribution;
use octo_cap_macaroon::{BearerCapsule, HolderRecord, HolderRegistry};
use octo_ident::did_forms::canonical_did_from_key;
use octo_ident_storage::holder_registry::StoolapHolderRegistry;
use octo_protocol::authorization::Ed25519SignatureBytes;
use octo_protocol::revocation::RevocationRecord;
use octo_storage_core::Database;
use octo_time::wall::FixedClock;

const NOW_MILLIS: u64 = 1_700_000_000_000;

fn open_registry(dir: &std::path::Path, name: &str) -> (Database, StoolapHolderRegistry) {
    let db = Database::open(dir.join(name).to_str().expect("utf-8 path"))
        .expect("the registry's file opens");
    octo_ident_storage::migrations::apply_pending(&db).expect("the schema applies");
    let registry = StoolapHolderRegistry::from_database(db.clone());
    (db, registry)
}

fn holder(seed: u8) -> HolderRecord {
    let pub_key = SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .to_bytes();
    let did = canonical_did_from_key(&pub_key);
    HolderRecord::from_bearer(
        &BearerCapsule::new([0x42; 32], vec![0x01], [0x55; 64]),
        &pub_key,
        did.as_str(),
        [seed; 32],
        // The TTL is an ABSOLUTE expiry, not a duration, so it must be later
        // than the clock the tests read at or the record is already expired and
        // the "served" assertion would fail for a reason that has nothing to do
        // with revocation.
        NOW_MILLIS * 2,
    )
}

/// A record whose signature is over a **different** address, so the row it
/// produces does not verify.
fn forged(holder: &HolderRecord, seed: u8) -> RevocationRecord {
    let signing = SigningKey::from_bytes(&[seed; 32]);
    let verifying = signing.verifying_key();
    let mut record = RevocationRecord {
        cap_root_hash: holder.cap_root_hash,
        revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
        revoker_pub: verifying.to_bytes(),
        revoked_at_millis_unix: NOW_MILLIS,
        signature: Ed25519SignatureBytes([0u8; 64]),
    };
    // Sign the wrong bytes on purpose.
    let wrong = SigningKey::from_bytes(&[seed.wrapping_add(1); 32]);
    record.signature = Ed25519SignatureBytes::from_signature(&wrong.sign(b"not the address"));
    record
}

fn write_row(db: &Database, record: &RevocationRecord) {
    let event_id = record.content_address();
    db.execute(
        "INSERT INTO revocation_events (event_id, cap_root_hash, revoked_by_did, \
         revoker_pub, revoked_at_millis_unix, signature) VALUES (?, ?, ?, ?, ?, ?)",
        (
            event_id.as_bytes().to_vec(),
            record.cap_root_hash.to_vec(),
            record.revoked_by_did.as_str().to_owned(),
            record.revoker_pub.to_vec(),
            record.revoked_at_millis_unix.cast_signed(),
            record.signature.0.to_vec(),
        ),
    )
    .expect("the row is written");
}

/// The read predicate answers from **presence**, so a row that cannot be
/// attributed still revokes — and `lookup_active` refuses the capability
/// without the attribution having been computed at all.
#[test]
fn the_read_predicate_answers_from_presence_and_not_from_verification() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, registry) = open_registry(dir.path(), "registry.db");

    let h = holder(7);
    let cap = h.cap_root_hash;
    registry
        .insert(h.clone())
        .expect("the holder row is written");

    // Before the row: the capability is active.
    assert!(
        !registry.is_revoked(&cap).expect("answers"),
        "no row, so the capability is not revoked"
    );
    assert!(
        registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("answers")
            .record
            .is_some(),
        "the capability is served while no revocation row exists"
    );

    write_row(&db, &forged(&h, 7));

    // After the row: revoked, even though the row cannot be attributed.
    assert!(
        registry.is_revoked(&cap).expect("answers"),
        "a row's PRESENCE is the predicate (Rule F6); the signature decides only \
         who is named, so an unverifiable row still revokes"
    );
    assert!(
        registry
            .lookup_active(&cap, &FixedClock::new(NOW_MILLIS))
            .expect("answers")
            .record
            .is_none(),
        "the capability is refused"
    );
}

/// The attribution path still verifies. A row that does not check out is
/// **unattributed** — the revocation stands and the revoker is not named.
#[test]
fn the_attribution_path_still_verifies_and_withholds_an_unverifiable_row() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (db, registry) = open_registry(dir.path(), "registry.db");

    let h = holder(7);
    let cap = h.cap_root_hash;
    registry
        .insert(h.clone())
        .expect("the holder row is written");
    write_row(&db, &forged(&h, 7));

    let (_, attribution) = registry
        .revocation_event(&cap)
        .expect("the registry answers")
        .expect("the registry holds the row");

    match attribution {
        RevocationAttribution::Unattributed { reason } => assert!(
            !reason.is_empty(),
            "the refusal says why the row could not be attributed"
        ),
        RevocationAttribution::Attributed(_) => panic!(
            "a row whose signature does not verify must NOT be attributed — the \
             separation is that presence revokes and the signature only names"
        ),
    }
}

/// A genuine row attributes. Without this half the test above would also pass
/// on a build that never verified anything.
#[test]
fn a_genuine_row_is_attributed() {
    let dir = tempfile::tempdir().expect("the temp dir is made");
    let (_db, registry) = open_registry(dir.path(), "registry.db");

    let h = holder(7);
    let cap = h.cap_root_hash;
    registry
        .insert(h.clone())
        .expect("the holder row is written");

    let signing = SigningKey::from_bytes(&[7u8; 32]);
    let verifying = signing.verifying_key();
    let mut record = RevocationRecord {
        cap_root_hash: cap,
        revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
        revoker_pub: verifying.to_bytes(),
        revoked_at_millis_unix: NOW_MILLIS,
        signature: Ed25519SignatureBytes([0u8; 64]),
    };
    let address = record.content_address();
    record.signature = Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));

    registry.revoke(&record).expect("the writer revokes");

    assert!(
        registry.is_revoked(&cap).expect("answers"),
        "the genuine row revokes"
    );
    let (_, attribution) = registry
        .revocation_event(&cap)
        .expect("the registry answers")
        .expect("the registry holds the row");
    assert!(
        matches!(attribution, RevocationAttribution::Attributed(_)),
        "a row that checks out is attributed — which is what proves the \
         attribution path verifies rather than asserting it does"
    );
}
