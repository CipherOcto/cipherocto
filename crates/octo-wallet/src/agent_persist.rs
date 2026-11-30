//! Disk-backed agent registry — `agent_registry.json` per wallet root.
//!
//! The substrate's `AGENT_REGISTRY` is a process-global in-memory
//! `BTreeMap<Uuid, AgentRecord>` keyed by `agent_id`; this module is
//! the cross-process persistence boundary that lets a second CLI
//! process see agents registered by a first one (the L3 multi-peer
//! e2e harness reaches this surface for the `agent run` success-path).
//!
//! ## File shape
//!
//! A flat JSON object keyed by `agent_id` (UUID). Each value is a
//! [`PersistedRecord`] — the public `AgentManifest` plus the
//! holder DID, registration timestamp, and current state. The
//! `transitioning: bool` field is RAII-only (RFC-0015-b §X.1) and
//! is **never** serialized; a rehydrated record always starts with
//! `transitioning = false`, which is the correct state for a fresh
//! process boundary.
//!
//! ## Atomic write
//!
//! Same pattern as `octo_cap_macaroon::holder_persist`: serialize →
//! write `.tmp` → rename. A crash mid-write leaves the prior file
//! intact (the `.tmp` is orphan garbage that the next `load` will
//! ignore). The on-disk file is the cross-process boundary the L3
//! harness uses; partial writes would surface as a `serde` error
//! from `load` and fail closed.
//!
//! ## Determinism
//!
//! The `agent_id` derivation lives in `crate::agent_id` (a UUIDv5 over
//! `<manifest_digest>:<holder_did>`), and it is the **one** derivation
//! in the tree: the register path and the RFC-0873 migration both call
//! it. This module receives the `agent_id` from the caller rather than
//! re-deriving it, so the on-disk shape matches the in-memory shape
//! exactly.
//!
//! ## Layer discipline
//!
//! Layer B additive surface (mission 0011-x-s-a-wallet-store-identity
//! §Cross-process Persistence). Depends on the public
//! `AgentManifest` + `AgentState` types and the substrate's
//! `agent_id` derivation (called from `crate::agent_id`). The CLI Layer C
//! consumes the free functions; substrate Layer A is untouched.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent::{AgentManifest, AgentState};

/// Filename of the per-wallet agent registry.
///
/// Path: `<wallet_root>/agent_registry.json` — co-located with
/// `holder_capabilities.json` (octo_cap_macaroon::holder_persist)
/// and `store.json` (the wallet index). Same atomic-write primitive.
pub const REGISTRY_FILENAME: &str = "agent_registry.json";

/// On-disk shape of a single agent record.
///
/// Mirrors the substrate's `AgentRecord` minus the `transitioning:
/// bool` field (RAII-only per RFC-0015-b §X.1; never persisted
/// because it is meaningless across a process boundary — a rehydrated
/// record always starts with the flag cleared). Public re-export
/// shape; the substrate owns the in-memory `AgentRecord` definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedRecord {
    /// The agent's manifest (RFC-0002 §Agent Manifest).
    pub manifest: AgentManifest,
    /// Holder DID, RFC-0010 form. Mirrors `AgentManifest::holder_did`
    /// at registration time but stored separately so the manifest
    /// itself remains canonical and unchanged on state transitions.
    pub holder_did: String,
    /// Unix seconds at which the agent was registered.
    pub registered_at_unix: u64,
    /// Current lifecycle state (RFC-0015-a §6.1). Defaults to
    /// `Registered` for new records; mutated additively by the
    /// `Registered → Running` and `Running → Terminated` edges.
    pub state: AgentState,
    /// Whether the manifest's `signature_hex` no longer signs the bytes
    /// on disk.
    ///
    /// **Why the flag exists.** RFC-0002 §Agent Manifest: the
    /// `signature_hex` is the holder's signature over the canonical JSON
    /// of the manifest's other fields. The RFC-0873 migration rewrites
    /// the manifest's holder DID, so the canonical JSON changes and the
    /// signature no longer signs it. The holder's key is **not** at hand
    /// at migration time, so the signature cannot be re-made there; the
    /// residual is recorded instead of being hidden, and the CLI
    /// surfaces it so the operator knows the manifest must be
    /// re-signed.
    ///
    /// The flag lives on the **registry record**, not on the manifest:
    /// RFC-0002's manifest wire form is unchanged by this RFC.
    ///
    /// `serde(default)` so a registry written before the migration
    /// still parses.
    #[serde(default)]
    pub signature_stale: bool,
}

