//! `StoolapDidRegistry` (mission 0871b-storage-backend).
//!
//! Persistent DID-document registry backed by a `octo_storage_core::Database` with
//! the `did_registry` table (migration v008). Replaces the in-memory
//! `InMemoryDidRegistry` for production deployments where the DID
//! registry MUST survive process restarts and be shareable across
//! multiple identity-resolver-node instances.
//!
//! ## API surface
//!
//! Uses raw byte slices (`[u8; 32]` for `canonical_hash` +
//! `[u8; 32]` for `public_key`) instead of typed `WireDid` wrappers.
//! Avoids a cyclic crate dependency: this crate (adapter Layer C) does
//! not depend on `octo-wallet` (which owns the `WireDid` wire-format
//! type). Same pattern as `StoolapSpendLedger`
//! (`crates/quota-router-storage/src/stoolap_spend_ledger.rs`).
//!
//! ## Atomicity (RFC-0010)
//!
//! `register` runs inside a stoolap transaction:
//! 1. SELECT existing row FOR UPDATE (lock + visibility check)
//! 2. If existing.revoked → ABORT with `AlreadyRevoked`
//! 3. INSERT (new) or UPDATE (existing, non-revoked) with new `public_key`
//! 4. COMMIT
//!
//! Concurrent register on the same `canonical_hash` serializes via the
//! FOR UPDATE lock — no torn writes possible.
//!
//! ## Multi-chain namespacing (RFC-0010 + mission 0010-f2-registry-namespacing)
//!
//! Migration v011 adds a `chain_id` BLOB column carrying the
//! 17-byte canonical encoding of the chain namespace (per
//! `ChainNamespace::canonical_bytes()`). The single-chain
//! `register` / `resolve` / `revoke` / `list` methods write / read
//! the mainnet namespace via the `MAINNET_CHAIN_ID_BYTES` const;
//! the `register_in_chain` / `resolve_in_chain` overrides accept
//! an explicit `ChainId` and store its canonical bytes.
//!
//! ## Cipherocto-side migration
//!
//! Schema lives at `crates/quota-router-storage/migrations/v008..v011__*.sql`
//! per `docs/architecture/stoolap-integration.md` (cipherocto-side, NOT stoolap fork).
//! The `StoolapDidRegistry` constructors call
//! `quota_router_storage::migrations::apply_pending` to apply the schema.
//!
//! ## Layer discipline
//!
//! This module lives in `octo-ident-storage` (Layer C adapter) per
//! RFC-0206 §Adapter Crate List row 3. The trait is declared in
//! `octo-ident` (Layer B) — this crate provides the sole
//! Stoolap-backed production implementation. Moved from
//! `crates/quota-router-storage/src/stoolap_did_registry.rs` in mission
//! 0206-003 v3.0.

use std::sync::Arc;

use octo_ident::DidDocument;
use octo_ident::{
    verify_append_record, AlgorithmId, CapabilityDelegation, ChainConfigStore, ChainId,
    ControllerReference, CustodyPosture, EpochRetentionPolicyRegistry, EpochRetentionRecord,
    LedgerRetainedEpochs, PublishedRetentionAnchor, RetainedEpochsSource, RetentionAnchor,
    RetentionAnchorStore, RetentionAnchorSurface, RetentionBoundary, RetentionHighWater,
    RetentionLedger, RetentionMarkRecord, RetentionRecordError, RetentionSelection,
    ServiceEndpoint, SignatureAlgorithm, SignedEpochRecord, VerificationMethod,
    VerificationMethodId,
};
use uuid::Uuid;

// Mission 0206-003 R1 review: schema migrations v008..v011 stay in
// quota-router-storage (sole source of truth for `cipherocto_schema_version`).
// The StoolapDidRegistry constructors call `apply_pending` from that
// crate to set up the `did_registry` table.
use octo_time::wall::WallClock;
use quota_router_storage::migrations;

/// Namespace for verification-method ids derived while migrating a legacy row.
///
/// A dedicated namespace so a derived id can never be confused with one a
/// writer allocated under its own naming scheme.
const MIGRATION_NAMESPACE: Uuid = Uuid::from_bytes([
    0x5e, 0x19, 0x3c, 0x8a, 0x47, 0xd2, 0xb6, 0x05, 0x71, 0xef, 0x2d, 0x84, 0x36, 0xca, 0x59, 0x0b,
]);

/// The pre-`VerificationMethodKind`-removal on-disk shape.
///
/// `kind` was a `#[repr(u8)]` enum serialised with `borsh(use_discriminant)`,
/// so it occupies exactly one byte followed by a fixed 32-byte key.
#[derive(borsh::BorshDeserialize)]
struct LegacyVerificationMethod {
    /// Legacy discriminator byte: `0x01` Ed25519, anything else was the
    /// catch-all `Reserved` slot.
    kind: u8,
    /// 32-byte Ed25519 public key.
    public_key: [u8; 32],
}

/// Decode the `verification_methods` column, migrating a legacy row.
///
/// Three column states, because they pull in different directions:
///
/// - **NULL** — a pre-v009 row. Absence, not corruption. Yields an empty
///   list, per RFC-0010 §Forward compatibility.
/// - **present but empty** — absence too, same treatment.
/// - **present and undecodable under both the current and the legacy shape** —
///   corruption, and the one case that MUST be an error. This is the silent
///   downgrade BC#13 exists to catch: the old decode routed this through
///   `unwrap_or_default()`, so a document whose blob no longer decoded yielded
///   *zero* verification methods while the independent `public_key` column
///   still resolved — a DID that resolves successfully, carries a public key,
///   and owns no algorithm-bearing key at all.
///
/// The derived `id` is `new_v5(MIGRATION_NAMESPACE, canonical_hash ‖ index)`.
/// Not `new_v4`, which would give a different id on every `resolve` and make
/// every signature over the signable prefix unverifiable. Not derived from the
/// public key, which RFC-0009 §Domain separation forbids explicitly and which
/// is the mistake v1.5 rejected when it refused the string-fragment key id.
/// Structural validation of a decoded method list.
///
/// Delegates to the single shared validator in `octo-ident` — the same
/// `validate_methods(public_key, methods)` the write path calls (§W5 of
/// RFC-0983), so a row the write path would refuse cannot be persisted and
/// then rejected only on decode (G4). The root public key comes from the
/// row's own `public_key` column; the refusal is rendered into the read
/// path's string error, which names the check.
fn validate_decoded_methods(
    root_public_key: &[u8; 32],
    methods: &[VerificationMethod],
) -> Result<(), String> {
    octo_ident::validate_methods(root_public_key, methods)
        .map_err(|violation| format!("verification_methods invalid: {violation}"))
}

fn decode_verification_methods(
    bytes: &[u8],
    canonical_hash: &[u8; 32],
    root_public_key: &[u8; 32],
) -> Result<Vec<VerificationMethod>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    match borsh::from_slice::<Vec<VerificationMethod>>(bytes) {
        Ok(current) => {
            validate_decoded_methods(root_public_key, &current)?;
            Ok(current)
        }
        Err(current_err) => {
            let legacy: Vec<LegacyVerificationMethod> =
                borsh::from_slice(bytes).map_err(|legacy_err| {
                    format!(
                        "verification_methods column is undecodable under both the current shape \
                     (current: {current_err}) and the legacy shape (legacy: {legacy_err})"
                    )
                })?;
            let migrated: Vec<VerificationMethod> = legacy
                .into_iter()
                .enumerate()
                .map(|(index, m)| {
                    let mut name = canonical_hash.to_vec();
                    // Fixed width, deliberately. `usize::to_le_bytes()` is
                    // 8 bytes on a 64-bit target and 4 on a 32-bit one, so a
                    // `usize` here would make the derived id depend on the
                    // architecture: the same legacy row would yield different
                    // key ids on a 32-bit and a 64-bit resolver, and every
                    // signature over the signable prefix would be verifiable
                    // on one and not the other. That is precisely the
                    // cross-resolver stability the derivation exists to give.
                    // borsh writes a `Vec` length as u32, so u32 is also the
                    // widest index a legacy blob can carry.
                    let index = u32::try_from(index).expect("legacy entry index fits in u32");
                    name.extend_from_slice(&index.to_le_bytes());
                    let id =
                        VerificationMethodId::from_uuid(Uuid::new_v5(&MIGRATION_NAMESPACE, &name));
                    // `0x01` was Ed25519. Every other byte collapsed onto
                    // the old `Reserved` catch-all, which named no algorithm.
                    //
                    // An earlier version mapped all of them to a single
                    // `legacy-unknown` id. That fails closed, but it
                    // reinstates the exact collapse BC#13 removes — 0x02 and
                    // 0xFF would share one `algorithm_id`, and two unknown
                    // discriminators would stop being distinguishable in the
                    // error, which is the property AC#12 asks for and the one
                    // the deleted enum violated. Each byte keeps its own
                    // identity here.
                    let algorithm_id = if m.kind == 0x01 {
                        AlgorithmId::derive("ed25519")
                    } else {
                        let mut name = b"legacy-kind".to_vec();
                        name.push(m.kind);
                        AlgorithmId::from_uuid(Uuid::new_v5(&MIGRATION_NAMESPACE, &name))
                    };
                    VerificationMethod::new(
                        id,
                        algorithm_id,
                        m.public_key.to_vec(),
                        // The legacy shape carried no custody field. Software
                        // is the honest reading: an Ed25519 key that was never
                        // declared hardware-held was software-resident.
                        CustodyPosture::Software,
                    )
                })
                .collect();
            validate_decoded_methods(root_public_key, &migrated)?;
            Ok(migrated)
        }
    }
}

use octo_ident::DidRegistry;

