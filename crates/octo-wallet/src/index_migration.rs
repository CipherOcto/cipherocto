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
//! # Why a doubtful record is marked, not fatal
//!
//! RFC-0873 A1.1 (as amended by RFC-0976): the canonical form is defined
//! over a 32-byte key. The wallet's key is width-agnostic — a
//! Stark-Schnorr key is a different width — and no identity form is
//! defined for a key that is not 32 bytes. Such an identity has nothing to
//! re-mint to, so it keeps its existing spelling.
//!
//! **The migration marks it and continues** (RFC-0873 §Data Migration
//! Mechanism item 5, as amended by RFC-0975, and RFC-0976 Rule G7): the
//! record is kept, marked unverified, excluded from the verified set, and
//! reported. The migration aborts as a whole only on a row it cannot
//! **read**.
//!
//! **Why not abort.** An abort over one doubtful record left **every**
//! record in the index under its legacy spelling, so one record's doubt
//! cost every other record its canonical form. The doubt was not even
//! about an identity: a key of another width is not a holder identity at
//! all (RFC-0976 Rule G3), so there was nothing to verify and nothing to
//! lose. Marking is the discipline RFC-0975's amendment set established
//! for the spend ledger, and the reason is the same: **a doubt about one
//! row must not strand every other row.**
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

use octo_ident::unverified::{UnverifiedIdentity, UnverifiedReason};

use crate::error::WalletError;
use crate::identity_record::{Did, IdentityRecord};
use crate::identity_store::WalletIndex;

/// The artifact name the wallet index's markers carry.
///
/// The marker names the artifact it lives in, so a report that holds
/// markers from several artifacts says which is which.
pub const MARKER_ARTIFACT: &str = "wallet-index";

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
    /// The records the migration **marked** rather than rewriting.
    ///
    /// Each keeps its spelling, carries an RFC-0976 unverified marker,
    /// and is excluded from the verified set. The list is empty when every
    /// record derived, and it names the records the operator has to look
    /// at — not merely that something is wrong.
    pub marked: Vec<UnverifiedIdentity>,
}

/// Rewrite a version-1 index into version 2 (RFC-0873 A6).
///
/// # Errors
///
/// Returns [`WalletError::IndexMigrationAborted`] when the migrated index
/// would still carry a legacy spelling in a **lookup-bearing** position —
/// a position no marker covers. A record the migration cannot canonicalize
/// is **marked**, not fatal: it keeps its spelling, the doubt is recorded,
/// and the migration continues (RFC-0873 §Data Migration Mechanism item 5,
/// as amended by RFC-0975).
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
    // The markers the index already carries are **carried forward**, for
    // the same reason the mapping is: a migration MUST be idempotent
    // (RFC-0873 §Data Migration Mechanism), and a marker a second run
    // dropped would be a doubt that a reopen forgot.
    let mut marked: Vec<UnverifiedIdentity> = index.unverified.clone();

    // Pass 1: the canonical DID of every record, from its own key, and
    // the records that have no canonical DID at all.
    let mut canonical_by_old = canonical_dids(index, &mut marked);

    // Two records that would land on one canonical DID are one identity
    // under two spellings: both are marked and neither is rewritten.
    mark_collisions(&mut canonical_by_old, &mut marked);

    // A record whose stored DID contradicts its key is marked and kept.
    mark_contradictions(index, &mut canonical_by_old, &mut marked);

    // Only a DID that **moved** is recorded. A DID that maps to itself
    // carries no information, and a mapping with identity entries in it
    // would make "is this DID known?" ambiguous — every canonical DID
    // would be in the map, so the map could not distinguish a legacy
    // spelling from the identity it names. A **marked** record did not
    // move, so it is not in the map either.
    for (old, canonical) in &canonical_by_old {
        if canonical != old {
            old_to_new.insert(old.clone(), canonical.clone());
        }
    }

    // Pass 2: the records, the active pointer, the rotation events, and
    // the index itself.
    let migrated = rewritten_index(index, &canonical_by_old, &old_to_new, &mut marked);

    migrated.check_no_lookup_bearing_legacy_spelling()?;

    Ok(MigrationOutcome {
        index: migrated,
        old_to_new,
        marked,
    })
}

/// The canonical DID of every record, from the record's own key.
///
/// A record whose key is not 32 bytes wide has **no** canonical DID, and
/// no identity form is defined for a key of that width (RFC-0873 A1.1 as
/// amended by RFC-0976): there is nothing to re-mint it to, so it is
/// **marked** and keeps the spelling it was found under.
fn canonical_dids(
    index: &WalletIndex,
    marked: &mut Vec<UnverifiedIdentity>,
) -> BTreeMap<String, String> {
    let mut canonical_by_old: BTreeMap<String, String> = BTreeMap::new();
    for record in &index.records {
        let old = record.did.as_str().to_owned();
        match canonical_did_of_record(record) {
            Some(canonical) => {
                canonical_by_old.insert(old, canonical);
            }
            None => {
                // The record's key is not 32 bytes wide, so no identity
                // form exists for it (RFC-0873 A1.1 as amended by
                // RFC-0976) and there is nothing to re-mint it to. The
                // record is **kept**, keeps its spelling, and is
                // **marked** — the migration continues (RFC-0873
                // §Data Migration Mechanism item 5).
                mark(marked, &old, UnverifiedReason::NoKeyAvailable);
            }
        }
    }
    canonical_by_old
}