/// On-disk shape of the full registry: a flat object keyed by
/// `agent_id` (UUID). The keyed-by-UUID shape (vs. the in-memory
/// `BTreeMap<Uuid, _>` which is also keyed by UUID) means the JSON
/// is a stable object — the on-disk order matches the
/// deterministic BTreeMap iteration (RFC-0008 Class B).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedRegistry {
    /// Records, keyed by `agent_id`. JSON shape is `{"<uuid>": {...}}`
    /// (serde's default for `BTreeMap<String, _>`).
    pub records: BTreeMap<Uuid, PersistedRecord>,
    /// The old-to-new `agent_id` mapping the RFC-0873 migration
    /// recorded, old id first.
    ///
    /// **Why it is in the file.** The `agent_id` is derived from the
    /// holder DID, so rewriting the holder DID to the canonical form
    /// moves the id (RFC-0873 Rule F10). A caller that knew an agent
    /// under its old id must be able to find it under the new one, and
    /// the mapping is what says which is which. Absent from a registry
    /// written before the migration, and `serde(default)` so such a
    /// registry still parses.
    #[serde(default)]
    pub old_to_new_agent_id: BTreeMap<Uuid, Uuid>,
}

/// The result of migrating the agent registry to the canonical DID form
/// (RFC-0873 Rules F10/F11).
#[derive(Debug, Clone)]
pub struct RegistryMigration {
    /// The rewritten registry, re-keyed by the recomputed `agent_id`.
    pub registry: PersistedRegistry,
    /// The old-to-new `agent_id` mapping, old id first.
    pub old_to_new_agent_id: BTreeMap<Uuid, Uuid>,
    /// The holder DIDs that were **left untouched**, each named.
    ///
    /// A value that is not a DID form — a placeholder such as
    /// `did:octo:determinism-<uuid>`, which no production path writes
    /// — is not a DID and is not rewritten. A value
    /// that is a DID form but a key the wallet's identity index does
    /// not know is left untouched too: the rewrite's key source is the
    /// index, and there is no key to re-mint from.
    pub untouched_holder_dids: Vec<String>,
}