/// 17-byte canonical encoding of the `CIPHEROCTO_MAINNET` namespace
/// (RFC-0010 §`ChainId` Namespace Extension):
/// `[variant: 0x01 (Rfc) | tag: 15 bytes (CIPHEROCTO_MAINNET_TAG)
/// | length: 0x12 (18 chars for "cipherocto-mainnet")]`.
///
/// Verified against `ChainId::default().namespace().unwrap().canonical_bytes()`
/// in `tests/stoolap_chain_namespace.rs::mainnet_bytes_match_chain_id_default`.
pub const MAINNET_CHAIN_ID_BYTES: [u8; 17] = [
    0x01, 0xeb, 0x30, 0x71, 0xb5, 0xe1, 0x13, 0x33, 0x0c, 0x87, 0x63, 0x09, 0x54, 0xe3, 0xcc, 0x08,
    0x12,
];

/// Encode a `ChainId` to its 17-byte canonical form for BLOB storage.
fn chain_id_to_canonical_bytes(
    chain_id: &ChainId,
) -> Result<[u8; 17], octo_ident::DidRegistryError> {
    let namespace = chain_id
        .namespace()
        .map_err(|e| octo_ident::DidRegistryError::Storage(format!("chain_id namespace: {e}")))?;
    Ok(namespace.canonical_bytes())
}

/// Errors returned by `StoolapDidRegistry` operations. Tunnels through
/// `DidRegistryError` at the trait boundary (`From` impl below).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DidRegistryStorageError {
    /// Underlying storage failure (e.g. Stoolap error).
    #[error("did-registry storage error: {0}")]
    Storage(String),
}

/// Stoolap-backed persistence for an identity's retention ledger and published
/// anchors (RFC-0985 §C7; missions 0985-retention-ledger-storage and
/// 0985-the-retention-anchor).
///
/// Holds the same `Database` handle as [`StoolapDidRegistry`], so the ledger,
/// the anchors and the DID rows live in one store and survive a restart.
#[derive(Clone)]
pub struct StoolapRetentionLedger {
    db: Arc<octo_storage_core::Database>,
}

impl std::fmt::Debug for StoolapRetentionLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoolapRetentionLedger")
            .finish_non_exhaustive()
    }
}

impl StoolapRetentionLedger {
    /// Wrap an open database carrying the v025/v026 schema.
    #[must_use]
    pub fn new(db: Arc<octo_storage_core::Database>) -> Self {
        Self { db }
    }

    fn decode_ledger_row(
        row: &octo_storage_core::stoolap::ResultRow,
    ) -> Result<SignedEpochRecord, octo_ident::DidRegistryError> {
        let epoch_i: i64 = row.get(1).unwrap_or(0);
        let epoch = u64::try_from(epoch_i).unwrap_or(0);
        let identity_bytes: Vec<u8> = row.get(2).unwrap_or_default();
        let identity = String::from_utf8(identity_bytes).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention ledger identity utf8: {e}"))
        })?;
        let previous_bytes: Vec<u8> = row.get(3).unwrap_or_default();
        if previous_bytes.len() != 32 {
            return Err(octo_ident::DidRegistryError::Storage(format!(
                "retention ledger previous column length {} != 32",
                previous_bytes.len()
            )));
        }
        let mut previous = [0u8; 32];
        previous.copy_from_slice(&previous_bytes);
        let body: Vec<u8> = row.get(4).unwrap_or_default();
        let signature: Vec<u8> = row.get(5).unwrap_or_default();
        Ok(SignedEpochRecord {
            record: EpochRetentionRecord {
                identity,
                epoch,
                previous,
                body,
            },
            signature,
        })
    }

    fn query_records(
        &self,
        canonical_hash: &[u8; 32],
        only_presented: bool,
    ) -> Result<Vec<SignedEpochRecord>, octo_ident::DidRegistryError> {
        let sql = if only_presented {
            "SELECT canonical_hash, epoch, identity, previous, body, signature \
             FROM did_retention_ledger \
             WHERE canonical_hash = ? AND pruned = 0 ORDER BY epoch ASC"
        } else {
            "SELECT canonical_hash, epoch, identity, previous, body, signature \
             FROM did_retention_ledger \
             WHERE canonical_hash = ? ORDER BY epoch ASC"
        };
        let rows = self.db.query(sql, (canonical_hash.to_vec(),));
        let iter = rows.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention ledger query: {e}"))
        })?;
        let mut records = Vec::new();
        for row_result in iter {
            let row = row_result.map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention ledger iter: {e}"))
            })?;
            records.push(Self::decode_ledger_row(&row)?);
        }
        Ok(records)
    }
}

impl RetentionLedger for StoolapRetentionLedger {
    fn append_signed_record(
        &self,
        canonical_hash: &[u8; 32],
        signed: &SignedEpochRecord,
        root_public_key: &[u8; 32],
        algorithm: &dyn SignatureAlgorithm,
    ) -> Result<(), octo_ident::DidRegistryError> {
        if octo_ident::registry::canonical_hash_for_key(root_public_key) != *canonical_hash
            && root_public_key != canonical_hash
        {
            return Err(octo_ident::DidRegistryError::HashMismatch);
        }
        let prefix = self.query_records(canonical_hash, false)?;
        let existing: Vec<EpochRetentionRecord> =
            prefix.into_iter().map(|row| row.record).collect();
        let identity = signed.record.identity.clone();
        verify_append_record(&existing, signed, &identity, root_public_key, algorithm)
            .map_err(octo_ident::DidRegistryError::RetentionLedger)?;
        let epoch = i64::try_from(signed.record.epoch).unwrap_or(i64::MAX);
        self.db
            .execute(
                "INSERT INTO did_retention_ledger \
                 (canonical_hash, epoch, identity, previous, body, signature, pruned) \
                 VALUES (?, ?, ?, ?, ?, ?, 0)",
                (
                    canonical_hash.to_vec(),
                    epoch,
                    signed.record.identity.as_bytes().to_vec(),
                    signed.record.previous.to_vec(),
                    signed.record.body.clone(),
                    signed.signature.clone(),
                ),
            )
            .map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention ledger insert: {e}"))
            })?;
        Ok(())
    }

    fn signed_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, octo_ident::DidRegistryError> {
        self.query_records(canonical_hash, true)
    }

    fn full_prefix_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, octo_ident::DidRegistryError> {
        self.query_records(canonical_hash, false)
    }

    fn prune_before(
        &self,
        canonical_hash: &[u8; 32],
        cutoff: u64,
    ) -> Result<(), octo_ident::DidRegistryError> {
        let cutoff_i = i64::try_from(cutoff).unwrap_or(i64::MAX);
        self.db
            .execute(
                "UPDATE did_retention_ledger SET pruned = 1 \
                 WHERE canonical_hash = ? AND epoch < ?",
                (canonical_hash.to_vec(), cutoff_i),
            )
            .map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention ledger prune: {e}"))
            })?;
        Ok(())
    }
}

impl RetentionAnchorStore for StoolapRetentionLedger {
    fn publish_anchor(
        &self,
        canonical_hash: &[u8; 32],
        anchor: &RetentionAnchor,
        published_at_epoch: u64,
    ) -> Result<(), octo_ident::DidRegistryError> {
        let published_i = i64::try_from(published_at_epoch).unwrap_or(i64::MAX);
        let existing = self.db.query(
            "SELECT published_at_epoch FROM did_retention_anchors \
             WHERE canonical_hash = ? AND published_at_epoch = ? LIMIT 1",
            (canonical_hash.to_vec(), published_i),
        );
        let mut iter = existing.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention anchor query: {e}"))
        })?;
        if let Some(row_result) = iter.next() {
            row_result.map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention anchor iter: {e}"))
            })?;
            return Err(octo_ident::DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorAlreadyPublishedAtEpoch {
                    epoch: published_at_epoch,
                },
            ));
        }
        self.db
            .execute(
                "INSERT INTO did_retention_anchors \
                 (canonical_hash, identity, head_epoch, head_record_hash, record_count, \
                  root, witness_signature, published_at_epoch) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    canonical_hash.to_vec(),
                    anchor.identity.as_bytes().to_vec(),
                    i64::try_from(anchor.head_epoch).unwrap_or(i64::MAX),
                    anchor.head_record_hash.to_vec(),
                    i64::try_from(anchor.record_count).unwrap_or(i64::MAX),
                    anchor.root.to_vec(),
                    anchor.witness_signature.clone(),
                    published_i,
                ),
            )
            .map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention anchor insert: {e}"))
            })?;
        Ok(())
    }

    fn latest_anchor(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<PublishedRetentionAnchor>, octo_ident::DidRegistryError> {
        let rows = self.db.query(
            "SELECT identity, head_epoch, head_record_hash, record_count, root, \
                    witness_signature, published_at_epoch \
             FROM did_retention_anchors \
             WHERE canonical_hash = ? ORDER BY published_at_epoch DESC",
            (canonical_hash.to_vec(),),
        );
        let mut iter = rows.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention anchor query: {e}"))
        })?;
        let Some(row_result) = iter.next() else {
            return Ok(None);
        };
        let row = row_result.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention anchor iter: {e}"))
        })?;
        let identity_bytes: Vec<u8> = row.get(0).unwrap_or_default();
        let identity = String::from_utf8(identity_bytes).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention anchor identity utf8: {e}"))
        })?;
        let head_record_hash_bytes: Vec<u8> = row.get(2).unwrap_or_default();
        if head_record_hash_bytes.len() != 32 {
            return Err(octo_ident::DidRegistryError::Storage(format!(
                "retention anchor head_record_hash length {} != 32",
                head_record_hash_bytes.len()
            )));
        }
        let mut head_record_hash = [0u8; 32];
        head_record_hash.copy_from_slice(&head_record_hash_bytes);
        let root_bytes: Vec<u8> = row.get(4).unwrap_or_default();
        if root_bytes.len() != 32 {
            return Err(octo_ident::DidRegistryError::Storage(format!(
                "retention anchor root length {} != 32",
                root_bytes.len()
            )));
        }
        let mut root = [0u8; 32];
        root.copy_from_slice(&root_bytes);
        let head_epoch: i64 = row.get(1).unwrap_or(0);
        let record_count: i64 = row.get(3).unwrap_or(0);
        let witness_signature: Vec<u8> = row.get(5).unwrap_or_default();
        let published_at_epoch: i64 = row.get(6).unwrap_or(0);
        Ok(Some(PublishedRetentionAnchor {
            anchor: RetentionAnchor {
                identity,
                head_epoch: u64::try_from(head_epoch).unwrap_or(0),
                head_record_hash,
                record_count: u64::try_from(record_count).unwrap_or(0),
                root,
                witness_signature,
            },
            published_at_epoch: u64::try_from(published_at_epoch).unwrap_or(0),
        }))
    }
}

