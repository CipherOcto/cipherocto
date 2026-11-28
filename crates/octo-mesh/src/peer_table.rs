//! Peer-table persistence + substrate functions (RFC-0011-f).
//!
//! Owns:
//! - Atomic TOML read/write of `$OCTO_HOME/mesh/peers.toml`
//!   (0700 perms, write-to-tmp + fsync + rename).
//! - Substrate functions: `add_peer`, `remove_peer`, `list_peers`.
//!
//! Split from `peer.rs` per Wave 1.5 hygiene callout. The
//! persistence path lives in this module so the substrate types
//! (`TrustLevel`, `EndpointUri`, `PeerRecord`/`PeerSummary`/
//! `PeerFilter`) stay free of filesystem concerns.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::endpoint::EndpointUri;
use crate::error::MeshError;
use crate::peer_record::{PeerFilter, PeerRecord, PeerSummary};
use crate::trust_level::TrustLevel;
// Bring `DidCodec::parse` into scope — the trait is implemented on
// `CanonicalCodec` but the method is a trait method, not an inherent
// associated function.

/// TOML on-disk schema wrapper. The inner `Vec<PeerRecord>` is the
/// substrate truth; the wrapper carries the schema version for
/// future migrations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PeerTableFile {
    /// Schema version (RFC-0011-f §Compatibility "schema_version
    /// discipline"). v1 = initial landing.
    schema_version: u32,
    /// Peer records (substrate truth).
    peers: Vec<PeerRecord>,
}

const PEER_TABLE_SCHEMA_VERSION: u32 = 1;

/// Resolve the canonical peer-table path for an `$OCTO_HOME`.
#[must_use]
pub fn peer_table_path(octo_home: &Path) -> PathBuf {
    octo_home.join("mesh").join("peers.toml")
}

/// Ensure `$OCTO_HOME/mesh/` exists with 0700 permissions. Idempotent.
fn ensure_mesh_dir(octo_home: &Path) -> Result<PathBuf, MeshError> {
    let dir = octo_home.join("mesh");
    fs::create_dir_all(&dir)
        .map_err(|e| MeshError::Io(format!("create mesh dir {}: {e}", dir.display())))?;
    let perms = std::fs::Permissions::from_mode(0o700);
    fs::set_permissions(&dir, perms)
        .map_err(|e| MeshError::Io(format!("set mesh dir perms: {e}")))?;
    Ok(dir)
}

/// The peer records the last load could **not** migrate, each named.
///
/// A row whose DID the vocabulary cannot read is left in its pre-
/// migration spelling and the read continues (RFC-0873 §Data Migration
/// Mechanism, item 5). This is where the operator finds out which row
/// that was: the table stays readable, and the row that was not
/// migrated is named rather than silently left behind.
static UNMIGRATED_PEERS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn unmigrated_peers_slot() -> &'static Mutex<Vec<String>> {
    UNMIGRATED_PEERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn record_unmigrated_peers(dids: Vec<String>) {
    let mut slot = unmigrated_peers_slot()
        .lock()
        .expect("peer-table report mutex poisoned");
    *slot = dids;
}

/// The peer records the last load could not migrate.
///
/// Empty when every record migrated.
#[must_use]
pub fn unmigrated_peer_dids() -> Vec<String> {
    unmigrated_peers_slot()
        .lock()
        .expect("peer-table report mutex poisoned")
        .clone()
}

/// Load the peer table from disk. Returns an empty table if the file
/// does not yet exist (v1.0 initial state — first `add_peer` creates
/// the file).
fn load_table(path: &Path) -> Result<PeerTableFile, MeshError> {
    if !path.exists() {
        return Ok(PeerTableFile {
            schema_version: PEER_TABLE_SCHEMA_VERSION,
            peers: Vec::new(),
        });
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| MeshError::Io(format!("read {}: {e}", path.display())))?;
    let mut parsed: PeerTableFile = toml::from_str(&raw)
        .map_err(|e| MeshError::TomlParse(format!("{}: {e}", path.display())))?;
    // RFC-0873 Rule F11: the table's key is a DID, so the records are
    // stored and looked up in the canonical form. A record filed under a
    // legacy spelling is **re-keyed** here rather than duplicated.
    //
    // A record whose DID the vocabulary cannot read is **left as it is**
    // and the read continues. RFC-0873 §Data Migration Mechanism, item
    // 5: a migration that cannot finish leaves the artifact unmigrated
    // and **readable in its pre-migration form**. Failing the whole
    // read would leave the table unreadable, which is the opposite of
    // that: one unreadable record would take every peer with it. The
    // row that could not be migrated is reported instead — see
    // [`unmigrated_peer_dids`].
    let mut unmigrated: Vec<String> = Vec::new();
    for record in &mut parsed.peers {
        match canonical_peer_did(&record.peer_did) {
            Ok(canonical) => record.peer_did = canonical,
            Err(_) => unmigrated.push(record.peer_did.clone()),
        }
    }
    record_unmigrated_peers(unmigrated);
    Ok(parsed)
}

