//! The wallet identity index's version-1 to version-2 migration (RFC-0873 A6).
//!
//! RFC-0873 §A6 elects the canonical DID as the wallet index's identity
//! form. The index stored `did:octo:<hex(public_key)>` — the bare hex
//! form — in three places: each record's `did`, the `active_did` pointer,
//! and each rotation event's `successor_did`. This module rewrites all
//! three from the keys the index already holds.
//!
//! # Why the key comes from the record, not from the DID
//!
//! The rewrite is `canonical_did_from_key(record.pubkey_bytes)`, not a
//! re-parse of the record's stored DID. The legacy hex form carries the
//! key in its payload, so the two routes agree — but the record's own
//! `pubkey_bytes` is the **authority**: it is what the vault unlocks and
//! what the index's integrity check compares against
//! (`WalletStore::unlock` refuses a record whose DID and public key
//! disagree). Deriving from the key therefore cannot resurrect a DID that
//! the record's own key contradicts.
//!
//! # Why a non-32-byte key aborts
//!
//! RFC-0873 A1.1: the canonical form is defined over a 32-byte key. The
//! wallet's key is width-agnostic — a Stark-Schnorr key is a different
//! width — and RFC-0873 defines no identity form for a key that is not 32
//! bytes. Such an identity has nothing to re-mint to, so it keeps its
//! existing spelling, and the migration **aborts** rather than writing a
//! half-canonical index. A migrated index that still carried a legacy
//! spelling would be exactly the state the migration exists to remove,
//! and it would be indistinguishable from a migration that had succeeded.
//!
//! # Idempotence
//!
//! Migrating an already-migrated index is a no-op, and migrating twice
//! equals migrating once byte for byte. Both follow from the rewrite being
//! a pure function of the record's key: the canonical form of a canonical
//! form is that form, so a second pass changes nothing.
//!
//! # The old-to-new mapping
//!
//! The mapping is recorded **in the index file** (version 2 carries
//! `old_to_new`), not only in memory. A legacy DID can arrive after the
//! migration — from a peer, from a token minted before the switch, from
//! an operator's notes — and the mapping is what lets the wallet recognize
//! it as an identity **the index still holds**. A carried-forward entry
//! that names a DID the index no longer holds resolves to
//! `IdentityNotFound` rather than to a wrong record.

use std::collections::BTreeMap;

use crate::error::WalletError;
use crate::identity_record::{Did, IdentityRecord};
use crate::identity_store::WalletIndex;

/// The schema version this module migrates **from**.
pub const LEGACY_WALLET_INDEX_VERSION: u32 = 1;

/// The schema version this module migrates **to**.
///
/// This is the wallet's **current** index version, and the migration
/// stamps it from `crate::identity_store::WALLET_INDEX_VERSION` rather
/// than from a constant of its own: a second constant would equal this
/// one today and diverge the day the version is bumped again — and then
/// the migration would stamp an index with a version the reader refuses.
pub const MIGRATED_WALLET_INDEX_VERSION: u32 = crate::identity_store::WALLET_INDEX_VERSION;

/// The result of migrating an index: the rewritten index, and the
/// old-to-new DID mapping it carries.
#[derive(Debug, Clone)]
pub struct MigrationOutcome {
    /// The rewritten index, at version 2.
    pub index: WalletIndex,
    /// The old-to-new DID mapping, old spelling first.
    pub old_to_new: BTreeMap<String, String>,
    /// The records whose DID the migration **could not** rewrite, each
    /// named by its old DID.
    ///
    /// A non-empty list means the migration **aborted**: the index was
    /// left at its original version and nothing was written. The list is
    /// carried in the error so the operator is told which record to look
    /// at, not merely that something is wrong.
    pub uncanonicalizable: Vec<String>,
}