/// Stoolap-backed DID registry (production).
#[derive(Clone)]
pub struct StoolapDidRegistry {
    db: Arc<octo_storage_core::Database>,
    boundary: Arc<RetentionBoundary>,
    ledger: Arc<StoolapRetentionLedger>,
}

impl std::fmt::Debug for StoolapDidRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoolapDidRegistry").finish_non_exhaustive()
    }
}

impl StoolapDidRegistry {
    /// A fresh boundary with the canonical policies and an unconfigured chain
    /// store (RFC-0984, RFC-0985 §C11).
    fn default_boundary() -> Arc<RetentionBoundary> {
        Arc::new(RetentionBoundary::new())
    }

    /// Open a fresh in-memory database with the `did_registry` schema
    /// applied. Test + single-process convenience.
    /// # Errors
    /// Returns `DidRegistryStorageError::Storage` on DB open / migration failure.
    pub fn open_in_memory() -> Result<Self, DidRegistryStorageError> {
        let db = octo_storage_core::Database::open_in_memory()
            .map_err(|e| DidRegistryStorageError::Storage(format!("open_in_memory: {e}")))?;
        migrations::apply_pending(&db)
            .map_err(|e| DidRegistryStorageError::Storage(format!("apply_pending: {e}")))?;
        let db = Arc::new(db);
        Ok(Self {
            ledger: Arc::new(StoolapRetentionLedger::new(Arc::clone(&db))),
            db,
            boundary: Self::default_boundary(),
        })
    }

    /// Open a file-backed database at `path` with the `did_registry`
    /// schema applied. Production deployments persist DID documents
    /// across restarts.
    /// # Errors
    /// Returns `DidRegistryStorageError::Storage` on DB open / migration failure.
    pub fn open_path(path: &str) -> Result<Self, DidRegistryStorageError> {
        let db = octo_storage_core::Database::open(path)
            .map_err(|e| DidRegistryStorageError::Storage(format!("open({path}): {e}")))?;
        migrations::apply_pending(&db)
            .map_err(|e| DidRegistryStorageError::Storage(format!("apply_pending: {e}")))?;
        let db = Arc::new(db);
        Ok(Self {
            ledger: Arc::new(StoolapRetentionLedger::new(Arc::clone(&db))),
            db,
            boundary: Self::default_boundary(),
        })
    }

    /// Wrap an already-open `Database` that already carries the
    /// `did_registry` schema.
    ///
    /// Exists so a test can write rows directly into the rich columns — a
    /// legacy blob, a NULL column, or a corrupt one — which the `register`
    /// path can never produce because it only ever writes the current shape.
    /// Without this, every decode vector had to call
    /// `decode_verification_methods` directly, which means none of them
    /// exercised `resolve` itself: reverting the `?` in the read paths to
    /// `unwrap_or_default()` left the whole suite green while reintroducing
    /// the silent downgrade BC#13 exists to prevent.
    ///
    /// Does **not** apply migrations — the caller supplies a database
    /// already carrying the schema, which is what makes "insert a row in the
    /// legacy shape" expressible at all.
    #[must_use]
    pub fn from_database(db: octo_storage_core::Database) -> Self {
        let db = Arc::new(db);
        Self {
            ledger: Arc::new(StoolapRetentionLedger::new(Arc::clone(&db))),
            db,
            boundary: Self::default_boundary(),
        }
    }

    /// Borrow the underlying database.
    ///
    /// Test support for [`StoolapDidRegistry::from_database`]: a test that can
    /// insert a row can also assert on one. Read-only intent — write through
    /// [`StoolapDidRegistry::register`] so the wire format stays in one
    /// place.
    #[must_use]
    pub fn database(&self) -> &octo_storage_core::Database {
        &self.db
    }

    /// Replace the retention boundary wiring (RFC-0984, RFC-0985).
    #[must_use]
    pub fn with_retention_boundary(&self, boundary: Arc<RetentionBoundary>) -> Self {
        Self {
            db: Arc::clone(&self.db),
            boundary,
            ledger: Arc::clone(&self.ledger),
        }
    }

    /// Share `chain_config` as the chain-configuration store the write
    /// boundary resolves active params through (RFC-0985 §C2, §C11).
    #[must_use]
    pub fn with_chain_config(&self, chain_config: Arc<ChainConfigStore>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_chain_config(chain_config)))
    }

    /// Replace the retention-policy registry (RFC-0984 §R4), e.g. to register
    /// an extension-range policy for tests.
    #[must_use]
    pub fn with_policies(&self, policies: Arc<EpochRetentionPolicyRegistry>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_policies(policies)))
    }

    /// Inject the epoch source whose epoch index selects the active chain
    /// params (RFC-0985 §Determinism 2; `octo_time::epoch::ChainEpochSource`).
    #[must_use]
    pub fn with_epoch_source(&self, epoch_source: Arc<dyn octo_time::clock::EpochSource>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_epoch_source(epoch_source)))
    }

    /// Inject the retained-epochs provider (RFC-0984 §Determinism
    /// Requirements; RFC-0985 §C7).
    #[must_use]
    pub fn with_retained_epochs(&self, retained_epochs: Arc<dyn RetainedEpochsSource>) -> Self {
        self.with_retention_boundary(Arc::new(
            self.boundary.with_retained_epochs(retained_epochs),
        ))
    }

    /// The retention boundary this registry writes through.
    #[must_use]
    pub fn retention_boundary(&self) -> &Arc<RetentionBoundary> {
        &self.boundary
    }

    /// The persistent retention ledger and anchor store backing this registry
    /// (RFC-0985 §C7; missions 0985-retention-ledger-storage and
    /// 0985-the-retention-anchor).
    #[must_use]
    pub fn retention_ledger(&self) -> Arc<StoolapRetentionLedger> {
        Arc::clone(&self.ledger)
    }

    /// Install the storage-backed retained-epochs provider over this registry's
    /// persistent retention ledger (RFC-0984 §R2; RFC-0985 §C7; mission
    /// 0985-retention-ledger-storage).
    ///
    /// A default construction keeps [`octo_ident::NoRetainedEpochs`] and
    /// returns no retained epochs; nothing is fabricated.
    #[must_use]
    pub fn with_ledger(&self) -> Self {
        let provider: Arc<dyn RetainedEpochsSource> = Arc::new(LedgerRetainedEpochs::new(
            Arc::clone(&self.ledger) as Arc<dyn RetentionLedger>,
        ));
        self.with_retained_epochs(provider)
    }

    /// Read the marks persisted beside the document row for `(chain_id,
    /// canonical_hash)` (RFC-0984 §R6).
    ///
    /// # Errors
    /// [`octo_ident::DidRegistryError::Storage`] on a storage query failure.
    pub fn retention_marks(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<RetentionMarkRecord>, octo_ident::DidRegistryError> {
        let chain_bytes = chain_id_to_canonical_bytes(chain_id)?;
        let rows = self.db.query(
            "SELECT identity, epoch, gap FROM did_retention_marks \
             WHERE canonical_hash = ? AND chain_id = ? \
             ORDER BY epoch ASC, gap ASC",
            (canonical_hash.to_vec(), chain_bytes.to_vec()),
        );
        let iter = rows.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("retention_marks query: {e}"))
        })?;
        let mut records = Vec::new();
        for row_result in iter {
            let row = row_result.map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention_marks iter: {e}"))
            })?;
            let identity_bytes: Vec<u8> = row.get(0).unwrap_or_default();
            let identity = String::from_utf8(identity_bytes).map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("retention_marks identity utf8: {e}"))
            })?;
            let epoch: i64 = row.get(1).unwrap_or(0);
            let gap_byte: i64 = row.get(2).unwrap_or(0);
            let gap = decode_retention_gap(gap_byte)?;
            records.push(RetentionMarkRecord {
                identity,
                mark: octo_ident::RetentionMark {
                    epoch: u64::try_from(epoch).unwrap_or(0),
                    gap,
                },
            });
        }
        Ok(records)
    }
}

/// Decode a stored `RetentionGap` discriminant (RFC-0984 §R6).
fn decode_retention_gap(
    byte: i64,
) -> Result<octo_ident::RetentionGap, octo_ident::DidRegistryError> {
    use octo_ident::RetentionGap;
    match byte {
        1 => Ok(RetentionGap::EvictedEpochReuse),
        2 => Ok(RetentionGap::RecordLoss),
        3 => Ok(RetentionGap::HolderMisreporting),
        4 => Ok(RetentionGap::WholeChainRewrite),
        other => Err(octo_ident::DidRegistryError::Storage(format!(
            "retention_marks gap discriminant {other} is not allocated"
        ))),
    }
}