/// Acquire the cross-process advisory lock guarding the peer table.
///
/// `add_peer` and `remove_peer` are read-modify-write over the whole
/// table. Without exclusion, two `octo` processes mutating the same
/// node home both read the pre-mutation table and the later rename
/// publishes a table that silently drops the earlier peer's record —
/// a peer the operator added with a success exit code simply
/// disappears. The lock makes the whole read-modify-write atomic
/// across processes.
///
/// The lock is an advisory `flock(2)` on a sibling lock file, matching
/// the spend-ledger lock pattern in `quota-router-storage` (mission
/// 0862-c3). The OS releases it when the returned `File` is dropped,
/// including on abnormal process exit, so no stale-lock recovery is
/// needed.
fn acquire_table_lock(dir: &Path) -> Result<fs::File, MeshError> {
    use fs2::FileExt;

    let lock_path = dir.join(".peers.lock");
    // Reject a pre-existing symlink at the lock path so the lock can
    // never be taken on an attacker-chosen inode (same TOCTOU defence
    // as the spend-ledger lock).
    match fs::symlink_metadata(&lock_path) {
        Ok(md) if md.file_type().is_symlink() => {
            return Err(MeshError::Io(format!(
                "peer table lock path is a symlink: {}",
                lock_path.display()
            )));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(MeshError::Io(format!("stat {}: {e}", lock_path.display())));
        }
    }

    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| MeshError::Io(format!("open lock {}: {e}", lock_path.display())))?;
    file.lock_exclusive()
        .map_err(|e| MeshError::Io(format!("lock {}: {e}", lock_path.display())))?;
    Ok(file)
}

/// Run `f` while holding the peer-table advisory lock.
///
/// The lock guard is dropped (releasing the `flock`) when `f`
/// returns, including on the error path.
fn with_table_lock<T>(
    dir: &Path,
    f: impl FnOnce() -> Result<T, MeshError>,
) -> Result<T, MeshError> {
    let _guard = acquire_table_lock(dir)?;
    f()
}

/// Build a writer-unique temp path alongside `path`.
///
/// Concurrent writers on the same peer table must never share a temp
/// file. A fixed `<path>.tmp` name lets the second `File::create`
/// truncate the bytes the first writer is still streaming, so one of
/// the two renames publishes a table missing the other's peer — or
/// the write fails outright. Qualification by process id plus a
/// per-process counter makes the name unique both across processes
/// and across successive writes within one process.
///
/// The temp file stays in the same directory as the target so the
/// rename remains a same-filesystem operation, which is what makes it
/// atomic. The leading dot keeps it out of the operator's `ls` of the
/// mesh directory.
fn unique_tmp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let stem = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("peers.toml");
    path.with_file_name(format!(".{stem}.{}.{seq}.tmp", std::process::id()))
}

/// Write the peer table atomically: write to a writer-unique temp
/// file, fsync, rename to final path, set 0700 perms.
fn write_table_atomic(path: &Path, table: &PeerTableFile) -> Result<(), MeshError> {
    let dir = path.parent().ok_or_else(|| {
        MeshError::Io(format!("peer table has no parent dir: {}", path.display()))
    })?;
    ensure_mesh_dir(dir)?;

    let tmp = unique_tmp_path(path);
    let serialised =
        toml::to_string_pretty(table).map_err(|e| MeshError::TomlSerialise(e.to_string()))?;

    {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| MeshError::Io(format!("create {}: {e}", tmp.display())))?;
        f.write_all(serialised.as_bytes())
            .map_err(|e| MeshError::Io(format!("write {}: {e}", tmp.display())))?;
        f.sync_all()
            .map_err(|e| MeshError::Io(format!("fsync {}: {e}", tmp.display())))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        MeshError::Io(format!(
            "rename {} -> {}: {e}",
            tmp.display(),
            path.display()
        ))
    })?;
    let perms = std::fs::Permissions::from_mode(0o700);
    fs::set_permissions(path, perms)
        .map_err(|e| MeshError::Io(format!("set perms on {}: {e}", path.display())))?;
    Ok(())
}

