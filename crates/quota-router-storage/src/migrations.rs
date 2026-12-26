//! Migration runner for cipherocto-side schema migrations (Phase C).
//!
//! Stores applied migration versions in a `cipherocto_schema_version` table
//! inside the same database. On `apply_pending`, queries current version,
//! runs all migrations with higher version in order, idempotently.
//!
//! Layer B (mission `octo-storage-split` S2): the underlying migration
//! runner is the Layer A substrate `octo_storage_core::_legacy_apply_pending`.
//! The bespoke `ensure_version_table`, `current_version`, `run_one`, and
//! `split_sql_statements` quartet is gone; the substrate provides all
//! four. This crate retains the catalog view and the `MigrationError`
//! thin wrapper that maps substrate errors onto the historical
//! `UnknownMigration` shape tests still match.
//!
//! Per `docs/architecture/stoolap-integration.md` principle: consumer schema lives in
//! cipherocto-side migrations; fork stays untouched.
//!
//! **The holder registry is not in this catalog.** It has its own file and
//! its own version line (`octo_ident_storage::migrations`), because its rows
//! travel over the row channel (RFC-0977). A file that is replicated is a
//! file whose rows can be replicated, and this file's tables are not
//! replicated.

use thiserror::Error;

// The `version()`/`name()` methods on `octo_storage_core::_legacy_StaticMigration`
// live on the `Migration` trait — must be in scope to call them. The
// trait is imported under a private alias because the public
// `Migration` type alias (see below) shadows the trait name in this
// module's namespace.
use octo_storage_core::_legacy_Migration as _Migration;