/// Rewrite a version-1 index into version 2 (RFC-0873 A6).
///
/// # Errors
///
/// Returns [`WalletError::IndexMigrationAborted`] when a record's key is
/// not 32 bytes — RFC-0873 defines no identity form for such a key — or
/// when the migrated index would still carry a legacy spelling in a
/// lookup-bearing position, which is the case of a dangling active
/// pointer: there is no key to re-mint it from, so the migration cannot
/// finish and the artifact is left unmigrated.
pub fn migrate_index_to_v2(index: &WalletIndex) -> Result<MigrationOutcome, WalletError> {
    // The mapping the index already carries is **carried forward**. A
    // migration MUST be idempotent — RFC-0873 §Data Migration Mechanism:
    // "running it twice produces the same state, and running it on
    // already-migrated state is a no-op" — and dropping the recorded
    // mapping on the second run would make the second state differ from
    // the first. The mapping is the only record of what a legacy DID
    // became, so losing it loses the artifact's ability to answer for a
    // DID it used to carry.
    let mut old_to_new: BTreeMap<String, String> = index.old_to_new.clone();
    let mut uncanonicalizable: Vec<String> = Vec::new();

    // Pass 1: the canonical DID of every record, from its own key.
    let mut canonical_by_old: BTreeMap<String, String> = BTreeMap::new();
    for record in &index.records {
        let old = record.did.as_str().to_owned();
        match canonical_did_of_record(record) {
            Some(canonical) => {
                canonical_by_old.insert(old.clone(), canonical.clone());
                // Only a DID that **moved** is recorded. A DID that maps
                // to itself carries no information, and a mapping with
                // identity entries in it would make "is this DID
                // known?" ambiguous — every canonical DID would be in
                // the map, so the map could not distinguish a legacy
                // spelling from the identity it names.
                if *canonical != old {
                    old_to_new.insert(old, canonical);
                }
            }
            None => uncanonicalizable.push(old),
        }
    }

    if !uncanonicalizable.is_empty() {
        return Err(WalletError::IndexMigrationAborted {
            detail: format!(
                "the wallet index holds {} record(s) whose public key is not 32 bytes wide, and \
                 RFC-0873 defines no identity form for such a key: {}. The index is left at \
                 version {LEGACY_WALLET_INDEX_VERSION} and nothing was written.",
                uncanonicalizable.len(),
                uncanonicalizable.join(", ")
            ),
        });
    }

    // A record whose DID **contradicts its key** is refused, not
    // rewritten, and the check runs on the record as it was found.
    //
    // The rewrite derives a record's DID from its `pubkey_bytes`, so a
    // record whose stored DID names a different key would be silently
    // overwritten — and the "this record's DID and public key disagree"
    // integrity check, which exists to catch exactly that, could never
    // fire again. Refusing leaves the artifact as it was and names the
    // record, which is what an operator needs: a record that disagrees
    // with itself is a fact to look at, not a spelling to repair.
    for record in &index.records {
        let Ok(key) = <[u8; 32]>::try_from(record.pubkey_bytes.as_slice()) else {
            continue; // already refused above
        };
        let canonical = octo_ident::did_forms::canonical_did_from_key(&key);
        let signature = octo_ident::did_forms::signature_did_from_key(&key);
        let agrees = match octo_ident::did_forms::legacy_hex_did_to_key(record.did.as_str()) {
            // A retired hex spelling carries its key: the two must be
            // the same key.
            Some(named) => named == key,
            // Anything else must be one of the two forms of **this**
            // key. The canonical form is the hash of the key; the
            // signature form is the key itself, and the two are
            // byte-indistinguishable as identities (RFC-0873 Rule F8) —
            // so a record filed under the signature form names this
            // key, and the migration rewrites it to the canonical form
            // rather than refusing it.
            None => {
                record.did.as_str() == canonical.as_str()
                    || record.did.as_str() == signature.as_str()
            }
        };
        if !agrees {
            return Err(WalletError::IndexMigrationAborted {
                detail: format!(
                    "the wallet index holds a record whose DID {} contradicts its public key: \
                     the key mints {}. The index is left at version \
                     {LEGACY_WALLET_INDEX_VERSION} and nothing was written.",
                    record.did, canonical
                ),
            });
        }
    }

    // Pass 2: rewrite the records themselves.
    let mut records: Vec<IdentityRecord> = Vec::with_capacity(index.records.len());
    for record in &index.records {
        let mut record = record.clone();
        if let Some(canonical) = canonical_by_old.get(record.did.as_str()) {
            record.did = Did::new(canonical.clone());
        }
        records.push(record);
    }

    // The records are keyed by DID, so the new DIDs must be re-sorted for
    // the binary search that resolves a DID to a record to keep working.
    // Sorting by the OLD string would leave the index sorted by a key it
    // no longer carries.
    records.sort_by(|a, b| a.did.as_str().cmp(b.did.as_str()));

    // The active pointer names a record, so it is rewritten through the
    // same map. A pointer that names no record is left alone: it is
    // already dangling, and inventing a target for it would be a second
    // change smuggled into a migration.
    let active_did = index.active_did.as_ref().map(|did| {
        canonical_by_old
            .get(did.as_str())
            .map_or_else(|| did.clone(), |canonical| Did::new(canonical.clone()))
    });

    // Each rotation event's successor names an identity. When that
    // identity is among the records, the successor is rewritten through
    // the same map. When it is not, the event's successor cannot be
    // rewritten — there is no key for it — so the event is marked as
    // **not lookup-bearing**: it no longer resolves to a record in this
    // index, and a caller that treated it as a pointer would be reading
    // a DID that names nothing here.
    for record in &mut records {
        let mut rewritten = Vec::with_capacity(record.rotation_history.len());
        for mut event in std::mem::take(&mut record.rotation_history) {
            match canonical_by_old.get(event.successor_did.as_str()) {
                Some(canonical) => {
                    event.successor_did = Did::new(canonical.clone());
                    event.lookup_bearing = true;
                }
                None => {
                    // The successor is not among the records. The event
                    // keeps its spelling and is marked not
                    // lookup-bearing.
                    event.lookup_bearing = false;
                }
            }
            rewritten.push(event);
        }
        record.rotation_history = rewritten;
    }

    let migrated = WalletIndex {
        // The **current** version constant, not a second one. A second
        // constant would equal this one today and diverge the day the
        // version is bumped again — and then the migration would stamp
        // an index with a version the reader refuses, which is the
        // worst possible outcome for a migration.
        version: crate::identity_store::WALLET_INDEX_VERSION,
        active_did,
        records,
        old_to_new: old_to_new.clone(),
    };

    // A migrated index must not itself carry a legacy spelling. The
    // rewrite above guarantees that for the DIDs it could rewrite; the
    // rotation events that could not are the ones marked
    // not-lookup-bearing, and they are the only legacy spellings that
    // may remain.
    migrated.check_no_lookup_bearing_legacy_spelling()?;

    Ok(MigrationOutcome {
        index: migrated,
        old_to_new,
        uncanonicalizable,
    })
}