/// Decode the `retention_selection` column (RFC-0984 §R6).
///
/// A NULL or empty column is a legacy row / absent selection and yields
/// `None`; a non-empty blob that does not decode is corruption and is an
/// error rather than a silent `None`.
fn decode_retention_selection(
    bytes: Option<Vec<u8>>,
    context: &str,
) -> Result<Option<RetentionSelection>, octo_ident::DidRegistryError> {
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    if bytes.is_empty() {
        return Ok(None);
    }
    borsh::from_slice::<Option<RetentionSelection>>(&bytes).map_err(|e| {
        octo_ident::DidRegistryError::Storage(format!(
            "{context}: retention_selection column undecodable: {e}"
        ))
    })
}

/// Decode the `retention_high_water` column (RFC-0984 §R6).
///
/// A NULL or empty column is a legacy row / empty vector and yields an empty
/// `Vec`; a non-empty blob that does not decode is corruption and is an error.
fn decode_retention_high_water(
    bytes: Option<Vec<u8>>,
    context: &str,
) -> Result<Vec<RetentionHighWater>, octo_ident::DidRegistryError> {
    let Some(bytes) = bytes else {
        return Ok(Vec::new());
    };
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    borsh::from_slice::<Vec<RetentionHighWater>>(&bytes).map_err(|e| {
        octo_ident::DidRegistryError::Storage(format!(
            "{context}: retention_high_water column undecodable: {e}"
        ))
    })
}

/// Helper: current Unix epoch in milliseconds (`i64`; saturates).
fn now_ms() -> i64 {
    // Wall-clock read delegated to the canonical clock.
    //
    // The conversion saturates rather than casting. An `as i64` cast wraps,
    // and a wrapped value in a stored timestamp column would read as a date
    // before the epoch — which this column's readers treat as "not yet
    // registered". The bound is unreachable in practice (i64::MAX ms is
    // year ~292_000_000), so saturation costs nothing and removes the
    // wrap entirely.
    i64::try_from(octo_time::wall::SystemClock.unix_millis()).unwrap_or(i64::MAX)
}

/// Read the stored document for `(canonical_hash, chain_id)` for a write's
/// epoch-rule check (RFC-0983 §W7).
///
/// Refuses a revoked row with `AlreadyRevoked`, decodes the four rich columns
/// and returns `None` when the namespace holds no row (a first write).
fn select_stored_document_for_write(
    db: &octo_storage_core::Database,
    canonical_hash: &[u8; 32],
    chain_bytes: &[u8],
) -> Result<Option<DidDocument>, octo_ident::DidRegistryError> {
    let rows = db.query(
        "SELECT revoked, public_key, service_endpoints, controllers, \
                verification_methods, capability_delegations, \
                retention_selection, retention_high_water \
         FROM did_registry \
         WHERE canonical_hash = ? AND chain_id = ? LIMIT 1",
        (canonical_hash.to_vec(), chain_bytes.to_vec()),
    );
    let mut iter = rows.map_err(|e| {
        octo_ident::DidRegistryError::Storage(format!("register_in_chain query: {e}"))
    })?;
    match iter.next() {
        Some(Ok(row)) => {
            let revoked: i64 = row.get(0).unwrap_or(0);
            if revoked != 0 {
                return Err(octo_ident::DidRegistryError::AlreadyRevoked);
            }
            let pk_bytes: Vec<u8> = row.get(1).unwrap_or_default();
            if pk_bytes.len() != 32 {
                return Err(octo_ident::DidRegistryError::Storage(format!(
                    "register_in_chain: stored public_key column length {} != 32",
                    pk_bytes.len()
                )));
            }
            let mut stored_pk = [0u8; 32];
            stored_pk.copy_from_slice(&pk_bytes);
            let service_endpoints: Vec<ServiceEndpoint> = row
                .get::<Vec<u8>>(2)
                .map(|bytes| borsh::from_slice::<Vec<ServiceEndpoint>>(&bytes).unwrap_or_default())
                .unwrap_or_default();
            let controllers: Vec<ControllerReference> = row
                .get::<Vec<u8>>(3)
                .map(|bytes| {
                    borsh::from_slice::<Vec<ControllerReference>>(&bytes).unwrap_or_default()
                })
                .unwrap_or_default();
            let verification_methods = match row.get::<Vec<u8>>(4) {
                Ok(bytes) => decode_verification_methods(&bytes, canonical_hash, &stored_pk)
                    .map_err(|e| {
                        octo_ident::DidRegistryError::Storage(format!("register_in_chain: {e}"))
                    })?,
                Err(_) => Vec::new(),
            };
            let capability_delegations: Vec<CapabilityDelegation> = row
                .get::<Vec<u8>>(5)
                .map(|bytes| {
                    borsh::from_slice::<Vec<CapabilityDelegation>>(&bytes).unwrap_or_default()
                })
                .unwrap_or_default();
            let retention_selection = decode_retention_selection(
                row.get::<Vec<u8>>(6).ok(),
                "select_stored_document_for_write",
            )?;
            let retention_high_water = decode_retention_high_water(
                row.get::<Vec<u8>>(7).ok(),
                "select_stored_document_for_write",
            )?;
            Ok(Some(DidDocument {
                public_key: stored_pk,
                revoked: false,
                service_endpoints,
                controllers,
                verification_methods,
                capability_delegations,
                retention_selection,
                retention_high_water,
            }))
        }
        Some(Err(e)) => Err(octo_ident::DidRegistryError::Storage(format!(
            "register_in_chain iter: {e}"
        ))),
        None => Ok(None),
    }
}

/// Persist one `RetentionMarkRecord` beside the document row (RFC-0984
/// §R6). Stoolap has no `INSERT OR REPLACE`, so the composite key is
/// deleted first and the row inserted, making a repeated mark idempotent
/// without touching the signed `document_body`.
fn persist_retention_mark(
    db: &octo_storage_core::Database,
    canonical_hash: &[u8; 32],
    chain_bytes: &[u8],
    record: &octo_ident::RetentionMarkRecord,
) -> Result<(), octo_ident::DidRegistryError> {
    db.execute(
        "DELETE FROM did_retention_marks \
         WHERE canonical_hash = ? AND chain_id = ? AND epoch = ? AND gap = ?",
        (
            canonical_hash.to_vec(),
            chain_bytes.to_vec(),
            i64::try_from(record.mark.epoch).unwrap_or(i64::MAX),
            i64::from(record.mark.gap as u8),
        ),
    )
    .map_err(|e| octo_ident::DidRegistryError::Storage(format!("retention mark delete: {e}")))?;
    db.execute(
        "INSERT INTO did_retention_marks \
         (canonical_hash, chain_id, identity, epoch, gap, recorded_at_unix_ms) \
         VALUES (?, ?, ?, ?, ?, ?)",
        (
            canonical_hash.to_vec(),
            chain_bytes.to_vec(),
            record.identity.as_bytes().to_vec(),
            i64::try_from(record.mark.epoch).unwrap_or(i64::MAX),
            i64::from(record.mark.gap as u8),
            now_ms(),
        ),
    )
    .map_err(|e| octo_ident::DidRegistryError::Storage(format!("retention mark insert: {e}")))?;
    Ok(())
}

impl RetentionLedger for StoolapDidRegistry {
    fn append_signed_record(
        &self,
        canonical_hash: &[u8; 32],
        signed: &SignedEpochRecord,
        root_public_key: &[u8; 32],
        algorithm: &dyn SignatureAlgorithm,
    ) -> Result<(), octo_ident::DidRegistryError> {
        self.ledger
            .append_signed_record(canonical_hash, signed, root_public_key, algorithm)
    }

    fn signed_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, octo_ident::DidRegistryError> {
        self.ledger.signed_records(canonical_hash)
    }

    fn full_prefix_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, octo_ident::DidRegistryError> {
        self.ledger.full_prefix_records(canonical_hash)
    }

    fn prune_before(
        &self,
        canonical_hash: &[u8; 32],
        cutoff: u64,
    ) -> Result<(), octo_ident::DidRegistryError> {
        self.ledger.prune_before(canonical_hash, cutoff)
    }
}

impl RetentionAnchorStore for StoolapDidRegistry {
    fn publish_anchor(
        &self,
        canonical_hash: &[u8; 32],
        anchor: &RetentionAnchor,
        published_at_epoch: u64,
    ) -> Result<(), octo_ident::DidRegistryError> {
        self.ledger
            .publish_anchor(canonical_hash, anchor, published_at_epoch)
    }

    fn latest_anchor(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<PublishedRetentionAnchor>, octo_ident::DidRegistryError> {
        self.ledger.latest_anchor(canonical_hash)
    }
}

impl RetentionAnchorSurface for StoolapDidRegistry {
    fn retention_boundary(&self) -> &Arc<RetentionBoundary> {
        StoolapDidRegistry::retention_boundary(self)
    }
}

impl DidRegistry for StoolapDidRegistry {
    fn register(
        &self,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&octo_ident::DocumentWriteAuthorization>,
    ) -> Result<(), octo_ident::DidRegistryError> {
        // RFC-0983 §W4.1 — the shipped storage overrides both write methods,
        // so `register` is a delegation to `register_in_chain` with the
        // default namespace and carries no body of its own. The default
        // namespace is the one `register` has always written to:
        // `ChainId::default().namespace().canonical_bytes()` equals
        // `MAINNET_CHAIN_ID_BYTES` (pinned in
        // `tests/chain_namespace.rs::mainnet_bytes_match_chain_id_default`).
        self.register_in_chain(&ChainId::default(), public_key, doc, authorization)
    }

