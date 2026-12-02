//! The registry's own migration catalog.
//!
//! # Why the registry has its own catalog
//!
//! The holder registry's rows travel over the **row channel** (RFC-0862): the
//! writer's WAL carries them to the peer set. A row that travels has to live
//! in a file the channel can replicate.
//!
//! The registry used to share the quota-router's file, and its schema lived in
//! the quota-router's migration catalog. Two things were wrong with that:
//!
//! - The registry's rows travelled with the router's rows, and the router's
//!   tables are **not** replicated. The registry was in a file that could
//!   not carry it.
//! - The registry's tables were not distinguishable from the router's. There
//!   was no way to say "replicate this file" and mean the registry.
//!
//! So the registry has its own catalog, its own tracker table, and its own
//! file. The tracker is `registry_schema_version`, not
//! `cipherocto_schema_version`: two catalogs in one file would be two
//! version lines in one file, and a file that answers "which version am I"
//! with two numbers answers nothing.
//!
//! See RFC-0977 §Data Structures and §Implementation Phases.

use thiserror::Error;

use octo_storage_core::_legacy_Migration as _Migration;

/// Built-in migrations for the **registry's** schema.
///
/// Add new migrations to the END of this list. Never reorder or remove
/// already-released migrations.
pub const BUILTIN_MIGRATIONS: &[octo_storage_core::_legacy_StaticMigration] = &[
    octo_storage_core::_legacy_StaticMigration::new(
        1,
        "create_holder_registry",
        include_str!("../migrations/v001__create_holder_registry.sql"),
    ),
    octo_storage_core::_legacy_StaticMigration::new(
        2,
        "create_revocation_events",
        include_str!("../migrations/v002__create_revocation_events.sql"),
    ),
];

/// The tracker table the registry's version line is recorded in.
pub const REGISTRY_SCHEMA_VERSION_TABLE: &str = "registry_schema_version";

/// Substrate-form reference slice. `&[&'static dyn Migration]` is what
/// `octo_storage_core::_legacy_apply_pending` consumes.
pub(super) static BUILTIN_MIGRATION_CATALOG:
    &[&'static dyn octo_storage_core::_legacy_Migration] =
    &[&BUILTIN_MIGRATIONS[0], &BUILTIN_MIGRATIONS[1]];

/// Migration errors.
#[derive(Debug, Error)]
pub enum RegistryMigrationError {
    /// Substrate-level failure (DDL, tracker-table initialization,
    /// system-time, specific migration failed).
    #[error("substrate storage error: {0}")]
    Storage(String),
    /// The database is at a higher version than this code's catalog allows.
    #[error(
        "migration version {version} not found in catalog (catalog_max={catalog_max}, db has higher version than code)"
    )]
    UnknownMigration { version: u32, catalog_max: u32 },
}

/// Apply the registry's pending migrations.
///
/// Idempotent: re-running on an already-migrated registry is a no-op.
///
/// # Errors
/// Returns `RegistryMigrationError::Storage` for substrate-level failures and
/// `RegistryMigrationError::UnknownMigration` when the database is ahead of
/// this code's catalog.
pub fn apply_pending(db: &octo_storage_core::Database) -> Result<(), RegistryMigrationError> {
    octo_storage_core::_legacy_apply_pending(
        db,
        BUILTIN_MIGRATION_CATALOG,
        octo_storage_core::_legacy_ApplyConfig::default()
            .with_tracker_table(REGISTRY_SCHEMA_VERSION_TABLE),
    )
    .map_err(|e| match e {
        // The substrate's error type is the deprecated alias here for the
        // same reason quota-router-storage keeps it: the alias is retained
        // for the transition window per RFC-0206 §Migration Order.
        #[allow(deprecated)]
        octo_storage_core::_legacy_StorageError::UnknownMigration {
            version,
            catalog_max,
        } => RegistryMigrationError::UnknownMigration {
            version,
            catalog_max,
        },
        other => RegistryMigrationError::Storage(other.to_string()),
    })
}

/// The registry's migrations, with their versions and names.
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

    #[test]
    fn catalog_matches_builtin_migrations() {
        let array_versions: Vec<u32> = BUILTIN_MIGRATIONS
            .iter()
            .map(octo_storage_core::_legacy_Migration::version)
            .collect();
        let catalog_versions: Vec<u32> = BUILTIN_MIGRATION_CATALOG
            .iter()
            .map(|m| m.version())
            .collect();
        assert_eq!(
            array_versions, catalog_versions,
            "BUILTIN_MIGRATIONS and BUILTIN_MIGRATION_CATALOG version lists diverged"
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
    fn the_registry_records_its_own_version_line() {
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        let rows = db
            .query(
                "SELECT version FROM registry_schema_version WHERE version = 2",
                (),
            )
            .unwrap();
        let mut iter = rows.into_iter();
        let row = iter.next().expect("v002 row").unwrap();
        let v: i64 = row.get(0).unwrap();
        assert_eq!(
            v, 2,
            "v002 must be recorded in the registry's own tracker table"
        );
    }

    #[test]
    fn the_registry_schema_has_no_revocation_column() {
        // The clean break: the holder row carries no revocation field, and a
        // revocation is a row in `revocation_events`. A query that names the
        // old column must fail.
        let db = octo_storage_core::Database::open_in_memory().unwrap();
        apply_pending(&db).unwrap();

        let result = db.query("SELECT revoked_at_millis_unix FROM holder_registry", ());
        assert!(
            result.is_err(),
            "the holder row must not carry a revocation column any more"
        );
    }
}