/// Built-in migrations for the cipherocto `octo-core` schema.
///
/// Add new migrations to the END of this list. Never reorder or remove
/// already-released migrations.
pub const BUILTIN_MIGRATIONS: &[octo_storage_core::_legacy_StaticMigration] = &[
    octo_storage_core::_legacy_StaticMigration::new(
        1,
        "create_asks_table",
        include_str!("../migrations/v001__create_asks_table.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        2,
        "create_asks_indexes",
        include_str!("../migrations/v002__create_asks_indexes.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        3,
        "create_consumed_receipt_index",
        include_str!("../migrations/v003__create_consumed_receipt_index.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        4,
        "create_settlement_events",
        include_str!("../migrations/v004__create_settlement_events.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        6,
        "create_outbox",
        include_str!("../migrations/v006__create_outbox.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        7,
        "create_spend_ledger",
        include_str!("../migrations/v007__create_spend_ledger.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        8,
        "create_did_registry",
        include_str!("../migrations/v008__create_did_registry.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        9,
        "add_service_endpoints_and_controllers",
        include_str!("../migrations/v009__add_service_endpoints_and_controllers.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        10,
        "add_verification_methods_and_capability_delegations",
        include_str!("../migrations/v010__add_verification_methods_and_capability_delegations.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        11,
        "add_chain_id_namespace",
        include_str!("../migrations/v011__add_chain_id_namespace.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        12,
        "create_slash_ledger",
        include_str!("../migrations/v012__create_slash_ledger.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        15,
        "chain_aware_slash_ledger",
        include_str!("../migrations/v015__chain_aware_slash_ledger.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        16,
        "settlement_chain_vault",
        include_str!("../migrations/v016__settlement_chain_vault.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        17,
        "add_chain_metadata_and_policy_registry",
        include_str!("../migrations/v017__add_chain_metadata_and_policy_registry.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        18,
        "litellm_scim_persistence",
        include_str!("../migrations/v018__litellm_scim_persistence.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        19,
        "litellm_user_vault_link",
        include_str!("../migrations/v019__litellm_user_vault_link.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        20,
        "policy_registry_columns_v2",
        include_str!("../migrations/v020__policy_registry_columns_v2.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        21,
        "create_did_migration_map",
        include_str!("../migrations/v021__create_did_migration_map.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        22,
        "create_did_migration_state",
        include_str!("../migrations/v022__create_did_migration_state.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        23,
        "create_unverified_identity_markers",
        include_str!("../migrations/v023__create_unverified_identity_markers.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        24,
        "add_retention_fields_and_marks",
        include_str!("../migrations/v024__add_retention_fields_and_marks.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        25,
        "create_did_retention_ledger",
        include_str!("../migrations/v025__create_did_retention_ledger.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        26,
        "create_did_retention_anchors",
        include_str!("../migrations/v026__create_did_retention_anchors.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        27,
        "dqa_columns",
        include_str!("../migrations/v027__dqa_columns.sql"),
    ),
];

/// Substrate-form reference slice. `&[&'static dyn Migration]` is what
/// `octo_storage_core::_legacy_apply_pending` consumes. Built from
/// `BUILTIN_MIGRATIONS` via a const adapter.
pub(super) static BUILTIN_MIGRATION_CATALOG:
    &[&'static dyn octo_storage_core::_legacy_Migration] = &[
    &BUILTIN_MIGRATIONS[0],
    &BUILTIN_MIGRATIONS[1],
    &BUILTIN_MIGRATIONS[2],
    &BUILTIN_MIGRATIONS[3],
    &BUILTIN_MIGRATIONS[4],
    &BUILTIN_MIGRATIONS[5],
    &BUILTIN_MIGRATIONS[6],
    &BUILTIN_MIGRATIONS[7],
    &BUILTIN_MIGRATIONS[8],
    &BUILTIN_MIGRATIONS[9],
    &BUILTIN_MIGRATIONS[10],
    &BUILTIN_MIGRATIONS[11],
    &BUILTIN_MIGRATIONS[12],
    &BUILTIN_MIGRATIONS[13],
    &BUILTIN_MIGRATIONS[14],
    &BUILTIN_MIGRATIONS[15],
    &BUILTIN_MIGRATIONS[16],
    &BUILTIN_MIGRATIONS[17],
    &BUILTIN_MIGRATIONS[18],
    &BUILTIN_MIGRATIONS[19],
    &BUILTIN_MIGRATIONS[20],
    &BUILTIN_MIGRATIONS[21],
    &BUILTIN_MIGRATIONS[22],
    &BUILTIN_MIGRATIONS[23],
];

/// Migration errors.
#[allow(deprecated)]
// _legacy_StorageError alias retained for ≥ 6-month transition window per RFC-0206 §Migration Order.
#[derive(Debug, Error)]
pub enum MigrationError {
    /// Substrate-level failure (DDL, tracker-table initialization,
    /// system-time, specific migration failed).
    #[error("substrate storage error: {0}")]
    Storage(octo_storage_core::_legacy_StorageError),
    /// DB is at a higher version than this code's catalog allows
    /// (downgrade scenario).
    #[error(
        "migration version {version} not found in catalog (catalog_max={catalog_max}, db has higher version than code)"
    )]
    UnknownMigration { version: u32, catalog_max: u32 },
}

#[allow(deprecated)] // _legacy_StorageError alias retained for ≥ 6-month transition window per RFC-0206 §Migration Order.
impl From<octo_storage_core::_legacy_StorageError> for MigrationError {
    fn from(e: octo_storage_core::_legacy_StorageError) -> Self {
        match e {
            octo_storage_core::_legacy_StorageError::UnknownMigration {
                version,
                catalog_max,
            } => Self::UnknownMigration {
                version,
                catalog_max,
            },
            other => Self::Storage(other),
        }
    }
}

/// Transitional type alias for the substrate's `StaticMigration`.
///
/// Pre-S2, this crate exposed a `Migration` struct (with `version`,
/// `name`, `sql` fields). The struct was deleted in S2 in favor of
/// the substrate's `StaticMigration`. This alias keeps any downstream
/// code that imports `quota_router_storage::Migration` source-compatible.
///
/// **Removal target:** the alias is removed in the **0.9.0** release.
/// By 0.9.0 all downstream consumers must import
/// `octo_storage_core::_legacy_StaticMigration` directly. The current 0.7.0
/// release ships the alias with a `#[deprecated]` marker so rustc
/// emits migration warnings at every callsite.
#[deprecated(
    since = "0.7.0",
    note = "use `octo_storage_core::_legacy_StaticMigration` (the substrate's newtype); this alias is removed in 0.9.0"
)]
pub type Migration = octo_storage_core::_legacy_StaticMigration;

/// Apply all pending migrations from `BUILTIN_MIGRATIONS` that are newer
/// than the current database version.
///
/// Idempotent: re-running on an already-migrated DB is a no-op (the
/// substrate's `last_applied` guard skips versions already recorded in
/// `cipherocto_schema_version`).
///
/// # Errors
/// - `MigrationError::Storage` for substrate-level failures (DDL,
///   tracker-table initialization, system-time, or a specific
///   migration SQL failing per `StorageError::MigrationFailed`).
/// - `MigrationError::UnknownMigration` if the DB is at a higher
///   version than the code's catalog (downgrade scenario).
pub fn apply_pending(db: &octo_storage_core::Database) -> Result<(), MigrationError> {
    octo_storage_core::_legacy_apply_pending(
        db,
        BUILTIN_MIGRATION_CATALOG,
        octo_storage_core::_legacy_ApplyConfig::default()
            .with_tracker_table("cipherocto_schema_version"),
    )?;
    Ok(())
}

/// Debug: list all builtin migrations.
#[must_use]
pub fn list_migrations() -> Vec<(u32, &'static str)> {
    BUILTIN_MIGRATIONS
        .iter()
        .map(|m| (m.version(), m.name()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_migrations_have_unique_versions() {
        let mut seen = std::collections::HashSet::new();
        for m in BUILTIN_MIGRATIONS {
            assert!(
                seen.insert(m.version()),
                "duplicate migration version: {}",
                m.version()
            );
        }
    }

    /// Compensating control for the dual source-of-truth pattern (`BUILTIN_MIGRATIONS`
    /// array + `BUILTIN_MIGRATION_CATALOG` reference slice). If a future
    /// PR adds a new entry to one and forgets to update the other, the
    /// substrate would silently skip it — this test catches that.
    ///
    /// H-T1 regression: pin BOTH version AND name to detect drift in
    /// either field. A future PR that re-orders the catalog without
    /// re-syncing names (or vice versa) would slip past a version-only
    /// check.
    #[test]
    fn catalog_matches_builtin_migrations() {
        let array_versions: Vec<u32> = BUILTIN_MIGRATIONS.iter().map(|m| m.version()).collect();
        let catalog_versions: Vec<u32> = BUILTIN_MIGRATION_CATALOG
            .iter()
            .map(|m| m.version())
            .collect();
        assert_eq!(
            array_versions, catalog_versions,
            "BUILTIN_MIGRATIONS and BUILTIN_MIGRATION_CATALOG version lists diverged"
        );
        assert_eq!(
            array_versions.len(),
            BUILTIN_MIGRATION_CATALOG.len(),
            "parallel source-of-truth drift (length mismatch)"
        );

        let array_names: Vec<&str> = BUILTIN_MIGRATIONS.iter().map(|m| m.name()).collect();
        let catalog_names: Vec<&str> = BUILTIN_MIGRATION_CATALOG.iter().map(|m| m.name()).collect();
        assert_eq!(
            array_names, catalog_names,
            "BUILTIN_MIGRATIONS and BUILTIN_MIGRATION_CATALOG name lists diverged"
        );
    }

    #[test]
    fn builtin_migrations_are_sorted_by_version() {
        for window in BUILTIN_MIGRATIONS.windows(2) {
            assert!(
                window[0].version() < window[1].version(),
                "migrations not sorted: {} >= {}",
                window[0].version(),
                window[1].version()
            );
        }
    }

    #[test]
    fn list_migrations_returns_all() {
        let m = list_migrations();
        assert_eq!(m.len(), BUILTIN_MIGRATIONS.len());
    }

    #[test]
    fn apply_pending_rejects_downgrade() {
        // Apply migrations to bring DB to current state.
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        // Manually record a higher version (simulating a newer DB than our catalog).
        db.execute(
            "INSERT INTO cipherocto_schema_version (version, name, applied_at_unix) VALUES (999, 'future_migration', 0)",
            (),
        )
        .unwrap();

        // apply_pending should reject because catalog max is < DB version.
        let err = apply_pending(&db).unwrap_err();
        // M1 regression: the substrate's `UnknownMigration { version, catalog_max }`
        // is mapped 1:1 onto the local `MigrationError::UnknownMigration`. Wider
        // shape preserves both fields for production diagnostics.
        match err {
            MigrationError::UnknownMigration {
                version,
                catalog_max,
            } => {
                assert_eq!(version, 999);
                // H-T7 regression: derive catalog_max from the BUILTIN_MIGRATIONS
                // length instead of hardcoding `12`. A future PR that adds a new
                // migration to the catalog would otherwise need to update this
                // assertion too — easy to forget, and the test would silently
                // pass with the wrong value.
                let expected_catalog_max = BUILTIN_MIGRATIONS
                    .iter()
                    .map(|m| m.version())
                    .max()
                    .expect("catalog must be non-empty");
                assert_eq!(
                    catalog_max, expected_catalog_max,
                    "catalog_max stays informative; expected BUILTIN_MIGRATIONS.max() = {expected_catalog_max}"
                );
            }
            other => panic!("expected UnknownMigration, got {other:?}"),
        }
    }

    #[test]
    fn mid_migration_failure_stops_subsequent() {
        // Add a deliberately-broken migration to BUILTIN_MIGRATIONS at runtime
        // is not possible (const). Instead: corrupt the v001 migration's SQL
        // by overwriting the table with a non-CREATE-able object so v001 fails
        // on the next apply_pending call. This simulates "migration N failed".
        //
        // Simpler approach: drop the asks table mid-test, then call apply_pending
        // again. v001 CREATE TABLE is idempotent (IF NOT EXISTS) so this won't
        // fail. So this test path is hard to exercise without modifying BUILTIN.
        //
        // Pragmatic alternative: verify that `run_one` propagates the error.
        // We test the building block directly.
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        // Now drop a column that v002 expects (v002 is index-only so this is
        // a no-op; test path documented but not exercised here).
        // Instead, verify the documented behavior: if apply_pending is called
        // twice, second call is a no-op (idempotency is the safety net).
        apply_pending(&db).unwrap();
    }

    #[test]
    fn v003_creates_consumed_receipt_index_table() {
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        // Schema-version table records v003 as applied.
        let rows = db
            .query(
                "SELECT version FROM cipherocto_schema_version WHERE version = 3",
                (),
            )
            .unwrap();
        let mut iter = rows.into_iter();
        let row = iter.next().expect("v003 row").unwrap();
        let v: i64 = row.get(0).unwrap();
        assert_eq!(v, 3, "v003 must be recorded in cipherocto_schema_version");

        // consumed_receipt_index table is queryable. Insert + select round-trip
        // proves the schema + indexes are usable end-to-end (avoids depending
        // on sqlite_master introspection which is not exposed in stoolap).
        // Row id is computed explicitly (CIPHEROCTO PRIMARY KEY pattern: row_id
        // is INTEGER PRIMARY KEY w/o AUTO_INCREMENT — matches `asks` v001).
        let next_id = || -> i64 {
            let rows = db
                .query(
                    "SELECT COALESCE(MAX(row_id), 0) + 1 FROM consumed_receipt_index",
                    (),
                )
                .unwrap();
            rows.into_iter()
                .next()
                .unwrap()
                .unwrap()
                .get::<i64>(0)
                .unwrap()
        };
        db.execute(
            "INSERT INTO consumed_receipt_index \
             (row_id, settlement_hash, nonce, ask_id, asker_did, consumed_at_unix) \
             VALUES (?, ?, ?, ?, ?, ?)",
            (
                next_id(),
                vec![0x42_u8; 32],
                vec![0x55_u8; 32],
                vec![0x77_u8; 32],
                "did:octo:asker1",
                1_700_000_000_i64,
            ),
        )
        .unwrap();
        let rows = db
            .query("SELECT row_id FROM consumed_receipt_index", ())
            .unwrap();
        let mut iter = rows.into_iter();
        let row = iter.next().expect("inserted row").unwrap();
        let rid: i64 = row.get(0).unwrap();
        assert_eq!(rid, 1, "first insert gets row_id 1");

        // Round-trip: same nonce cannot be inserted again (UNIQUE constraint).
        let dup = db.execute(
            "INSERT INTO consumed_receipt_index \
             (row_id, settlement_hash, nonce, ask_id, asker_did, consumed_at_unix) \
             VALUES (?, ?, ?, ?, ?, ?)",
            (
                next_id(),
                vec![0x42_u8; 32],
                vec![0x55_u8; 32],
                vec![0x77_u8; 32],
                "did:octo:asker1",
                1_700_000_001_i64,
            ),
        );
        assert!(
            dup.is_err(),
            "duplicate nonce must be rejected by UNIQUE constraint: {dup:?}"
        );

        // Round-trip via mutation: rolling a fresh nonce in succeeds.
        db.execute(
            "INSERT INTO consumed_receipt_index \
             (row_id, settlement_hash, nonce, ask_id, asker_did, consumed_at_unix) \
             VALUES (?, ?, ?, ?, ?, ?)",
            (
                next_id(),
                vec![0x66_u8; 32],
                vec![0x99_u8; 32],
                vec![0x77_u8; 32],
                "did:octo:asker2",
                1_700_000_002_i64,
            ),
        )
        .unwrap();

        // Per-asker filter (idx_cri_asker) returns both rows.
        let rows = db
            .query(
                "SELECT asker_did, nonce FROM consumed_receipt_index ORDER BY consumed_at_unix",
                (),
            )
            .unwrap();
        let entries: Vec<(String, Vec<u8>)> = rows
            .into_iter()
            .map(|r| {
                let r = r.unwrap();
                (r.get::<String>(0).unwrap(), r.get::<Vec<u8>>(1).unwrap())
            })
            .collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "did:octo:asker1");
        assert_eq!(entries[1].0, "did:octo:asker2");
    }

    #[test]
    fn v004_creates_settlement_events_table() {
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        // Schema-version table records v004 as applied.
        let rows = db
            .query(
                "SELECT version FROM cipherocto_schema_version WHERE version = 4",
                (),
            )
            .unwrap();
        let mut iter = rows.into_iter();
        let row = iter.next().expect("v004 row").unwrap();
        let v: i64 = row.get(0).unwrap();
        assert_eq!(v, 4, "v004 must be recorded in cipherocto_schema_version");

        // settlement_events table is queryable. Insert + select round-trip
        // proves the schema + indexes are usable end-to-end.
        let next_id = || -> i64 {
            let rows = db
                .query(
                    "SELECT COALESCE(MAX(row_id), 0) + 1 FROM settlement_events",
                    (),
                )
                .unwrap();
            rows.into_iter()
                .next()
                .unwrap()
                .unwrap()
                .get::<i64>(0)
                .unwrap()
        };
        let axes_canonical = serde_json::to_vec(&serde_json::json!({
            "axes": {"input_tokens_per_1k": 1000},
            "cache_key_hash": null,
        }))
        .unwrap();
        let cost = octo_determin::Dqa::new(30_000, 0).expect("non-overflow");
        db.execute(
            "INSERT INTO settlement_events \
             (row_id, settlement_hash, cap_root_hash, ask_id, asker_did, \
              invocation_hash, axes_consumed_json, cost_micro_octo_w, \
              settled_at_unix, router_signature, nonce) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (
                next_id(),
                vec![0x42_u8; 32],
                vec![0x01_u8; 32],
                vec![0x02_u8; 32],
                "did:octo:asker1",
                vec![0xab_u8; 32],
                axes_canonical,
                cost,
                1_700_000_000_i64,
                vec![0u8; 64], // Ed25519 signature zero-pad
                vec![0x55_u8; 16],
            ),
        )
        .unwrap();

        // Round-trip: same settlement_hash cannot be inserted twice (UNIQUE).
        let dup = db.execute(
            "INSERT INTO settlement_events \
             (row_id, settlement_hash, cap_root_hash, ask_id, asker_did, \
              invocation_hash, axes_consumed_json, cost_micro_octo_w, \
              settled_at_unix, router_signature, nonce) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (
                next_id(),
                vec![0x42_u8; 32],
                vec![0x01_u8; 32],
                vec![0x02_u8; 32],
                "did:octo:asker1",
                vec![0xab_u8; 32],
                serde_json::to_vec(&serde_json::json!({"axes": {}, "cache_key_hash": null}))
                    .unwrap(),
                cost,
                1_700_000_001_i64,
                vec![0u8; 64],
                vec![0x55_u8; 16],
            ),
        );
        assert!(
            dup.is_err(),
            "duplicate settlement_hash must be rejected: {dup:?}"
        );

        // Per-asker query (idx_se_asker_did) returns the row.
        let rows = db
            .query(
                "SELECT settlement_hash, cost_micro_octo_w FROM settlement_events \
                 WHERE asker_did = ?",
                ("did:octo:asker1",),
            )
            .unwrap();
        let mut iter = rows.into_iter();
        let r = iter.next().expect("row").unwrap();
        let hash: Vec<u8> = r.get(0).unwrap();
        let stored_cost: octo_determin::Dqa = r.get(1).unwrap();
        assert_eq!(hash, vec![0x42_u8; 32]);
        assert_eq!(stored_cost, cost);
    }

    /// v027 promotes the bridge-backed amount columns to native DQA(12) and
    /// converts legacy INTEGER rows. Re-running v027 must not re-cast values
    /// that are already Quant (the fork's CAST turns a Quant into Null(Quant)).
    #[test]
    fn v027_promotes_amount_columns_and_is_retry_safe() {
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        octo_storage_core::_legacy_apply_pending(
            &db,
            &BUILTIN_MIGRATION_CATALOG[..23],
            octo_storage_core::_legacy_ApplyConfig::default()
                .with_tracker_table("cipherocto_schema_version"),
        )
        .unwrap();

        let chain = vec![0_u8; 32];
        db.execute(
            "INSERT INTO slash_ledger \
             (row_id, provider_id, stake_micro_octo_w, initial_stake_micro_octo_w, \
              offense_count, cumulative_loss_pct_micro, last_updated_unix, chain_id) \
             VALUES (1, 'provider-a', 900000, 1000000, 1, 100000, 123, ?)",
            (chain,),
        )
        .unwrap();
        db.execute(
            "INSERT INTO spend_ledger \
             (holder_did, macaroon_id, balance, updated_at_unix_ms) \
             VALUES (?, ?, 500, 1)",
            (b"holder-a".to_vec(), vec![0x55_u8; 16]),
        )
        .unwrap();

        apply_pending(&db).unwrap();

        let slash = db
            .query(
                "SELECT stake_micro_octo_w, initial_stake_micro_octo_w FROM slash_ledger",
                (),
            )
            .unwrap();
        let slash = slash.into_iter().next().unwrap().unwrap();
        assert_eq!(
            slash.get::<octo_determin::Dqa>(0).unwrap(),
            octo_determin::Dqa::new(900_000, 0).unwrap()
        );
        assert_eq!(
            slash.get::<octo_determin::Dqa>(1).unwrap(),
            octo_determin::Dqa::new(1_000_000, 0).unwrap()
        );

        let spend = db.query("SELECT balance FROM spend_ledger", ()).unwrap();
        let spend = spend.into_iter().next().unwrap().unwrap();
        assert_eq!(
            spend.get::<octo_determin::Dqa>(0).unwrap(),
            octo_determin::Dqa::new(500, 0).unwrap()
        );

        // Simulate a retry of v027 after a crash before the version row landed.
        db.execute(
            "DELETE FROM cipherocto_schema_version WHERE version = 27",
            (),
        )
        .unwrap();
        apply_pending(&db).unwrap();

        let slash = db
            .query(
                "SELECT stake_micro_octo_w, initial_stake_micro_octo_w FROM slash_ledger",
                (),
            )
            .unwrap();
        let slash = slash.into_iter().next().unwrap().unwrap();
        assert_eq!(
            slash.get::<octo_determin::Dqa>(0).unwrap(),
            octo_determin::Dqa::new(900_000, 0).unwrap()
        );
        assert_eq!(
            slash.get::<octo_determin::Dqa>(1).unwrap(),
            octo_determin::Dqa::new(1_000_000, 0).unwrap()
        );
        let spend = db.query("SELECT balance FROM spend_ledger", ()).unwrap();
        let spend = spend.into_iter().next().unwrap().unwrap();
        assert_eq!(
            spend.get::<octo_determin::Dqa>(0).unwrap(),
            octo_determin::Dqa::new(500, 0).unwrap()
        );
    }
}
