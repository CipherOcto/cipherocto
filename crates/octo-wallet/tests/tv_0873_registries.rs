//! RFC-0873 §Data Migration Mechanism — the two wallet registries.
//!
//! - The **agent registry** (`agent_registry.json`) stores a holder DID
//!   and is keyed by an `agent_id` derived from that DID, so rewriting
//!   the DID re-keys the registry (Rule F10/F11).
//! - The **capability holder registry** (`holder_capabilities.json`)
//!   stores a holder DID per minted capability, and the list path
//!   filters by it (Rule F4/F10).
//!
//! The two rewrites differ in their **key source**, and the difference
//! is the point:
//!
//! - The agent registry's rewrite uses the wallet's identity index, read
//!   as the map from a **key** (its lowercase hex) to that key's
//!   canonical DID. It rewrites a holder DID that is a legacy hex
//!   spelling of a key the index **knows** — so both retired spellings
//!   of one key land on the same canonical DID.
//! - The holder registry's rewrite uses **A2**: the legacy hex form
//!   carries the key in its payload, so an entry re-mints without a key
//!   source at all.

use std::collections::BTreeMap;

use octo_wallet::agent::AgentManifest;
use octo_wallet::agent_id::derive_agent_id;
use octo_wallet::agent_persist::{
    migrate_registry_to_canonical as migrate_agent_registry, PersistedRecord, PersistedRegistry,
};

/// A 32-byte key for a fixture identity.
const KEY_A: [u8; 32] = [0x11; 32];
/// A second 32-byte key.
const KEY_B: [u8; 32] = [0x22; 32];

/// The legacy bare-hex DID of a key.
fn legacy_did(key: &[u8; 32]) -> String {
    format!("did:octo:{}", hex::encode(key))
}

/// The canonical DID of a key.
fn canonical_did(key: &[u8; 32]) -> String {
    octo_ident::did_forms::canonical_did_from_key(key).to_string()
}

/// A fixture manifest.
fn manifest(holder_did: &str) -> AgentManifest {
    AgentManifest {
        manifest_id: uuid::Uuid::parse_str("6ba7b811-9dad-11d1-80b4-00c04fd430c8")
            .expect("well-formed uuid"),
        holder_did: holder_did.to_owned(),
        label: Some("build-runner-01".to_owned()),
        created_at_unix: 1_700_000_000,
        signature_hex: String::new(),
    }
}

/// A registry holding one agent whose holder DID is `holder_did`.
fn registry_with(holder_did: &str) -> (PersistedRegistry, uuid::Uuid) {
    let m = manifest(holder_did);
    let agent_id = derive_agent_id(&m.digest_hex(), holder_did);
    let registry = PersistedRegistry {
        records: BTreeMap::from([(
            agent_id,
            PersistedRecord {
                manifest: m,
                holder_did: holder_did.to_owned(),
                registered_at_unix: 1_700_000_000,
                state: octo_wallet::agent::AgentState::Registered,
                signature_stale: false,
            },
        )]),
        old_to_new_agent_id: BTreeMap::new(),
    };
    (registry, agent_id)
}

/// A registry holding one agent with the given manifest.
fn registry_with_manifest(m: &AgentManifest) -> (PersistedRegistry, uuid::Uuid) {
    let agent_id = derive_agent_id(&m.digest_hex(), m.holder_did.as_str());
    let registry = PersistedRegistry {
        records: BTreeMap::from([(
            agent_id,
            PersistedRecord {
                manifest: m.clone(),
                holder_did: m.holder_did.clone(),
                registered_at_unix: 1_700_000_000,
                state: octo_wallet::agent::AgentState::Registered,
                signature_stale: false,
            },
        )]),
        old_to_new_agent_id: BTreeMap::new(),
    };
    (registry, agent_id)
}

/// The wallet's identity index mapping: the **key** (its lowercase hex)
/// → the canonical DID, for the identities the index holds.
fn key_source() -> BTreeMap<String, String> {
    BTreeMap::from([
        (key_hex(&KEY_A), canonical_did(&KEY_A)),
        (key_hex(&KEY_B), canonical_did(&KEY_B)),
    ])
}