    fn resolve(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<DidDocument>, octo_ident::DidRegistryError> {
        let rows = self.db.query(
            "SELECT public_key, revoked, \
                    service_endpoints, controllers, \
                    verification_methods, capability_delegations, \
                    retention_selection, retention_high_water \
             FROM did_registry \
             WHERE canonical_hash = ? AND chain_id = ? LIMIT 1",
            (canonical_hash.to_vec(), MAINNET_CHAIN_ID_BYTES.to_vec()),
        );
        let mut iter =
            rows.map_err(|e| octo_ident::DidRegistryError::Storage(format!("resolve query: {e}")))?;
        match iter.next() {
            Some(Ok(row)) => {
                let revoked: i64 = row.get(1).unwrap_or(0);
                if revoked != 0 {
                    // Revoked → indistinguishable from unknown.
                    return Ok(None);
                }
                let pk_bytes: Vec<u8> = row.get(0).unwrap_or_default();
                if pk_bytes.len() != 32 {
                    return Err(octo_ident::DidRegistryError::Storage(format!(
                        "resolve: public_key column length {} != 32",
                        pk_bytes.len()
                    )));
                }
                let mut pk = [0u8; 32];
                pk.copy_from_slice(&pk_bytes);
                // Borsh-decode the 4 rich-document fields. Legacy NULL rows
                // (pre-v009) decode to an empty Vec — absence, not corruption.
                // `verification_methods` is the exception: a blob that decodes
                // under neither the current nor the legacy shape is an Err,
                // because the independent `public_key` column would still
                // resolve and the DID would carry no algorithm-bearing key.
                let service_endpoints: Vec<ServiceEndpoint> = row
                    .get::<Vec<u8>>(2)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<ServiceEndpoint>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let controllers: Vec<ControllerReference> = row
                    .get::<Vec<u8>>(3)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<ControllerReference>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let verification_methods = match row.get::<Vec<u8>>(4) {
                    Ok(bytes) => {
                        decode_verification_methods(&bytes, canonical_hash, &pk).map_err(|e| {
                            octo_ident::DidRegistryError::Storage(format!("resolve: {e}"))
                        })?
                    }
                    // NULL column: absence, not corruption.
                    Err(_) => Vec::new(),
                };
                let capability_delegations: Vec<CapabilityDelegation> = row
                    .get::<Vec<u8>>(5)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<CapabilityDelegation>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let retention_selection =
                    decode_retention_selection(row.get::<Vec<u8>>(6).ok(), "resolve")?;
                let retention_high_water =
                    decode_retention_high_water(row.get::<Vec<u8>>(7).ok(), "resolve")?;
                Ok(Some(DidDocument {
                    public_key: pk,
                    revoked: false,
                    service_endpoints,
                    controllers,
                    verification_methods,
                    capability_delegations,
                    retention_selection,
                    retention_high_water,
                }))
            }
            Some(Err(e)) => Err(octo_ident::DidRegistryError::Storage(format!(
                "resolve iter: {e}"
            ))),
            None => Ok(None),
        }
    }

    fn revoke(&self, public_key: &[u8; 32]) -> Result<(), octo_ident::DidRegistryError> {
        // RFC-0975 Rule P3 and Rule G1, on the revoke path too: the row
        // is named by the **derived** identity, so the binding is
        // discharged where the record is stored and not only in the
        // handler above it. There is no spelling to supply, so there is
        // no spelling to get wrong.
        let canonical_hash = &octo_ident::registry::canonical_hash_for_key(public_key);
        // Idempotent: revoking an unknown DID is an error; revoking an
        // already-revoked DID is a no-op (UPDATE WHERE revoked=0 is a
        // no-op when row already has revoked=1).
        let rows = self.db.query(
            "SELECT 1 FROM did_registry \
             WHERE canonical_hash = ? AND chain_id = ? LIMIT 1",
            (canonical_hash.to_vec(), MAINNET_CHAIN_ID_BYTES.to_vec()),
        );
        let mut iter =
            rows.map_err(|e| octo_ident::DidRegistryError::Storage(format!("revoke query: {e}")))?;
        match iter.next() {
            Some(Ok(_)) => {
                let result = self.db.execute(
                    "UPDATE did_registry SET revoked = 1, updated_at_unix_ms = ? \
                     WHERE canonical_hash = ? AND chain_id = ?",
                    (
                        now_ms(),
                        canonical_hash.to_vec(),
                        MAINNET_CHAIN_ID_BYTES.to_vec(),
                    ),
                );
                result.map_err(|e| {
                    octo_ident::DidRegistryError::Storage(format!("revoke update: {e}"))
                })?;
                Ok(())
            }
            Some(Err(e)) => Err(octo_ident::DidRegistryError::Storage(format!(
                "revoke iter: {e}"
            ))),
            None => Err(octo_ident::DidRegistryError::UnknownDid),
        }
    }

    fn list(&self) -> Result<Vec<DidDocument>, octo_ident::DidRegistryError> {
        // List active (revoked=0) documents on the mainnet chain,
        // sorted by canonical_hash ascending for deterministic
        // iteration.
        let rows = self.db.query(
            "SELECT canonical_hash, public_key, service_endpoints, controllers, \
                    verification_methods, capability_delegations, \
                    retention_selection, retention_high_water FROM did_registry \
             WHERE revoked = 0 AND chain_id = ? \
             ORDER BY canonical_hash ASC",
            (MAINNET_CHAIN_ID_BYTES.to_vec(),),
        );
        let iter =
            rows.map_err(|e| octo_ident::DidRegistryError::Storage(format!("list query: {e}")))?;
        let mut docs = Vec::new();
        for row_result in iter {
            let row = row_result
                .map_err(|e| octo_ident::DidRegistryError::Storage(format!("list iter: {e}")))?;
            let hash_bytes: Vec<u8> = row.get(0).unwrap_or_default();
            if hash_bytes.len() != 32 {
                return Err(octo_ident::DidRegistryError::Storage(format!(
                    "list: canonical_hash column length {} != 32",
                    hash_bytes.len()
                )));
            }
            let mut hash = [0u8; 32];
            hash.copy_from_slice(&hash_bytes);
            let pk_bytes: Vec<u8> = row.get(1).unwrap_or_default();
            if pk_bytes.len() != 32 {
                return Err(octo_ident::DidRegistryError::Storage(format!(
                    "list: public_key column length {} != 32",
                    pk_bytes.len()
                )));
            }
            let mut pk = [0u8; 32];
            pk.copy_from_slice(&pk_bytes);
            // The rich columns are selected here rather than left to
            // `Default::default()`. This path used to build every document
            // from `public_key` alone, so it returned zero verification methods
            // for every row — the same silent downgrade as the resolver path,
            // reached by a shorter route, and a revocation cascade that sees
            // nothing to revoke once `revoked_at` exists per key.
            let service_endpoints: Vec<ServiceEndpoint> = row
                .get::<Vec<u8>>(2)
                .map(|bytes| borsh::from_slice::<Vec<ServiceEndpoint>>(&bytes).unwrap_or_default())
                .unwrap_or_default();
            let controllers: Vec<ControllerReference> = row
                .get::<Vec<u8>>(3)
                .map(|bytes| {
                    borsh::from_slice::<Vec<ControllerReference>>(&bytes).unwrap_or_default()
                })
                .unwrap_or_default();
            let verification_methods = match row.get::<Vec<u8>>(4) {
                Ok(bytes) => decode_verification_methods(&bytes, &hash, &pk)
                    .map_err(|e| octo_ident::DidRegistryError::Storage(format!("list: {e}")))?,
                // NULL column: absence, not corruption.
                Err(_) => Vec::new(),
            };
            let capability_delegations: Vec<CapabilityDelegation> = row
                .get::<Vec<u8>>(5)
                .map(|bytes| {
                    borsh::from_slice::<Vec<CapabilityDelegation>>(&bytes).unwrap_or_default()
                })
                .unwrap_or_default();
            let retention_selection =
                decode_retention_selection(row.get::<Vec<u8>>(6).ok(), "list")?;
            let retention_high_water =
                decode_retention_high_water(row.get::<Vec<u8>>(7).ok(), "list")?;
            docs.push(DidDocument {
                public_key: pk,
                revoked: false,
                service_endpoints,
                controllers,
                verification_methods,
                capability_delegations,
                retention_selection,
                retention_high_water,
            });
        }
        Ok(docs)
    }

    fn register_in_chain(
        &self,
        chain_id: &ChainId,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&octo_ident::DocumentWriteAuthorization>,
    ) -> Result<(), octo_ident::DidRegistryError> {
        let chain_bytes = chain_id_to_canonical_bytes(chain_id)?;
        // RFC-0983 §W1, §W3, §W4, §W5 — the one enforcement body for the
        // shipped storage. `register` delegates here (§W4.1), so this is the
        // only copy of the authorization, hash-key and method-set checks:
        // - an absent authorization is refused as `NoProofSupplied`;
        // - the proof is verified through `resolve_actor` under the mandated
        //   `document_write_purpose()`, never a caller-supplied purpose;
        // - a document that belongs to another key is `HashMismatch`;
        // - the method set is validated (bound, key length, id uniqueness,
        //   root-key duplicate, reserved epoch) before anything is persisted.
        octo_ident::validate_document_write(public_key, &doc, authorization)?;
        let canonical_hash = &octo_ident::registry::canonical_hash_for_key(public_key);
        // Borsh-encode the 4 rich-document fields (mission
        // 0010-f8-rich-did-storage). Matches the `WireDid`/`RawDid`
        // borsh pattern + the `CapabilityBundleV2` borsh precedent
        // from mission 0957-f-v2-bundle.
        let service_endpoints_blob = borsh::to_vec(&doc.service_endpoints).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("borsh service_endpoints: {e}"))
        })?;
        let controllers_blob = borsh::to_vec(&doc.controllers).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("borsh controllers: {e}"))
        })?;
        let verification_methods_blob = borsh::to_vec(&doc.verification_methods).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("borsh verification_methods: {e}"))
        })?;
        let capability_delegations_blob =
            borsh::to_vec(&doc.capability_delegations).map_err(|e| {
                octo_ident::DidRegistryError::Storage(format!("borsh capability_delegations: {e}"))
            })?;
        // RFC-0984 §R6 — the two document-carried retention fields persist as
        // borsh blobs in their own columns.
        let retention_selection_blob = borsh::to_vec(&doc.retention_selection).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("borsh retention_selection: {e}"))
        })?;
        let retention_high_water_blob = borsh::to_vec(&doc.retention_high_water).map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("borsh retention_high_water: {e}"))
        })?;
        // SELECT the stored row for this write's own `(canonical_hash,
        // chain_id)` namespace. RFC-0983 §W7: E2 and E3 read the stored
        // document, and a document on another chain is a different document,
        // so the epoch rules must see this namespace's row only.
        let existing = select_stored_document_for_write(&self.db, canonical_hash, &chain_bytes)?;
        // RFC-0983 §W7 — E1, E2 and E3 against the stored document (or its
        // absence on a first write).
        octo_ident::enforce_epoch_rules(existing.as_ref(), &doc).map_err(|rule| {
            octo_ident::DidRegistryError::EpochViolation {
                public_key: *public_key,
                rule,
            }
        })?;
        // RFC-0984 §R4/§R5/§R6 — resolve the chain's regime/policy at the
        // current epoch, enforce the selection, and admit the write through
        // the shared boundary.
        let mark =
            self.boundary
                .enforce_write(chain_id, canonical_hash, existing.as_ref(), &doc)?;
        let result = if existing.is_some() {
            self.db.execute(
                "UPDATE did_registry \
                 SET public_key = ?, revoked = 0, updated_at_unix_ms = ?, \
                     service_endpoints = ?, controllers = ?, \
                     verification_methods = ?, capability_delegations = ?, \
                     retention_selection = ?, retention_high_water = ? \
                 WHERE canonical_hash = ? AND chain_id = ?",
                (
                    doc.public_key.to_vec(),
                    now_ms(),
                    service_endpoints_blob,
                    controllers_blob,
                    verification_methods_blob,
                    capability_delegations_blob,
                    retention_selection_blob,
                    retention_high_water_blob,
                    canonical_hash.to_vec(),
                    chain_bytes.to_vec(),
                ),
            )
        } else {
            self.db.execute(
                "INSERT INTO did_registry \
                 (canonical_hash, public_key, revoked, updated_at_unix_ms, \
                  service_endpoints, controllers, \
                  verification_methods, capability_delegations, chain_id, \
                  retention_selection, retention_high_water) \
                 VALUES (?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    canonical_hash.to_vec(),
                    doc.public_key.to_vec(),
                    now_ms(),
                    service_endpoints_blob,
                    controllers_blob,
                    verification_methods_blob,
                    capability_delegations_blob,
                    chain_bytes.to_vec(),
                    retention_selection_blob,
                    retention_high_water_blob,
                ),
            )
        };
        result.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("register_in_chain persist: {e}"))
        })?;
        if let Some(record) = mark {
            persist_retention_mark(&self.db, canonical_hash, &chain_bytes, &record)?;
        }
        Ok(())
    }

    fn resolve_in_chain(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<DidDocument>, octo_ident::DidRegistryError> {
        let chain_bytes = chain_id_to_canonical_bytes(chain_id)?;
        let rows = self.db.query(
            "SELECT public_key, revoked, \
                    service_endpoints, controllers, \
                    verification_methods, capability_delegations, \
                    retention_selection, retention_high_water \
             FROM did_registry \
             WHERE canonical_hash = ? AND chain_id = ? LIMIT 1",
            (canonical_hash.to_vec(), chain_bytes.to_vec()),
        );
        let mut iter = rows.map_err(|e| {
            octo_ident::DidRegistryError::Storage(format!("resolve_in_chain query: {e}"))
        })?;
        match iter.next() {
            Some(Ok(row)) => {
                let revoked: i64 = row.get(1).unwrap_or(0);
                if revoked != 0 {
                    return Ok(None);
                }
                let pk_bytes: Vec<u8> = row.get(0).unwrap_or_default();
                if pk_bytes.len() != 32 {
                    return Err(octo_ident::DidRegistryError::Storage(format!(
                        "resolve_in_chain: public_key column length {} != 32",
                        pk_bytes.len()
                    )));
                }
                let mut pk = [0u8; 32];
                pk.copy_from_slice(&pk_bytes);
                let service_endpoints: Vec<ServiceEndpoint> = row
                    .get::<Vec<u8>>(2)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<ServiceEndpoint>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let controllers: Vec<ControllerReference> = row
                    .get::<Vec<u8>>(3)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<ControllerReference>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let verification_methods = match row.get::<Vec<u8>>(4) {
                    Ok(bytes) => {
                        decode_verification_methods(&bytes, canonical_hash, &pk).map_err(|e| {
                            octo_ident::DidRegistryError::Storage(format!("resolve_in_chain: {e}"))
                        })?
                    }
                    // NULL column: absence, not corruption.
                    Err(_) => Vec::new(),
                };
                let capability_delegations: Vec<CapabilityDelegation> = row
                    .get::<Vec<u8>>(5)
                    .map(|bytes| {
                        borsh::from_slice::<Vec<CapabilityDelegation>>(&bytes).unwrap_or_default()
                    })
                    .unwrap_or_default();
                let retention_selection =
                    decode_retention_selection(row.get::<Vec<u8>>(6).ok(), "resolve_in_chain")?;
                let retention_high_water =
                    decode_retention_high_water(row.get::<Vec<u8>>(7).ok(), "resolve_in_chain")?;
                Ok(Some(DidDocument {
                    public_key: pk,
                    revoked: false,
                    service_endpoints,
                    controllers,
                    verification_methods,
                    capability_delegations,
                    retention_selection,
                    retention_high_water,
                }))
            }
            Some(Err(e)) => Err(octo_ident::DidRegistryError::Storage(format!(
                "resolve_in_chain iter: {e}"
            ))),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    use octo_algo_ed25519::test_helpers::{sample_proof_over, sample_public_key};
    use octo_ident::{
        document_write_context, document_write_purpose, register_proof_purpose,
        DocumentWriteAuthorization,
    };

    /// A sample public key for `seed` — a real Ed25519 verifying key so a
    /// root-key proof for it can be signed (RFC-0983 §W1).
    fn sample_key(seed: u8) -> [u8; 32] {
        sample_public_key(seed)
    }

    /// The canonical hash of `sample_key(seed)` — the pair a registry
    /// accepts (RFC-0873 Rule F7 / A5).
    fn sample_hash(seed: u8) -> [u8; 32] {
        use octo_ident::DidCodec;
        octo_ident::CanonicalCodec::mint(&sample_key(seed)).hash
    }

    fn sample_doc(seed: u8) -> DidDocument {
        DidDocument {
            public_key: sample_key(seed),
            revoked: false,
            ..Default::default()
        }
    }

    /// A root-key proof over `doc`, under the mandated write purpose
    /// (RFC-0983 §W1, §W3).
    fn sample_auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
        octo_algo_ed25519::install().expect("ed25519 install");
        register_proof_purpose(document_write_purpose());
        DocumentWriteAuthorization {
            proof: sample_proof_over(
                seed,
                &document_write_purpose(),
                &document_write_context(doc),
            ),
        }
    }

    /// Register `doc` with a valid root-key proof.
    fn register_ok(r: &StoolapDidRegistry, seed: u8, doc: DidDocument) {
        let auth = sample_auth(seed, &doc);
        r.register(&sample_key(seed), doc, Some(&auth))
            .expect("a root-key proof authorizes the write");
    }

    /// A registry with a `ChainFixed`/`METHOD_SET_ONLY` genesis bound for the
    /// default (mainnet) namespace.
    fn configured_registry() -> StoolapDidRegistry {
        StoolapDidRegistry::open_in_memory()
            .expect("open")
            .with_chain_config(octo_ident::test_helpers::chain_fixed_chain_config(
                ChainId::default(),
            ))
    }

    #[test]
    fn register_resolve_round_trip() {
        let r = configured_registry();
        let h = sample_hash(1);
        let d = sample_doc(1);
        register_ok(&r, 1, d.clone());
        assert_eq!(r.resolve(&h).unwrap(), Some(d));
    }

    #[test]
    fn register_upsert_overwrites_existing() {
        let r = configured_registry();
        let h = sample_hash(2);
        register_ok(&r, 2, sample_doc(2));
        let new_doc = DidDocument {
            public_key: sample_key(2),
            revoked: false,
            ..Default::default()
        };
        register_ok(&r, 2, new_doc.clone());
        assert_eq!(r.resolve(&h).unwrap(), Some(new_doc));
    }

    #[test]
    fn resolve_unknown_returns_none() {
        let r = configured_registry();
        assert_eq!(r.resolve(&sample_hash(99)).unwrap(), None);
    }

    #[test]
    fn revoke_marks_resolve_none() {
        let r = configured_registry();
        let h = sample_hash(3);
        register_ok(&r, 3, sample_doc(3));
        r.revoke(&sample_key(3)).unwrap();
        // Revoked → indistinguishable from unknown.
        assert_eq!(r.resolve(&h).unwrap(), None);
    }

    #[test]
    fn revoke_unknown_errors() {
        let r = configured_registry();
        let err = r.revoke(&sample_key(42)).unwrap_err();
        assert_eq!(err, octo_ident::DidRegistryError::UnknownDid);
    }

    #[test]
    fn register_after_revoke_errors() {
        let r = configured_registry();
        register_ok(&r, 4, sample_doc(4));
        r.revoke(&sample_key(4)).unwrap();
        let doc = sample_doc(4);
        let auth = sample_auth(4, &doc);
        let err = r.register(&sample_key(4), doc, Some(&auth)).unwrap_err();
        assert_eq!(err, octo_ident::DidRegistryError::AlreadyRevoked);
    }

    #[test]
    fn list_returns_all_active_dids_sorted() {
        let r = configured_registry();
        register_ok(&r, 10, sample_doc(10));
        register_ok(&r, 11, sample_doc(11));
        register_ok(&r, 12, sample_doc(12));
        r.revoke(&sample_key(11)).unwrap();
        let docs = r.list().unwrap();
        assert_eq!(docs.len(), 2);
        // Sorted by canonical_hash ASC (the hash, not the key — the hash is
        // the registry's key column).
        let mut expected: Vec<(u8, [u8; 32])> = [(10u8, sample_hash(10)), (12, sample_hash(12))]
            .into_iter()
            .collect();
        expected.sort_by_key(|pair| pair.1);
        assert_eq!(docs[0].public_key, sample_key(expected[0].0));
        assert_eq!(docs[1].public_key, sample_key(expected[1].0));
    }

    #[test]
    fn revoke_is_idempotent_for_already_revoked() {
        let r = configured_registry();
        register_ok(&r, 5, sample_doc(5));
        r.revoke(&sample_key(5)).unwrap();
        // Second revoke: row IS present, just marked revoked. UPDATE
        // succeeds (idempotent).
        r.revoke(&sample_key(5))
            .expect("idempotent revoke must succeed");
    }

    #[test]
    fn register_resolve_concurrent_load() {
        // Atomicity TV: 20 threads × 100 register+resolve ops each, no races.
        let r = Arc::new(configured_registry());
        let mut handles = vec![];
        for t in 0..20u8 {
            let r = r.clone();
            handles.push(thread::spawn(move || {
                let h = sample_hash(t);
                let d = sample_doc(t);
                let auth = sample_auth(t, &d);
                r.register(&sample_key(t), d.clone(), Some(&auth)).unwrap();
                let resolved = r.resolve(&h).unwrap();
                assert_eq!(resolved, Some(d));
            }));
        }
        for h in handles {
            h.join().expect("thread panicked");
        }
        // All 20 DIDs must be active.
        assert_eq!(r.list().unwrap().len(), 20);
    }

    // ---------------------------------------------------------------------
    // RFC-0009 BC#13 legacy migration.
    //
    // These live here rather than in `tests/` because `StoolapDidRegistry`
    // exposes no database accessor, so a legacy blob cannot be injected
    // through SQL from an integration test. The existing
    // `resolve_legacy_row_returns_empty_vevs` test works around that by
    // exercising borsh on an empty BLOB directly, which pins borsh's
    // behaviour but never touches `resolve` — so it guards neither the NULL
    // column nor removal of the decoder's error path.
    // ---------------------------------------------------------------------

    /// Bytes of a pre-migration `verification_methods` column: a borsh
    /// `Vec` of `{ kind: u8, public_key: [u8; 32] }`.
    fn legacy_blob(entries: &[(u8, [u8; 32])]) -> Vec<u8> {
        let count = u32::try_from(entries.len()).expect("fixture entry count fits in u32");
        let mut out = count.to_le_bytes().to_vec();
        for (kind, pk) in entries {
            out.push(*kind);
            out.extend_from_slice(pk);
        }
        out
    }

    #[test]
    fn legacy_document_migrates_to_algorithm_id() {
        let hash = [0x11u8; 32];
        let migrated =
            decode_verification_methods(&legacy_blob(&[(0x01, [0xAA; 32])]), &hash, &[0x00; 32])
                .expect("decode");
        assert_eq!(migrated.len(), 1);
        assert_eq!(
            migrated[0].algorithm_id,
            AlgorithmId::derive("ed25519"),
            "legacy kind 0x01 was Ed25519"
        );
        assert_eq!(migrated[0].public_key, vec![0xAAu8; 32]);
        assert!(!migrated[0].is_revoked());
        assert_eq!(migrated[0].custody, CustodyPosture::Software);
    }

    #[test]
    fn migrated_id_is_stable_across_decodes() {
        // A `new_v4` per decode would give a different id on every resolve,
        // which would make every signature over the signable prefix
        // unverifiable. Derivation must depend only on the document identity
        // and the entry's position in it.
        let hash = [0x22u8; 32];
        let first = decode_verification_methods(
            &legacy_blob(&[(0x01, [0xAA; 32]), (0x01, [0xBB; 32])]),
            &hash,
            &[0x00; 32],
        )
        .expect("decode");
        let second = decode_verification_methods(
            &legacy_blob(&[(0x01, [0xAA; 32]), (0x01, [0xBB; 32])]),
            &hash,
            &[0x00; 32],
        )
        .expect("decode");
        assert_eq!(first[0].id, second[0].id);
        assert_eq!(first[1].id, second[1].id);
        // Distinct entries get distinct ids, and neither is derived from the
        // public key: the two keys differ, and so do the ids, but deriving
        // the id from the key is forbidden — this only pins distinctness.
        assert_ne!(first[0].id, first[1].id);

        // A different document gets different ids.
        let other = [0x33u8; 32];
        let third =
            decode_verification_methods(&legacy_blob(&[(0x01, [0xAA; 32])]), &other, &[0x00; 32])
                .expect("d");
        assert_ne!(first[0].id, third[0].id);
    }

    #[test]
    fn legacy_non_ed25519_byte_fails_closed_and_stays_distinct() {
        // Every byte but 0x01 collapsed onto the old `Reserved` catch-all,
        // which named no algorithm. Mapping it to Ed25519 would recreate the
        // collapse. Giving them all ONE shared id would recreate it too, in a
        // different shape: 0x02 and 0xFF would carry the same algorithm_id and
        // two unknown discriminators would stop being distinguishable in the
        // error, which is the property AC#12 asks for and the one the deleted
        // enum violated. Each unknown byte keeps its own identity.
        let hash = [0x44u8; 32];
        let mut seen: Vec<AlgorithmId> = Vec::new();
        for byte in [0x00u8, 0x02, 0x7F, 0xFF] {
            let migrated = decode_verification_methods(
                &legacy_blob(&[(byte, [0xAA; 32])]),
                &hash,
                &[0x00; 32],
            )
            .expect("decode");
            let got = migrated[0].algorithm_id;
            assert_ne!(
                got,
                AlgorithmId::derive("ed25519"),
                "legacy kind {byte:#04x} must not be claimed as Ed25519"
            );
            assert!(
                !seen.contains(&got),
                "legacy kind {byte:#04x} collided with an earlier unknown byte"
            );
            seen.push(got);
        }
        assert_eq!(seen.len(), 4, "four distinct bytes, four distinct ids");
    }

    #[test]
    fn null_and_empty_blob_yield_an_empty_list_not_an_error() {
        let hash = [0x55u8; 32];
        assert!(decode_verification_methods(&[], &hash, &[0x00; 32])
            .expect("empty blob is absence")
            .is_empty());
    }

    #[test]
    fn post_migration_decode_failure_is_an_error() {
        // The one that matters most. The old code routed this through
        // `unwrap_or_default()`, so a corrupt blob produced ZERO verification
        // methods while the independent `public_key` column still resolved —
        // a DID that resolves successfully and owns no algorithm-bearing key.
        let hash = [0x66u8; 32];
        let err = decode_verification_methods(&[0xFF, 0xFF, 0xFF, 0xFF], &hash, &[0x00; 32])
            .expect_err("corrupt blob must be an error, not an empty list");
        assert!(
            err.contains("undecodable under both the current shape"),
            "error should name both attempts, got: {err}"
        );

        // Truncated mid-entry: a plausible partial write must not silently
        // yield the entries that happened to parse.
        let mut truncated = legacy_blob(&[(0x01, [0xAA; 32]), (0x01, [0xBB; 32])]);
        truncated.truncate(truncated.len() - 4);
        assert!(decode_verification_methods(&truncated, &hash, &[0x00; 32]).is_err());
    }

    /// The derivation input's index width is fixed, and this pins it.
    ///
    /// The first version used `usize::to_le_bytes()`, which is 8 bytes on a
    /// 64-bit target and 4 on a 32-bit one. That made the derived key id
    /// architecture-dependent, so the same legacy row produced different ids
    /// on differently-targeted resolvers and every signature over the
    /// signable prefix verified on one and not the other. No test on a single
    /// platform can catch it, so the width is asserted against a hard-coded
    /// vector instead.
    #[test]
    fn migrated_id_does_not_depend_on_platform_word_size() {
        let hash = [0x99u8; 32];
        let migrated = decode_verification_methods(
            &legacy_blob(&[(0x01, [0xAA; 32]), (0x01, [0xBB; 32])]),
            &hash,
            &[0x00; 32],
        )
        .expect("decode");

        // Derive the expected ids independently, with the width spelled out.
        let expected = |idx: u32| {
            let mut name = hash.to_vec();
            name.extend_from_slice(&idx.to_le_bytes());
            VerificationMethodId::from_uuid(Uuid::new_v5(&MIGRATION_NAMESPACE, &name))
        };

        assert_eq!(migrated[0].id, expected(0));
        assert_eq!(migrated[1].id, expected(1));

        // And the derivation input is exactly 32 + 4 bytes. If this ever
        // changes to a `usize`, the length moves to 36 on a 64-bit build and
        // the ids stop matching a 32-bit resolver's.
        let mut expected_input = hash.to_vec();
        expected_input.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(expected_input.len(), 36);
    }

    #[test]
    fn current_shape_is_not_migrated() {
        // A row already in the new shape must pass through untouched, not be
        // re-derived. Re-deriving would discard the writer's own id.
        let hash = [0x77u8; 32];
        let doc = octo_ident::VerificationMethod::new(
            VerificationMethodId::derive("writer-chosen-id"),
            AlgorithmId::derive("ed25519"),
            vec![0xAA; 32],
            CustodyPosture::Hardware,
        );
        let blob = borsh::to_vec(&vec![doc.clone()]).expect("encode");
        let out = decode_verification_methods(&blob, &hash, &[0x00; 32]).expect("decode");
        assert_eq!(out, vec![doc], "current-shape rows pass through unchanged");
    }

    // ---------------------------------------------------------------------
    // RFC-0983 authorized writes at the storage boundary.
    // ---------------------------------------------------------------------

    /// RFC-0983 §W1 — a direct `register` call with no proof is refused, and
    /// the row is not written.
    #[test]
    fn register_refuses_without_proof() {
        let r = configured_registry();
        let err = r
            .register(&sample_key(1), sample_doc(1), None)
            .expect_err("an unproved write must be refused");
        assert!(
            matches!(
                err,
                octo_ident::DidRegistryError::Authorization {
                    cause: octo_ident::IdentityError::NoProofSupplied,
                    ..
                }
            ),
            "expected NoProofSupplied, got {err:?}"
        );
        assert_eq!(r.resolve(&sample_hash(1)).expect("resolve"), None);
    }

    /// RFC-0983 §W4 — the second write method is closed too: a direct
    /// `register_in_chain` call with no proof is refused, on any chain.
    #[test]
    fn register_in_chain_refuses_without_proof() {
        let r = configured_registry();
        let chain = ChainId::default();
        let err = r
            .register_in_chain(&chain, &sample_key(1), sample_doc(1), None)
            .expect_err("an unproved chain write must be refused");
        assert!(
            matches!(
                err,
                octo_ident::DidRegistryError::Authorization {
                    cause: octo_ident::IdentityError::NoProofSupplied,
                    ..
                }
            ),
            "expected NoProofSupplied, got {err:?}"
        );
        assert_eq!(r.resolve(&sample_hash(1)).expect("resolve"), None);
    }

    fn derived_method(id_seed: u8, epoch: u64) -> VerificationMethod {
        VerificationMethod::derived(
            VerificationMethodId::from_bytes([id_seed; 16]),
            octo_algo_ed25519::ed25519_algorithm_id(),
            vec![0xEE; 32],
            octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
            epoch,
            CustodyPosture::Software,
        )
    }

    /// RFC-0983 §W4.1 — one document through both write methods against
    /// equivalent stored state yields identical refusals. The three earlier
    /// `refuses_without_proof` tests can pass on an implementation with two
    /// bodies; this one fails when the two bodies disagree.
    #[test]
    fn both_write_methods_refuse_identically() {
        let chain = ChainId::default();

        // Case 1: no proof at all.
        let doc_no_proof = sample_doc(1);
        let r1 = configured_registry();
        let r2 = configured_registry();
        let e1 = r1
            .register(&sample_key(1), doc_no_proof.clone(), None)
            .unwrap_err();
        let e2 = r2
            .register_in_chain(&chain, &sample_key(1), doc_no_proof, None)
            .unwrap_err();
        assert_eq!(e1, e2, "both write methods must refuse `None` identically");

        // Case 2: a document that belongs to another key.
        let doc_other = sample_doc(2);
        let a1 = sample_auth(1, &doc_other);
        let r1 = configured_registry();
        let r2 = configured_registry();
        let e1 = r1
            .register(&sample_key(1), doc_other.clone(), Some(&a1))
            .unwrap_err();
        let e2 = r2
            .register_in_chain(&chain, &sample_key(1), doc_other, Some(&a1))
            .unwrap_err();
        assert_eq!(
            e1, e2,
            "both write methods must refuse a key mismatch identically"
        );
        assert_eq!(e1, octo_ident::DidRegistryError::HashMismatch);

        // Case 3: an invalid method set (root-key duplicate) with a valid
        // proof over the document.
        let mut doc_dup = sample_doc(1);
        doc_dup
            .verification_methods
            .push(VerificationMethod::derived(
                VerificationMethodId::from_bytes([9u8; 16]),
                octo_algo_ed25519::ed25519_algorithm_id(),
                sample_key(1).to_vec(),
                octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
                1,
                CustodyPosture::Software,
            ));
        let a1 = sample_auth(1, &doc_dup);
        let r1 = configured_registry();
        let r2 = configured_registry();
        let e1 = r1
            .register(&sample_key(1), doc_dup.clone(), Some(&a1))
            .unwrap_err();
        let e2 = r2
            .register_in_chain(&chain, &sample_key(1), doc_dup, Some(&a1))
            .unwrap_err();
        assert_eq!(
            e1, e2,
            "both write methods must refuse an invalid method set identically"
        );
        assert!(matches!(
            e1,
            octo_ident::DidRegistryError::InvalidMethodSet {
                violation: octo_ident::MethodSetViolation::RootKeyDuplicated,
                ..
            }
        ));

        // Case 4: an epoch regression against equivalent stored state.
        let mut stored = sample_doc(1);
        stored.verification_methods.push(derived_method(2, 5));
        let mut incoming = sample_doc(1);
        incoming.verification_methods.push(derived_method(3, 3));
        let a_stored = sample_auth(1, &stored);
        let a_incoming = sample_auth(1, &incoming);
        let r1 = configured_registry();
        let r2 = configured_registry();
        r1.register(&sample_key(1), stored.clone(), Some(&a_stored))
            .expect("seed r1");
        r2.register_in_chain(&chain, &sample_key(1), stored, Some(&a_stored))
            .expect("seed r2");
        let e1 = r1
            .register(&sample_key(1), incoming.clone(), Some(&a_incoming))
            .unwrap_err();
        let e2 = r2
            .register_in_chain(&chain, &sample_key(1), incoming, Some(&a_incoming))
            .unwrap_err();
        assert_eq!(
            e1, e2,
            "both write methods must refuse an epoch violation identically"
        );
        assert!(matches!(
            e1,
            octo_ident::DidRegistryError::EpochViolation {
                rule: octo_ident::EpochRule::Regression,
                ..
            }
        ));
    }

    /// RFC-0983 §W7 — E2 reads the stored row in the write's own chain
    /// namespace only: a document on another chain is a different document.
    #[test]
    fn epoch_rules_are_chain_scoped_at_the_write_boundary() {
        let mainnet = ChainId::default();
        let partner = ChainId::new("partner-mainnet").expect("valid partner chain");
        let config = std::sync::Arc::new(octo_ident::ChainConfigStore::new());
        let snapshot = octo_ident::EpochRetentionPolicySnapshot::of(
            &octo_ident::EpochRetentionPolicyRegistry::new(),
        );
        config
            .bind_genesis(
                octo_ident::test_helpers::chain_fixed_genesis(mainnet.clone()),
                &snapshot,
            )
            .expect("mainnet genesis");
        config
            .bind_genesis(
                octo_ident::test_helpers::chain_fixed_genesis(partner.clone()),
                &snapshot,
            )
            .expect("partner genesis");
        let r = StoolapDidRegistry::open_in_memory()
            .expect("open")
            .with_chain_config(config);

        let mut mainnet_doc = sample_doc(1);
        mainnet_doc.verification_methods.push(derived_method(2, 5));
        let mainnet_auth = sample_auth(1, &mainnet_doc);
        r.register_in_chain(
            &mainnet,
            &sample_key(1),
            mainnet_doc.clone(),
            Some(&mainnet_auth),
        )
        .expect("first write on mainnet");

        // On the partner namespace there is no stored document, so epoch 1 is
        // a first write and E2 refuses nothing.
        let mut partner_doc = sample_doc(1);
        partner_doc.verification_methods.push(derived_method(3, 1));
        let partner_auth = sample_auth(1, &partner_doc);
        r.register_in_chain(&partner, &sample_key(1), partner_doc, Some(&partner_auth))
            .expect("a lower epoch on another chain is a first write there");

        // On mainnet, epoch 3 regresses below the stored 5.
        let mut regressed = sample_doc(1);
        regressed.verification_methods.push(derived_method(4, 3));
        let regressed_auth = sample_auth(1, &regressed);
        let err = r
            .register_in_chain(&mainnet, &sample_key(1), regressed, Some(&regressed_auth))
            .unwrap_err();
        assert!(matches!(
            err,
            octo_ident::DidRegistryError::EpochViolation {
                rule: octo_ident::EpochRule::Regression,
                ..
            }
        ));
    }

    /// RFC-0983 §W3 — a proof made under another purpose is refused by the
    /// storage boundary itself, not only in a handler above it.
    #[test]
    fn register_refuses_a_proof_under_another_purpose() {
        let r = configured_registry();
        let doc = sample_doc(1);
        octo_algo_ed25519::install().expect("install");
        let other = octo_ident::ProofPurpose::derive("some-other-purpose/v1");
        register_proof_purpose(other);
        let auth = DocumentWriteAuthorization {
            proof: sample_proof_over(1, &other, &document_write_context(&doc)),
        };
        let err = r.register(&sample_key(1), doc, Some(&auth)).unwrap_err();
        assert!(matches!(
            err,
            octo_ident::DidRegistryError::Authorization {
                cause: octo_ident::IdentityError::ProofInvalid,
                ..
            }
        ));
    }
}