/// Two records that would land on **one** canonical DID are one identity
/// under two spellings.
///
/// Merging them is not the migration's decision to make — which of the two
/// records is the holder's is the operator's — and the reader refuses an
/// index that holds one DID twice. Both are **marked** and neither is
/// rewritten (RFC-0976 Rule G7): the same answer the spend ledger's
/// migration gives.
fn mark_collisions(
    canonical_by_old: &mut BTreeMap<String, String>,
    marked: &mut Vec<UnverifiedIdentity>,
) {
    let mut collisions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (old, canonical) in canonical_by_old.iter() {
        collisions
            .entry(canonical.clone())
            .or_default()
            .push(old.clone());
    }
    for olds in collisions.values().filter(|v| v.len() > 1) {
        for old in olds {
            if canonical_by_old.remove(old).is_some() {
                mark(marked, old, UnverifiedReason::ContradictsItsKey);
            }
        }
    }
}

/// A record whose stored DID names a **different key** than the one it is
/// filed with.
///
/// The rewrite derives a record's DID from its key, so such a record would
/// be silently overwritten — and the "this record's DID and public key
/// disagree" integrity check could never fire again. It is **kept**, keeps
/// its spelling, and is **marked** instead (RFC-0976 Rule G7, reason
/// `ContradictsItsKey`). The index does not vouch for that record, and it
/// does not destroy it either.
fn mark_contradictions(
    index: &WalletIndex,
    canonical_by_old: &mut BTreeMap<String, String>,
    marked: &mut Vec<UnverifiedIdentity>,
) {
    for record in &index.records {
        let Ok(key) = <[u8; 32]>::try_from(record.pubkey_bytes.as_slice()) else {
            continue; // no canonical DID, and already marked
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
        if agrees {
            continue;
        }
        // It is taken out of the rewrite map, so the rewrite leaves its
        // spelling alone: a marked record keeps the spelling it was found
        // under.
        let old = record.did.as_str().to_owned();
        canonical_by_old.remove(&old);
        mark(marked, &old, UnverifiedReason::ContradictsItsKey);
    }
}

/// The rewritten index: the records, the active pointer, the rotation
/// events, and the markers.
fn rewritten_index(
    index: &WalletIndex,
    canonical_by_old: &BTreeMap<String, String>,
    old_to_new: &BTreeMap<String, String>,
    marked: &mut Vec<UnverifiedIdentity>,
) -> WalletIndex {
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
    // same map. A pointer that names a **marked** record keeps that
    // record's spelling, because the record kept it.
    //
    // A pointer that names **nothing** — the record is not in the index —
    // has no key to be re-minted from, so it cannot be canonicalized. It
    // is **marked** and kept, and the migration continues (RFC-0873
    // §Data Migration Mechanism item 5): inventing a target for it would
    // be a second change smuggled into a migration, and clearing it would
    // destroy the operator's pointer rather than record the doubt.
    let mut active_did = index.active_did.as_ref().map(|did| {
        canonical_by_old
            .get(did.as_str())
            .map_or_else(|| did.clone(), |canonical| Did::new(canonical.clone()))
    });
    if let Some(pointer) = &index.active_did {
        let named = canonical_by_old.contains_key(pointer.as_str())
            || index
                .records
                .iter()
                .any(|record| record.did.as_str() == pointer.as_str());
        if !named {
            mark(marked, pointer.as_str(), UnverifiedReason::NoKeyAvailable);
            active_did = Some(pointer.clone());
        }
    }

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

    WalletIndex {
        // The **current** version constant, not a second one. A second
        // constant would equal this one today and diverge the day the
        // version is bumped again — and then the migration would stamp
        // an index with a version the reader refuses, which is the
        // worst possible outcome for a migration.
        version: crate::identity_store::WALLET_INDEX_VERSION,
        active_did,
        records,
        old_to_new: old_to_new.clone(),
        // The markers ride in the index file, so a doubt that a reopen
        // found is still a doubt after the process that found it is gone.
        unverified: marked.clone(),
    }
}

/// Mark a record whose identity could not be derived.
///
/// The record is **kept**: a doubt about a spelling is not a licence to
/// destroy a record, and the marker is what the operator acts on. The
/// marker rides in the index file, so a reopen does not forget it.
///
/// The **first** observation is kept. The marker records that the doubt
/// was found, and the first time it was found is the fact; a later run
/// that re-observes the same doubt does not rewrite the record of when
/// it first appeared.
fn mark(marked: &mut Vec<UnverifiedIdentity>, did: &str, reason: UnverifiedReason) {
    if marked.iter().any(|m| m.record_id == did) {
        return;
    }
    marked.push(UnverifiedIdentity {
        artifact: MARKER_ARTIFACT.to_owned(),
        record_id: did.to_owned(),
        stored_identity: did.to_owned(),
        reason,
        // The migration has no clock — RFC-0873 §Determinism
        // Requirements makes a migration a deterministic function of the
        // stored state — so the observation is stamped with the epoch,
        // which reads as "not timed". What the operator acts on is the
        // doubt, not the instant it was found; a timestamp that made the
        // migration's output depend on a clock it does not have would
        // break the determinism the RFC requires.
        observed_at_unix_ms: 0,
    });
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
            // A **marked** record keeps its spelling by design: its
            // identity could not be re-derived, so there is nothing to
            // re-mint it to, and the doubt is recorded rather than
            // repaired (RFC-0976 Rule G7). Every other record must be
            // canonical.
            if self.is_marked(record.did.as_str()) {
                continue;
            }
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
            // The pointer may name a marked record: the operator chose
            // that identity, and clearing the pointer would destroy the
            // choice rather than record the doubt.
            if self.is_marked(active.as_str()) {
                return Ok(());
            }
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