/// The lowercase hex of a key — how the index names it.
fn key_hex(key: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in key {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// An agent registry entry whose holder DID is a legacy hex spelling of
/// a key the wallet's index knows is rewritten, and its `agent_id` is
/// recomputed over the new holder DID.
#[test]
fn an_agent_registry_holder_did_is_rewritten_and_the_agent_id_recomputed() {
    let (registry, old_agent_id) = registry_with(&legacy_did(&KEY_A));

    let migrated = migrate_agent_registry(&registry, &key_source());

    let new_agent_id = migrated
        .old_to_new_agent_id
        .get(&old_agent_id)
        .copied()
        .expect("the agent id moved, and the mapping records it");

    assert_ne!(
        new_agent_id, old_agent_id,
        "the id is derived from the holder DID, so rewriting the DID moves the id"
    );

    let record = migrated
        .registry
        .records
        .get(&new_agent_id)
        .expect("the entry is keyed by its new id");
    assert_eq!(
        record.holder_did,
        canonical_did(&KEY_A),
        "the holder DID is rewritten to the canonical form"
    );

    // The new id is the derivation over the **new** holder DID.
    assert_eq!(
        new_agent_id,
        derive_agent_id(&record.manifest.digest_hex(), &record.holder_did),
        "the id is the shared derivation over the rewritten holder DID"
    );
}

/// The manifest's own holder DID is rewritten too, and the manifest
/// digest is recomputed over the rewritten manifest.
///
/// RFC-0873's inventory row for this artifact: "the manifest digest and
/// the record's `agent_id` are recomputed". The digest is computed over
/// the manifest's canonical JSON, which contains the holder DID — so a
/// manifest left holding the retired spelling would make the digest a
/// digest of the retired spelling, and the id would not be the id the
/// register path derives for the same agent once its manifest carries the
/// canonical DID.
#[test]
fn the_manifests_holder_did_is_rewritten_and_the_digest_follows() {
    let (registry, old_agent_id) = registry_with(&legacy_did(&KEY_A));
    let old_digest = registry
        .records
        .get(&old_agent_id)
        .expect("the entry")
        .manifest
        .digest_hex();

    let migrated = migrate_agent_registry(&registry, &key_source());
    let new_agent_id = migrated
        .old_to_new_agent_id
        .get(&old_agent_id)
        .copied()
        .expect("the id moved");
    let record = migrated
        .registry
        .records
        .get(&new_agent_id)
        .expect("the entry is keyed by its new id");

    assert_eq!(
        record.manifest.holder_did,
        canonical_did(&KEY_A),
        "the manifest's holder DID is an identity field, so it carries the canonical form \
         (RFC-0873 Rule F1)"
    );
    assert_ne!(
        record.manifest.digest_hex(),
        old_digest,
        "the digest is recomputed over the rewritten manifest"
    );

    // The migrated id is the derivation over the **rewritten** manifest.
    assert_eq!(
        new_agent_id,
        derive_agent_id(&record.manifest.digest_hex(), &record.holder_did),
        "the id is the shared derivation over the rewritten manifest and the rewritten holder"
    );
}

/// The migrated `agent_id` is **not** the id the register path derives
/// for the same agent — and the register path detects the duplicate
/// anyway.
///
/// RFC-0873 rewrites the manifest's holder DID, and the manifest's
/// digest covers the manifest's `signature_hex`, which the holder's
/// signature covers — so a rewrite moves the digest and with it the id.
/// The operator re-signs the manifest when they re-register, so the
/// register path's id is a *different* id for the same agent. Two ids
/// for one agent would split the record, so the register path compares
/// the manifest's stable `manifest_id` and the holder instead.
#[test]
fn a_re_registration_of_a_migrated_agent_is_refused_as_a_duplicate() {
    // A manifest with a **real** signature: an empty `signature_hex`
    // would make the digest insensitive to the rewrite, and the property
    // under test would not be exercised.
    let mut signed = manifest(&legacy_did(&KEY_A));
    signed.signature_hex = "a1b2c3d4e5f60718".to_owned();
    let (registry, old_agent_id) = registry_with_manifest(&signed);

    let migrated = migrate_agent_registry(&registry, &key_source());
    let new_agent_id = migrated
        .old_to_new_agent_id
        .get(&old_agent_id)
        .copied()
        .expect("the id moved");
    let record = migrated
        .registry
        .records
        .get(&new_agent_id)
        .expect("the entry is keyed by its new id");

    // The operator re-signs the manifest over the canonical holder DID
    // and re-registers it: the register path derives a different id.
    let mut resigned = record.manifest.clone();
    resigned.signature_hex = "9988776655443322".to_owned();
    let register_path_id = derive_agent_id(&resigned.digest_hex(), &canonical_did(&KEY_A));
    assert_ne!(
        register_path_id, new_agent_id,
        "the migrated id is not the id the register path derives: the rewrite moved the digest"
    );

    // And the duplicate is nevertheless detected: the manifest id and
    // the holder name the same agent.
    let found = octo_wallet::agent::existing_agent_id(
        migrated
            .registry
            .records
            .iter()
            .map(|(id, rec)| (*id, &rec.manifest, rec.holder_did.as_str())),
        record.manifest.manifest_id,
        &canonical_did(&KEY_A),
    );
    assert_eq!(
        found,
        Some(new_agent_id),
        "the register path finds the migrated record under the manifest id and the canonical \
         holder, so a re-registration is refused instead of inserting a second record"
    );
}

/// A migrated manifest's signature no longer signs the bytes on disk,
/// and the record says so.
///
/// The holder's key is not available at migration time, so the signature
/// cannot be re-made there. The residual is recorded on the record and
/// surfaced to the caller (RFC-0002 §Agent Manifest: the signature is
/// over the canonical JSON of the manifest's other fields, and the
/// rewrite changed that JSON).
#[test]
fn a_migrated_record_is_marked_as_carrying_a_stale_signature() {
    let (registry, old_agent_id) = registry_with(&legacy_did(&KEY_A));

    let migrated = migrate_agent_registry(&registry, &key_source());
    let new_agent_id = migrated
        .old_to_new_agent_id
        .get(&old_agent_id)
        .copied()
        .expect("the id moved");
    assert!(
        migrated
            .registry
            .records
            .get(&new_agent_id)
            .expect("the entry")
            .signature_stale,
        "the manifest was rewritten, so the holder's signature no longer signs it"
    );

    // A record that did **not** move is not marked: nothing was
    // rewritten, so the signature still signs the bytes on disk.
    let (untouched, untouched_id) = registry_with(&canonical_did(&KEY_A));
    let migrated = migrate_agent_registry(&untouched, &key_source());
    assert!(
        !migrated
            .registry
            .records
            .get(&untouched_id)
            .expect("the entry")
            .signature_stale,
        "a record that did not move keeps its signature"
    );
}

/// A **scoped** holder DID — `did:octo:peer:alice` — is not an
/// identity form, so it is left untouched and reported.
#[test]
fn a_scoped_holder_did_is_left_untouched_and_reported() {
    let scoped = "did:octo:peer:alice";
    let (registry, old_agent_id) = registry_with(scoped);

    let migrated = migrate_agent_registry(&registry, &key_source());

    assert_eq!(
        migrated.untouched_holder_dids,
        vec![scoped.to_owned()],
        "a scoped DID is not an identity, so it is reported as untouched"
    );
    let record = migrated
        .registry
        .records
        .get(&old_agent_id)
        .expect("the entry keeps its id");
    assert_eq!(
        record.holder_did, scoped,
        "a scoped DID is left exactly as it was"
    );
}

/// An **already-canonical** holder DID is left untouched — and is **not**
/// reported, because nothing is wrong with it.
#[test]
fn an_already_canonical_holder_did_is_left_untouched_and_not_reported() {
    let canonical = canonical_did(&KEY_A);
    let (registry, old_agent_id) = registry_with(&canonical);

    let migrated = migrate_agent_registry(&registry, &key_source());

    assert!(
        migrated.untouched_holder_dids.is_empty(),
        "a canonical holder DID is not an untouched *failure*: {:?}",
        migrated.untouched_holder_dids
    );
    assert_eq!(
        migrated.old_to_new_agent_id.get(&old_agent_id),
        None,
        "nothing moved, so the id did not move"
    );
    let record = migrated
        .registry
        .records
        .get(&old_agent_id)
        .expect("the entry keeps its id");
    assert_eq!(
        record.holder_did, canonical,
        "the canonical form is unchanged"
    );
}

/// A **signature-form** holder DID is left untouched — and is not
/// reported either.
///
/// The canonical form and the signature form are byte-indistinguishable
/// (RFC-0873 A2), so this boundary cannot tell them apart. Rule F8 says
/// a boundary that cannot distinguish MUST NOT *store* the value as an
/// identity; it does not say it must refuse a value it is handed. The
/// record already holds the value, the migration cannot prove it is the
/// signature form, and rewriting it would be a guess — so it is left
/// alone. The report therefore names only the values the vocabulary
/// refuses.
#[test]
fn a_signature_form_holder_did_is_left_untouched_and_not_reported() {
    let signature_form = octo_ident::did_forms::signature_did_from_key(&KEY_A)
        .as_str()
        .to_owned();
    let (registry, old_agent_id) = registry_with(&signature_form);

    let migrated = migrate_agent_registry(&registry, &key_source());

    assert!(
        migrated.untouched_holder_dids.is_empty(),
        "the boundary cannot distinguish the signature form from the canonical form, so it \
         does not report it as a failure: {:?}",
        migrated.untouched_holder_dids
    );
    let record = migrated
        .registry
        .records
        .get(&old_agent_id)
        .expect("the entry keeps its id");
    assert_eq!(
        record.holder_did, signature_form,
        "the signature form is left exactly as it was: rewriting it would be a guess"
    );
}

/// A holder DID that is **not** a DID form — the determinism
/// placeholder the agent path writes — is left untouched. Rewriting it
/// would break the agent path's own equality check.
#[test]
fn a_holder_did_that_is_not_a_did_form_is_left_untouched() {
    let placeholder = format!("did:octo:determinism-{}", uuid::Uuid::new_v4());
    let (registry, old_agent_id) = registry_with(&placeholder);

    let migrated = migrate_agent_registry(&registry, &key_source());

    assert_eq!(
        migrated.old_to_new_agent_id.get(&old_agent_id),
        None,
        "nothing moved, so the id did not move"
    );
    let record = migrated
        .registry
        .records
        .get(&old_agent_id)
        .expect("the entry keeps its id");
    assert_eq!(
        record.holder_did, placeholder,
        "the placeholder is not an identity and is not rewritten"
    );
    assert_eq!(
        migrated.untouched_holder_dids,
        vec![placeholder],
        "and it is reported as untouched"
    );
}

/// A holder DID that is a DID form but a key the wallet's index does
/// **not** know is left untouched: the rewrite's key source is the
/// index, and there is no key to re-mint from.
#[test]
fn a_holder_did_the_index_does_not_know_is_left_untouched() {
    let stranger = legacy_did(&[0x99u8; 32]);
    let (registry, old_agent_id) = registry_with(&stranger);

    let migrated = migrate_agent_registry(&registry, &key_source());

    assert_eq!(
        migrated.untouched_holder_dids,
        vec![stranger.clone()],
        "the entry is reported as untouched"
    );
    let record = migrated
        .registry
        .records
        .get(&old_agent_id)
        .expect("the entry keeps its id");
    assert_eq!(
        record.holder_did, stranger,
        "the wallet does not know that key, so there is nothing to re-mint it to"
    );
}

/// The old-to-new `agent_id` mapping is recorded **in the registry
/// file**, so a caller that knew an agent under its old id can find it
/// under the new one.
#[test]
fn the_agent_id_mapping_is_recorded_in_the_registry() {
    let (registry, old_agent_id) = registry_with(&legacy_did(&KEY_A));
    let migrated = migrate_agent_registry(&registry, &key_source());

    assert!(
        migrated
            .registry
            .old_to_new_agent_id
            .contains_key(&old_agent_id),
        "the mapping is carried in the registry the migration returns"
    );

    // And it survives a round trip through the on-disk shape.
    let json = serde_json::to_value(&migrated.registry).expect("serialize");
    let round_tripped: octo_wallet::agent_persist::PersistedRegistry =
        serde_json::from_value(json).expect("parse");
    assert_eq!(
        round_tripped.old_to_new_agent_id, migrated.registry.old_to_new_agent_id,
        "the mapping survives the round trip"
    );
}

/// The **other** retired spelling of a key the index knows is rewritten
/// too.
///
/// A key has two retired hex spellings — the unmarked one and the marked
/// `0x` one — and RFC-0873's inventory row for this artifact says the
/// rewrite applies to "a legacy hex form **of a key known to the wallet's
/// identity index**". The condition is about the key, so both spellings
/// of one key must land on the same canonical DID.
#[test]
fn the_other_retired_spelling_of_a_known_key_is_rewritten_too() {
    let marked = format!("did:octo:0x{}", key_hex(&KEY_A));
    let (registry, old_agent_id) = registry_with(&marked);

    let migrated = migrate_agent_registry(&registry, &key_source());
    let new_agent_id = migrated
        .old_to_new_agent_id
        .get(&old_agent_id)
        .copied()
        .expect("the id moved");
    let record = migrated
        .registry
        .records
        .get(&new_agent_id)
        .expect("the entry is keyed by its new id");
    assert_eq!(
        record.holder_did,
        canonical_did(&KEY_A),
        "the marked spelling names the same key, so it lands on the same canonical DID"
    );
}

/// The agent registry's migration is idempotent.
#[test]
fn the_agent_registry_migration_is_idempotent() {
    let (registry, _) = registry_with(&legacy_did(&KEY_A));
    let once = migrate_agent_registry(&registry, &key_source());
    let twice = migrate_agent_registry(&once.registry, &key_source());

    assert_eq!(
        once.registry.records.len(),
        twice.registry.records.len(),
        "a second pass does not add or drop entries"
    );
    assert!(
        !twice.old_to_new_agent_id.is_empty(),
        "a second pass must not erase the mapping the first pass recorded: {:?}",
        twice.old_to_new_agent_id
    );
    assert_eq!(
        twice.old_to_new_agent_id, once.old_to_new_agent_id,
        "the mapping is carried forward: RFC-0873 §Data Migration Mechanism says a migration \
         must be idempotent, and the mapping is the only record of what an agent's old id \
         became"
    );
    for (id, record) in &once.registry.records {
        let again = twice
            .registry
            .records
            .get(id)
            .expect("the entry survives the second pass");
        assert_eq!(
            record.holder_did, again.holder_did,
            "the holder DID does not change on a second pass"
        );
    }
}

// ------------------------------------------------------------------
// The capability holder registry
// ------------------------------------------------------------------

/// The holder registry's rewrite is by **A2**: the legacy hex form
/// carries the key, so an entry re-mints without a key source.
#[test]
fn a_capability_holder_registry_entry_re_mints_by_a2_without_a_key_source() {
    use octo_cap_macaroon::holder_persist::{
        migrate_registry_to_canonical, HolderEntry, PersistedRegistry as HolderRegistry,
    };

    let legacy = legacy_did(&KEY_A);
    let registry = HolderRegistry {
        entries: vec![HolderEntry {
            holder_did: legacy.clone(),
            summary: octo_cap_macaroon::cli_summary::CapabilitySummary {
                cap_id: "0011223344556677".to_owned(),
                root_id: "8899aabbccddeeff".to_owned(),
                caveats: Vec::new(),
                remaining_budget: None,
                expires_at_unix: None,
            },
            minted_at_unix: 1_700_000_000,
        }],
    };

    let migrated = migrate_registry_to_canonical(&registry);

    assert_eq!(
        migrated.registry.entries[0].holder_did,
        canonical_did(&KEY_A),
        "the entry re-mints to the canonical DID of the key its hex form carried"
    );
    assert!(
        migrated.uncanonical_holder_dids.is_empty(),
        "nothing was left untouched"
    );
}

/// An entry whose `holder_did` is not a legacy hex form is left
/// untouched and reported as uncanonical.
#[test]
fn a_capability_holder_registry_entry_that_is_not_a_legacy_form_is_reported() {
    use octo_cap_macaroon::holder_persist::{
        migrate_registry_to_canonical, HolderEntry, PersistedRegistry as HolderRegistry,
    };

    let scoped = "did:octo:peer:alice";
    let registry = HolderRegistry {
        entries: vec![HolderEntry {
            holder_did: scoped.to_owned(),
            summary: octo_cap_macaroon::cli_summary::CapabilitySummary {
                cap_id: "0011223344556677".to_owned(),
                root_id: "8899aabbccddeeff".to_owned(),
                caveats: Vec::new(),
                remaining_budget: None,
                expires_at_unix: None,
            },
            minted_at_unix: 1_700_000_000,
        }],
    };

    let migrated = migrate_registry_to_canonical(&registry);

    assert_eq!(
        migrated.registry.entries[0].holder_did, scoped,
        "a scoped DID is not an identity form and is not rewritten"
    );
    assert_eq!(
        migrated.uncanonical_holder_dids,
        vec![scoped.to_owned()],
        "and it is reported as uncanonical"
    );
}

/// The lookup path compares canonically, so the capability-list path
/// still matches the wallet's own entries after the migration.
#[test]
fn the_capability_list_path_compares_canonically() {
    use octo_cap_macaroon::holder_persist::canonicalize_holder_did;

    assert_eq!(
        canonicalize_holder_did(&legacy_did(&KEY_A)),
        canonical_did(&KEY_A),
        "a legacy spelling and the canonical spelling of one key compare equal"
    );
    assert_eq!(
        canonicalize_holder_did(&canonical_did(&KEY_A)),
        canonical_did(&KEY_A),
        "a canonical spelling is unchanged"
    );
    assert_eq!(
        canonicalize_holder_did("did:octo:peer:alice"),
        "did:octo:peer:alice",
        "a value that is not a legacy form is left exactly as it is"
    );
}