/// The **canonical** form of a peer DID.
///
/// RFC-0873 Rule F11: a table whose key includes a DID stores and looks up
/// the canonical form, so two spellings of one peer are one record. The
/// canonicalization is the substrate's own vocabulary —
/// `octo_ident::did_forms::parse_identity_did` — which re-mints a legacy
/// hex spelling from the key it embeds, returns the canonical and
/// signature forms unchanged (they are byte-indistinguishable), and
/// **refuses** the retired base32 spelling.
///
/// Returns `MeshError::InvalidDidShape` on any failure — the CLI maps
/// this to `OctoCliError::IdentityNotFound` (exit 4) per RFC-0011-f
/// §Error Handling.
pub(crate) fn canonical_peer_did(peer_did: &str) -> Result<String, MeshError> {
    octo_ident::did_forms::parse_identity_did(peer_did)
        .map(|wire| wire.as_str().to_owned())
        .map_err(|e| MeshError::InvalidDidShape(format!("{peer_did}: {e}")))
}

/// Validate an **operator-supplied** peer DID and return the form to
/// store.
///
/// This is the **add** path, and it accepts what RFC-0873's artifact
/// table says the peer table accepts: the canonical form or the
/// signature form — the two are byte-indistinguishable, so a parser
/// cannot tell them apart (Rule F8's exception). The retired legacy hex
/// form is **not** in that set, and is refused here.
///
/// The distinction from [`canonical_peer_did`] is the point: the load
/// path is a **data migration** over rows the substrate wrote, and a
/// migration re-mints a legacy spelling (Rule F4, Rule F11); the add
/// path is an operator typing a DID into a command, and the RFC's
/// accepted-forms column for this artifact does not include the retired
/// form. An operator who typed a retired spelling gets told so, rather
/// than having it silently rewritten into the form the RFC says the
/// table stores.
///
/// The stored value is the canonical form **when the operator gave one**.
/// The signature form is byte-indistinguishable from the canonical form
/// (RFC-0874 TV-0874-11) and this boundary holds only the string, so a
/// signature-form input is stored **as given** — which the RFC's
/// accepted-forms column for this artifact sanctions. The consequence is
/// that two spellings of one peer **can still be two records** here: a
/// peer added under the signature form and the same peer added under the
/// canonical form are two rows.
pub(crate) fn validate_peer_did(peer_did: &str) -> Result<String, MeshError> {
    // The vocabulary, not the codec. `parse_identity_did` accepts the
    // canonical form and the signature form — the two are byte-
    // indistinguishable — and **refuses** the retired base32 spelling.
    //
    // The codec is not used here because it requires a 43 to 44 character
    // payload, while a 32-byte base58btc payload is 42 to 44 characters:
    // a canonical DID whose value's leading byte is zero has a 42
    // character payload and is perfectly canonical. The codec would
    // refuse it, and the operator would be told their canonical DID is
    // an invalid shape.
    //
    // A legacy hex spelling is refused too, and the way to tell is the
    // vocabulary's own behaviour: it **re-mints** that form, so the
    // canonical form it returns differs from the input. The add path
    // refuses rather than silently rewriting, so the difference is the
    // test.
    let wire = octo_ident::did_forms::parse_identity_did(peer_did)
        .map_err(|e| MeshError::InvalidDidShape(format!("{peer_did}: {e}")))?;
    if wire.as_str() != peer_did {
        return Err(MeshError::InvalidDidShape(format!(
            "{peer_did}: the retired legacy hex spelling is not accepted here; give the \
             canonical DID"
        )));
    }
    Ok(wire.as_str().to_owned())
}