/// The canonical DID of a record, from the record's own public key.
///
/// `None` when the key is not 32 bytes: RFC-0873 A1.1 defines no
/// identity form for such a key.
fn canonical_did_of_record(record: &IdentityRecord) -> Option<String> {
    let key: [u8; 32] = record.pubkey_bytes.as_slice().try_into().ok()?;
    Some(octo_ident::did_forms::canonical_did_from_key(&key).to_string())
}

/// Whether a DID string is a legacy hex form that A6 can re-mint.
///
/// Used by the registry rewrites, which re-mint by **A2** — the hex form
/// carries the key, so a registry entry can be rewritten without a key
/// source from the wallet's index.
#[must_use]
pub fn legacy_hex_key_of(did: &str) -> Option<[u8; 32]> {
    octo_ident::did_forms::legacy_hex_did_to_key(did)
}

/// The canonical DID of a legacy hex DID string, by A2.
#[must_use]
pub fn canonical_did_of_legacy_hex(did: &str) -> Option<String> {
    let key = legacy_hex_key_of(did)?;
    Some(octo_ident::did_forms::canonical_did_from_key(&key).to_string())
}

/// Whether a DID string is already in the canonical identity form.
///
/// The **signature** form is accepted here, because the two forms are
/// byte-indistinguishable (RFC-0873 Rule F8): a signature-form DID is
/// the canonical form of that identity, spelled the other way. So this
/// predicate cannot tell the two apart, and it says so rather than
/// claiming more than it can know.
#[must_use]
pub fn is_canonical_identity_did(did: &str) -> bool {
    matches!(
        octo_ident::did_forms::parse_identity_did(did),
        Ok(wire) if wire.as_str() == did
    )
}

/// A helper the migration uses to prove that the index it produced holds
/// no legacy spelling in a **lookup-bearing** position.
///
/// A rotation event whose successor is not among the records keeps its
/// old spelling — there is no key to re-mint it from — but it is marked
/// not-lookup-bearing, so nothing resolves through it. This checks that
/// every DID a caller can resolve by is canonical.
impl WalletIndex {
    /// Refuse an index whose lookup-bearing DIDs are not canonical.
    ///
    /// A migrated index that still carried a legacy spelling in a
    /// lookup-bearing position would be the state the migration exists
    /// to remove, and it would be indistinguishable from a migration that
    /// had succeeded.
    ///
    /// The refusal is an **error**, not a panic. The index is
    /// operator-editable — RFC-0873 §Data Migration Mechanism item 5 says
    /// a migration that cannot finish leaves the artifact unmigrated and
    /// readable in its pre-migration form — and a panic is neither an
    /// abort nor a readable artifact: it takes the process down and names
    /// nothing the operator can act on.
    pub(crate) fn check_no_lookup_bearing_legacy_spelling(
        &self,
    ) -> Result<(), WalletError> {
        for record in &self.records {
            if !is_canonical_identity_did(record.did.as_str()) {
                return Err(WalletError::IndexMigrationAborted {
                    detail: format!(
                        "the migrated wallet index record {} is not in the canonical identity \
                         form. The index is left at version {LEGACY_WALLET_INDEX_VERSION} and \
                         nothing was written.",
                        record.did
                    ),
                });
            }
        }
        if let Some(active) = &self.active_did {
            if !is_canonical_identity_did(active.as_str()) {
                return Err(WalletError::IndexMigrationAborted {
                    detail: format!(
                        "the migrated wallet index's active DID {active} is not in the canonical \
                         identity form. The index is left at version {LEGACY_WALLET_INDEX_VERSION} \
                         and nothing was written.",
                    ),
                });
            }
        }
        Ok(())
    }
}