/// The lowercase hex of a key — how the identity index names it.
fn hex_of(key: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in key {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Migrate the agent registry's holder DIDs to the canonical identity
/// form and re-key it (RFC-0873 Rules F10/F11).
///
/// **The key source is the wallet's identity index**, read as the map
/// from a **key** (its lowercase hex) to that key's canonical DID
/// (`WalletStore::canonical_did_by_key`) — not as the index's
/// old-to-new DID mapping, which is keyed by a *spelling* and would
/// rewrite one retired spelling of a key and leave the other. A
/// registry entry whose `holder_did` is a legacy hex spelling of a key
/// the index knows is rewritten to that key's canonical DID, and the
/// entry's `agent_id` is recomputed over the new holder DID — the id is
/// derived from the holder DID, so rewriting the DID moves the id
/// (Rule F10). The old-to-new id mapping is recorded.
///
/// A value that is not a DID form is left untouched: a placeholder such
/// as `did:octo:determinism-<uuid>` is not an identity, and rewriting
/// it would break the agent path's own equality check. No production
/// path writes such a value — it appears in test fixtures only — but
/// the rule holds for any value that is not a DID form.
///
/// **The migration is idempotent.** An entry already in the canonical
/// form is not rewritten, so its id does not move, and a second pass
/// over a migrated registry changes nothing.
pub fn migrate_registry_to_canonical(
    registry: &PersistedRegistry,
    key_source: &BTreeMap<String, String>,
) -> RegistryMigration {
    let mut records: BTreeMap<Uuid, PersistedRecord> = BTreeMap::new();
    // The mapping the registry already carries is **carried forward**.
    //
    // RFC-0873 §Data Migration Mechanism item 4: the migration records the
    // old-to-new mapping, and "a migration MUST be idempotent: running it
    // twice produces the same state". A mapping rebuilt from scratch on
    // each pass would satisfy the second run only by being empty — and
    // the mapping is the artifact's only record of what an agent's old id
    // became, so the second open would erase it.
    let mut old_to_new_agent_id: BTreeMap<Uuid, Uuid> = registry.old_to_new_agent_id.clone();
    let mut untouched_holder_dids: Vec<String> = Vec::new();

    for (agent_id, record) in &registry.records {
        // The rewrite applies to a legacy hex form **of a key the wallet's
        // identity index knows** (RFC-0873's inventory row for this
        // artifact). So the key source is keyed by the key, not by a
        // spelling: a key has two retired spellings, and a source keyed
        // by spelling would rewrite one of them and leave the other —
        // which is the two-spellings-one-identity defect the row exists
        // to prevent.
        let canonical =
            if let Some(key) = octo_ident::did_forms::legacy_hex_did_to_key(&record.holder_did) {
                let key_hex = hex_of(&key);
                if let Some(canonical) = key_source.get(&key_hex) {
                    canonical.clone()
                } else {
                    // The key is not one the index knows — left untouched,
                    // and reported.
                    untouched_holder_dids.push(record.holder_did.clone());
                    record.holder_did.clone()
                }
            } else {
                // Not a legacy hex form: a canonical DID (already canonical)
                // or a value that is not a DID form at all (a placeholder
                // such as `did:octo:determinism-<uuid>`; no production
                // path writes one). Both are left untouched, and the value
                // that is not a DID form is reported.
                if octo_ident::did_forms::parse_identity_did(&record.holder_did).is_err() {
                    untouched_holder_dids.push(record.holder_did.clone());
                }
                record.holder_did.clone()
            };
        // The manifest carries the holder DID too, and the manifest's
        // **digest** is computed over the manifest's canonical JSON, which
        // contains that field. RFC-0873's inventory row for this artifact
        // says: "the manifest digest and the record's `agent_id` are
        // recomputed". So a record that **moved** has its manifest's
        // holder DID rewritten as well, and the id is derived over the
        // rewritten manifest.
        //
        // A record that did **not** move is left completely alone —
        // manifest included. The manifest's holder DID is its own field,
        // and overwriting it with a record's untouched spelling would put
        // a retired spelling into an identity field the migration was
        // supposed to leave alone: a canonical or scoped manifest holder
        // would be replaced by the retired spelling of the record's
        // holder, and the manifest's digest — and with it the agent's
        // id — would move for an entry that was not rewritten at all.
        //
        // **The migrated id is not the id the register path derives for
        // the same agent.** The manifest's digest covers the manifest's
        // `signature_hex`, and the holder's signature covers the
        // manifest's canonical JSON — so rewriting the holder DID
        // changes the signature, the digest, and with them the id. The
        // id the register path derives is the id over the manifest as
        // the operator re-signs it, which is a different id. The
        // register path therefore detects the duplicate by the
        // manifest's stable `manifest_id` (which the migration does not
        // touch) rather than by the `agent_id` alone; see
        // `crate::agent::existing_agent_id`.
        //
        // The manifest's `signature_hex` was made over the manifest as it
        // was authored, so after a rewrite it no longer signs the bytes
        // on disk. The holder's key is not available at migration time,
        // so the signature cannot be re-made here; the residual is
        // **recorded** (`signature_stale`) and surfaced to the caller,
        // and the holder re-signs the manifest when it re-registers.
        let moved = canonical != record.holder_did;
        let mut manifest = record.manifest.clone();
        if moved {
            manifest.holder_did.clone_from(&canonical);
        }
        let new_agent_id = if moved {
            crate::agent_id::agent_id_for(&manifest, &canonical)
        } else {
            // The entry did not move, so its id does not move either.
            *agent_id
        };
        if new_agent_id != *agent_id {
            old_to_new_agent_id.insert(*agent_id, new_agent_id);
        }
        let mut record = record.clone();
        record.holder_did = canonical;
        record.manifest = manifest;
        // The staleness is a property of the manifest, and it is
        // carried forward: a record that was already stale stays stale,
        // and a record that moved becomes stale.
        record.signature_stale = record.signature_stale || moved;
        records.insert(new_agent_id, record);
    }

    RegistryMigration {
        registry: PersistedRegistry {
            records,
            old_to_new_agent_id: old_to_new_agent_id.clone(),
        },
        old_to_new_agent_id,
        untouched_holder_dids,
    }
}

/// Errors surfaced by the free functions.
///
/// `PersistError` is the substrate-side error type for the agent
/// registry persistence layer. The CLI maps it to the user-facing
/// `WalletError::AgentPersist(_)` variant at the call boundary
/// (the substrate's free functions in `agent.rs` do this mapping
/// once, so the in-memory mutations can be rolled back).
#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    /// I/O failure (read / write / rename).
    #[error("agent registry I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON parse failure (corrupted or partial file). A corrupted
    /// registry is treated as a hard failure so the issue is visible
    /// rather than silently lost.
    #[error("agent registry parse error: {0}")]
    Parse(String),
    /// The on-disk record carries a different `agent_id` than the
    /// one the caller supplied (a hash collision is the only way this
    /// can happen; the substrate's UUIDv5 derivation is
    /// collision-resistant per RFC 4122 §4.3).
    #[error("agent_id mismatch on persist: expected {expected}, got {actual}")]
    AgentIdMismatch {
        /// The agent_id the caller passed.
        expected: Uuid,
        /// The agent_id the on-disk shape actually carries (a hash
        /// collision would surface this).
        actual: Uuid,
    },
}

fn parse_err(e: &serde_json::Error) -> PersistError {
    PersistError::Parse(e.to_string())
}

/// Compose the [`PathBuf`] of the registry file under `wallet_root`.
fn registry_path(wallet_root: &Path) -> PathBuf {
    wallet_root.join(REGISTRY_FILENAME)
}

/// Compose the [`PathBuf`] of the atomic-write staging file.
fn staging_path(wallet_root: &Path) -> PathBuf {
    let mut p = wallet_root.to_path_buf();
    p.push(format!("{REGISTRY_FILENAME}.tmp"));
    p
}

/// Load the on-disk registry. A missing file returns an empty
/// `PersistedRegistry` (the directory may not exist yet either; that
/// is also OK and returns empty, so the first register lazily creates
/// the directory).
///
/// # Errors
/// `PersistError::Io` on filesystem failure,
/// `PersistError::Parse` on corrupt JSON.
pub fn load(wallet_root: &Path) -> Result<PersistedRegistry, PersistError> {
    let path = registry_path(wallet_root);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<PersistedRegistry>(&bytes).map_err(|e| parse_err(&e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PersistedRegistry::default()),
        Err(e) => Err(PersistError::Io(e)),
    }
}

/// Save the registry atomically: serialize → write `.tmp` → rename.
///
/// The `.tmp` rename is `std::fs::rename`, which is atomic on POSIX
/// when both source and target are on the same filesystem (the
/// `wallet_root` is a single directory, so the staging file and the
/// final file share a filesystem by construction).
///
/// # Errors
/// `PersistError::Io` on filesystem failure,
/// `PersistError::Parse` on serialization failure.
pub fn save(wallet_root: &Path, registry: &PersistedRegistry) -> Result<(), PersistError> {
    let serialized = serde_json::to_vec_pretty(registry).map_err(|e| parse_err(&e))?;
    let staging = staging_path(wallet_root);
    std::fs::write(&staging, &serialized)?;
    std::fs::rename(&staging, registry_path(wallet_root))?;
    Ok(())
}

/// Append a new `PersistedRecord` to the registry file. Atomic write
/// via the same `.tmp` + rename primitive as `save`.
///
/// # Errors
/// `PersistError::Io` on filesystem failure, `PersistError::Parse` if
/// the existing file is corrupt, `PersistError::AgentIdMismatch` if
/// the on-disk record carries a different `agent_id` (hash collision).
pub fn register(
    agent_id: Uuid,
    record: &PersistedRecord,
    wallet_root: &Path,
) -> Result<(), PersistError> {
    let mut registry = load(wallet_root)?;
    if let Some(existing) = registry.records.get(&agent_id) {
        // Defensive: if the on-disk shape carries the same key but
        // a different serialized agent_id (impossible under the
        // UUIDv5 derivation, but the type system allows it), surface
        // the mismatch. The caller (`register_agent`) then rolls
        // back the in-memory insert and returns `AgentPersist`.
        if existing.manifest.manifest_id != record.manifest.manifest_id {
            return Err(PersistError::AgentIdMismatch {
                expected: agent_id,
                actual: existing.manifest.manifest_id,
            });
        }
    }
    registry.records.insert(agent_id, record.clone());
    save(wallet_root, &registry)
}

/// Apply a state transition to the on-disk record identified by
/// `agent_id`. Atomic write via the same `.tmp` + rename primitive.
///
/// # Errors
/// `PersistError::Io` on filesystem failure, `PersistError::Parse` if
/// the existing file is corrupt.
pub fn transition(
    agent_id: Uuid,
    target: AgentState,
    wallet_root: &Path,
) -> Result<(), PersistError> {
    let mut registry = load(wallet_root)?;
    let entry = registry
        .records
        .get_mut(&agent_id)
        .ok_or_else(|| PersistError::Parse(format!("agent_id {agent_id} not in registry")))?;
    entry.state = target;
    save(wallet_root, &registry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record() -> PersistedRecord {
        PersistedRecord {
            manifest: AgentManifest {
                manifest_id: Uuid::new_v4(),
                holder_did: format!("did:octo:zPersist-{}", Uuid::new_v4()),
                label: Some("persist-test".to_string()),
                created_at_unix: 1_700_000_000,
                signature_hex: "00".repeat(64),
            },
            holder_did: "did:octo:placeholder".to_string(),
            registered_at_unix: 1_700_000_001,
            state: AgentState::Registered,
            signature_stale: false,
        }
    }

    /// A missing file returns an empty registry, not an error. The
    /// first register on a fresh wallet would otherwise crash.
    #[test]
    fn load_missing_returns_empty() {
        let tmp = tempdir();
        let reg = load(&tmp).expect("missing file returns empty");
        assert!(reg.records.is_empty());
    }

    /// `register` then `transition` then `load` round-trips the
    /// record on disk. The `transitioning` field is RAII-only and
    /// is never serialized; this test pins the on-disk shape by
    /// asserting the deserialized record has the same `state` the
    /// transition wrote.
    #[test]
    fn register_then_transition_then_persisted() {
        let tmp = tempdir();
        let record = sample_record();
        let agent_id = record.manifest.manifest_id;
        register(agent_id, &record, &tmp).expect("register");

        transition(agent_id, AgentState::Running, &tmp).expect("transition");
        let after = load(&tmp).expect("load after transition");
        let entry = after.records.get(&agent_id).expect("entry persisted");
        assert_eq!(entry.state, AgentState::Running);
        assert_eq!(entry.manifest.manifest_id, record.manifest.manifest_id);
    }

    /// Atomic write: a crash mid-write leaves the prior file intact.
    /// Pinned by asserting the staging file does NOT exist after a
    /// successful save (rename consumed it). A future regression
    /// that wrote directly to the final path would not show up here,
    /// but the staging rename is the only way to get atomicity on
    /// POSIX.
    #[test]
    fn save_uses_staging_rename_not_direct_write() {
        let tmp = tempdir();
        let mut registry = PersistedRegistry::default();
        let record = sample_record();
        registry.records.insert(record.manifest.manifest_id, record);
        save(&tmp, &registry).expect("save");

        let staging = staging_path(&tmp);
        assert!(
            !staging.exists(),
            "staging path must not survive a successful save: {staging:?}"
        );
        assert!(registry_path(&tmp).exists());
    }

    /// Cross-process round trip: write via the public free fn, then
    /// load via the public free fn from a fresh process-state
    /// perspective (the on-disk file IS the cross-process boundary).
    #[test]
    fn cross_process_via_disk_round_trip() {
        let tmp = tempdir();
        let record = sample_record();
        let agent_id = record.manifest.manifest_id;
        register(agent_id, &record, &tmp).expect("register");
        // Simulate a process restart: a fresh `load` reads only the
        // on-disk file (no in-memory state involved).
        let after = load(&tmp).expect("load fresh");
        let entry = after.records.get(&agent_id).expect("entry round-trips");
        assert_eq!(entry.state, AgentState::Registered);
        assert_eq!(entry.manifest.manifest_id, record.manifest.manifest_id);
        assert_eq!(entry.holder_did, record.holder_did);
    }

    fn tempdir() -> PathBuf {
        // Per-test unique path: cargo's default harness runs tests in
        // parallel within a single process, so a PID-keyed tempdir races
        // across the four tests in this module. Each test gets its own
        // subdirectory keyed by the test fn name + the OS nanotime
        // counter, so a torn write in one test cannot leak entries
        // into another.
        let base = std::env::temp_dir().join(format!(
            "octo-wallet-agent-persist-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0u128, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&base).expect("mkdir");
        base
    }
}