/// Add a peer to the operator's local peer table (atomic TOML write).
///
/// Validates the DID wire form + endpoint URI allowlist BEFORE any
/// filesystem write so a rejected call never mutates the table.
/// `peer_did` collision is a silent overwrite (v1.0 — last-writer-wins;
/// per RFC-0011-f §Compatibility the table is locally-scoped).
///
/// # Errors
///
/// Returns [`MeshError::InvalidDidShape`] when `peer_did` is not the
/// canonical RFC-0010 wire form; returns [`MeshError::Io`] /
/// [`MeshError::TomlSerialise`] on filesystem failures.
pub fn add_peer(
    peer_did: &str,
    endpoint: &EndpointUri,
    octo_home: &Path,
    now_unix: i64,
) -> Result<(), MeshError> {
    let canonical_did = validate_peer_did(peer_did)?;

    let path = peer_table_path(octo_home);
    let dir = path.parent().ok_or_else(|| {
        MeshError::Io(format!("peer table has no parent dir: {}", path.display()))
    })?;
    ensure_mesh_dir(dir)?;

    // Hold the advisory lock across the whole read-modify-write so a
    // concurrent writer on the same node home cannot lose this peer's
    // record to a last-writer-wins rename.
    with_table_lock(dir, || {
        let mut table = load_table(&path)?;

        // Upsert: replace existing record by `peer_did`
        // (last-writer-wins for v1.0 — RFC-0011-f §Compatibility
        // "schema_version discipline").
        let new_record = PeerRecord {
            peer_did: canonical_did.clone(),
            endpoint: endpoint.clone(),
            trust_level: TrustLevel::untrusted(),
            last_seen_unix: now_unix,
            capabilities: Vec::new(),
        };
        let mut replaced = false;
        for existing in &mut table.peers {
            if existing.peer_did == canonical_did {
                *existing = new_record.clone();
                replaced = true;
                break;
            }
        }
        if !replaced {
            table.peers.push(new_record);
        }

        write_table_atomic(&path, &table)?;
        Ok(())
    })
}

/// Remove a peer from the operator's local peer table (idempotent).
///
/// Returns `Ok(())` whether or not the peer was present. Does NOT
/// contact the peer — local table mutation only (RFC-0011-f §Subcommand
/// Taxonomy `peer remove`).
///
/// # Errors
///
/// Returns [`MeshError::InvalidDidShape`] when `peer_did` is not the
/// canonical RFC-0010 wire form; returns [`MeshError::Io`] on
/// filesystem failures.
pub fn remove_peer(peer_did: &str, octo_home: &Path, now_unix: i64) -> Result<(), MeshError> {
    validate_peer_did(peer_did)?;

    let path = peer_table_path(octo_home);
    let dir = path.parent().ok_or_else(|| {
        MeshError::Io(format!("peer table has no parent dir: {}", path.display()))
    })?;
    ensure_mesh_dir(dir)?;

    // Same lock discipline as `add_peer`: the read that decides
    // whether anything changed, and the write that publishes the
    // change, must be one critical section.
    with_table_lock(dir, || {
        let mut table = load_table(&path)?;

        let before = table.peers.len();
        table.peers.retain(|p| p.peer_did != peer_did);
        if table.peers.len() != before {
            write_table_atomic(&path, &table)?;
        }
        // `now_unix` reserved for future audit row (RFC-0011-f
        // §Implicit Assumptions Audit). The idempotent no-op path
        // intentionally doesn't write the file when nothing changed.
        let _ = now_unix;
        Ok(())
    })
}

/// List peers matching `filter`.
///
/// Output sorted by `(trust_level ASC, peer_did LEX)` per RFC-0011-f
/// §Test Vectors TV-1. Sorting is stable: equal keys preserve
/// insertion order.
///
/// # Errors
///
/// Returns [`MeshError::Io`] on filesystem read failures.
pub fn list_peers(filter: &PeerFilter, octo_home: &Path) -> Result<Vec<PeerSummary>, MeshError> {
    let path = peer_table_path(octo_home);
    let table = load_table(&path)?;

    let mut summaries: Vec<PeerSummary> = table
        .peers
        .into_iter()
        .map(PeerSummary::from)
        .filter(|p| filter.matches(p))
        .collect();

    summaries.sort_by(|a, b| {
        // TrustLevel ASC: lower UUID byte-lex wins; the canonical UUIDs
        // are monotonic in the lower byte so a lexicographic compare
        // yields Trusted < Verified < Untrusted per RFC-0011-f §Test
        // Vectors TV-1.
        a.trust_level
            .0
            .cmp(&b.trust_level.0)
            .then_with(|| a.peer_did.cmp(&b.peer_did))
    });

    Ok(summaries)
}
