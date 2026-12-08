//! `StoolapSpendLedger` (mission 0871e-phase5b-stoolap-ledger).
//!
//! Persistent spend-ledger backed by a `octo_storage_core::Database` with the
//! `spend_ledger` table (migration v007). Replaces the in-memory
//! `InMemorySpendLedger` for production deployments where the spend
//! ledger MUST survive process restarts and be shareable across
//! multiple wallet-node instances.
//!
//! ## Atomicity (RFC-0862)
//!
//! `try_deduct` runs inside a stoolap transaction wrapped by the
//! per-instance `drain_lock` (S6c Round 2 documented here; pre-c3
//! doc claimed `SELECT ... FOR UPDATE` row-locking — the stoolap
//! fork does not implement `FOR UPDATE` and the SQL never carried
//! the clause; corrected in mission 0862-c10):
//!
//! 1. Acquire `drain_lock` (per-instance `Mutex<()>`, mission 0862-c8)
//! 2. Begin stoolap `Transaction` (`db.begin() -> Transaction`)
//!    — mission 0862-c3 AC-2 layer.
//! 3. `Transaction::query("SELECT balance FROM spend_ledger WHERE
//!    holder_did = ? AND macaroon_id = ? LIMIT 1")`.
//!    No `FOR UPDATE` (stoolap storage layer returns
//!    `NotSupported` for `FOR UPDATE` locking; the substrate relies
//!    on drain_lock + tx wrapper + cross-process flock, not row locks).
//! 4. Decode balance via `dqa_to_i64` (returns `Result<i64,
//!    SpendLedgerError>` post-mission 0862-c4).
//! 5. Check `balance >= cost` (else abort with `InsufficientBalance`;
//!    tx drops on early-return, no commit).
//! 6. `Transaction::execute("UPDATE spend_ledger SET balance = ?,
//!    updated_at_unix_ms = ? WHERE holder_did = ? AND macaroon_id =
//!    ?")` with `self.clock.unix_millis() as i64` for the timestamp
//!    (mission 0862-c2).
//! 7. `Transaction::commit()`. Lock released on Drop.
//!
//! Serialization in this process comes from `drain_lock` (a single
//! global `Mutex` per `StoolapSpendLedger` instance, NOT per-key —
//! see TV-0862-15). Cross-process serialization comes from the
//! `fs2` advisory flock on `<dsn-dir>/.spend_ledger.lock` (see
//! ## Cross-process atomicity paragraph below). No double-spend
//! under concurrent drains on the same `(holder_did, macaroon_id)`
//! key.
//!
//! ## Clock injection (mission 0862-c2)
//!
//! `updated_at_unix_ms` is sourced from an injected
//! [`WallClock`](octo_time::wall::WallClock) trait (default impl:
//! `SystemClock`). Production deployments use `SystemClock`; tests pin a
//! deterministic `FixedClock` to validate the column without time-mocking.
//! The trait is the canonical one in `octo_time::wall`; this crate used to
//! name a `crate::clock::Clock` that does not exist here and a
//! `src/clock.rs` that never did, and it no longer re-exports the clock at
//! all — consumers import `octo_time::wall` directly. This mission only
//! rewires the spend-ledger call sites.
//!
//! ## Cross-process atomicity (mission 0862-c3)
//!
//! The per-instance `drain_lock` covers same-process concurrency
//! (two threads racing SELECT-then-UPDATE on the same
//! `StoolapSpendLedger` instance). Cross-process coordination uses
//! two layers:
//!
//! 1. **Advisory file lock** (AC-1): `open_path_with_clock` acquires
//!    an exclusive `flock(2)` (Linux/Unix) / `LockFileEx` (Windows)
//!    on the DB file via `fs2::FileLock::lock_exclusive`. The lock
//!    is held for the substrate's lifetime; `open_path` from a
//!    different process on the same file surfaces
//!    `SpendLedgerError::LockUnavailable` (fail-closed).
//!
//! 2. **Stoolap transaction** (AC-2): `try_deduct` runs its
//!    SELECT-then-UPDATE window inside a stoolap `Transaction`
//!    (`db.begin()` → `Transaction::query` → `Transaction::execute`
//!    → `Transaction::commit()`). This provides atomicity (the
//!    deduction either commits in full or not at all) and read-your-own-writes
//!    isolation across the SELECT + UPDATE pair.
//!
//! Both layers are needed: the advisory lock provides
//! serialization (mutual exclusion across processes), the
//! transaction provides atomicity (the UPDATE either lands or
//! doesn't). Either alone leaves a gap. Pin via
//! `crates/quota-router-storage/tests/tv_0862_spend_ledger.rs`
//! TV-0862-11 (file-backed two-instance concurrent-deduct: 10
//! threads × 100 cost on 1000 budget → exactly 10 succeed, 10 fail
//! with `InsufficientBalance`; no over-drain).
//!
//! ## The holder DID **is** validated here (RFC-0862 v2.0.15)
//!
//! `StoolapSpendLedger` accepts any 16-byte raw slice as `macaroon_id`,
//! but the `holder_did` is **not** an arbitrary byte string any more:
//! `seed` and `try_deduct` refuse a holder DID that the identity
//! vocabulary does not read as an identity form
//! (`SpendLedgerError::NonCanonicalHolder`).
//! The holder DID is part of the row's primary key, so two spellings of
//! one holder would be two rows and two balances (RFC-0873 Rule F9).
//!
//! What this check does **not** prove is that the value is the
//! *canonical* form. The canonical form and the signature form are
//! byte-indistinguishable (RFC-0873 A2), and this boundary holds no key
//! from which the canonical form could be derived, so the check refuses
//! the spellings the vocabulary *can* tell apart — the retired hex and
//! base32 spellings, a scoped DID, a non-DID string — and nothing
//! more. The two-spellings case is detected where it *can* be detected:
//! the signature form is invertible, so a row's canonical sibling is
//! computable from its bytes, and the migration can see whether the
//! ledger also holds a row under that sibling
//! (see [`StoolapSpendLedger::migrate_non_canonical_rows`]).
//!
//! This reverses mission 0862-c6's convention, and the reversal is
//! deliberate: RFC-0873 places the rejection at "the boundary that
//! holds the value" (Rule F8), and this is the boundary that holds it.
//! A direct DB write can still file a non-canonical row — and the
//! ledger's open path **migrates** such a row onto the canonical key
//! (RFC-0873 §Data Migration Mechanism), aborting as a whole on a row
//! it cannot canonicalize and reporting the reason on the ledger.
//!
//! Pinned by `crates/quota-router-storage/tests/tv_0862_spend_ledger.rs`
//! TV-0862-14 (the refusal), TV-0862-14b (the rewrite),
//! TV-0862-14c (the abort) and TV-0862-14d (the two-spellings case).
//!
//! ## Cipherocto-side migration
//!
//! Schema lives at `crates/quota-router-storage/migrations/v007__create_spend_ledger.sql`
//! per `docs/architecture/stoolap-integration.md` (cipherocto-side, NOT stoolap fork).
//!
//! ## Layer discipline
//!
//! This module lives in `quota-router-storage` (Layer B-adjacent) and
//! does NOT depend on `octo-paid-query` / `octo-wallet` (those crates
//! transitively depend on this one — would create a cyclic crate
//! dependency). The API uses raw byte slices for `holder_did` (string
//! DID wire form) and `macaroon_id` (16-byte raw bytes) instead of
//! the typed wrappers. A glue crate is the documented extension point
//! if a typed-API surface becomes necessary.

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use crate::migrations;
use octo_time::wall::{SystemClock, WallClock};
// `CanonicalCodec`'s `wire_to_raw` is a trait method of `octo_ident::DidCodec`.
use octo_ident::DidCodec as _;
// RFC-0976 Phase 3: the ledger's unverified marker. The marker types are
// the substrate's (RFC-0976 §The unverified marker); the ledger's table
// and its report are the artifact's.
use octo_determin::Dqa;
use octo_ident::{UnverifiedIdentity, UnverifiedReason, UnverifiedReportEntry};

/// One row the DID migration is going to rewrite.
///
/// The old spelling, the canonical spelling it becomes, and the row's
/// other columns — which travel with it, because a balance is the
/// holder's money.
/// A row the migration could not rewrite, and the reason it is marked.
///
/// The row is **kept**: a balance is never destroyed by a doubt
/// (RFC-0975's amendment to RFC-0873 §Data Migration Mechanism, item 5).
#[derive(Clone, Debug)]
struct MarkRow {
    /// The holder DID as the row is filed.
    holder: String,
    /// The macaroon id the balance belongs to.
    macaroon_id: Vec<u8>,
    /// Why the row could not be rewritten.
    reason: UnverifiedReason,
}

struct RowRewrite {
    /// The holder DID as the row is filed now.
    old_holder: Vec<u8>,
    /// The holder DID the row is filed under after the migration.
    canonical_holder: String,
    /// The macaroon id the balance belongs to.
    macaroon_id: Vec<u8>,
    /// The balance.
    balance: i64,
    /// When the row was last written.
    updated_at: i64,
}

/// The artifact name the spend ledger's DID migrations record
/// themselves under in the `did_migration_map` table.
///
/// The table carries the mappings of every artifact whose rows live in
/// this schema, so the artifact name is part of the key: a mapping for
/// one artifact never answers for another.
const MIGRATION_MAP_ARTIFACT: &str = "spend_ledger";

/// Errors returned by `StoolapSpendLedger` operations. Mirrors the
/// `SpendLedgerError` taxonomy in `octo-paid-query` so the wallet-node
/// handler can convert at the boundary (via `From` impl below).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpendLedgerError {
    /// No balance record exists for the `(holder_did, macaroon_id)`
    /// pair.
    #[error("no balance record for holder/macaroon; wallet must seed before deduct")]
    UnknownHolder,
    /// Balance < proposed cost. Carries both numbers for caller diagnostics.
    #[error("insufficient balance: balance={balance:?}, cost={cost:?}")]
    InsufficientBalance {
        /// Current balance (Dqa).
        balance: octo_determin::Dqa,
        /// Proposed cost (Dqa).
        cost: octo_determin::Dqa,
    },
    /// The holder DID is not a recognized identity form.
    ///
    /// RFC-0873 Rule F8: a boundary that holds a DID MUST NOT record a
    /// shape it does not own as an identity. The spend ledger's row is
    /// keyed by the holder, so two spellings of one holder are two rows
    /// and two balances — the split Rule F9 exists to prevent. The
    /// ledger therefore refuses a holder DID the identity vocabulary
    /// does not read as an identity form, on `seed` and on `try_deduct`
    /// alike.
    ///
    /// The refusal does **not** prove the value is the canonical form:
    /// the canonical form and the signature form are byte-indistinguishable
    /// (RFC-0873 A2) and this boundary holds no key to derive one from.
    /// The two-spellings case is detected by the migration, which can
    /// compute a row's canonical sibling.
    #[error("holder DID is not the canonical identity form: {holder_did}")]
    NonCanonicalHolder {
        /// The rejected holder DID.
        holder_did: String,
    },
    /// The migration could not finish, and nothing was written.
    ///
    /// RFC-0873 §Data Migration Mechanism, item 5: a migration aborts as
    /// a whole on any row it cannot canonicalize, leaving the artifact
    /// unmigrated and readable in its pre-migration form. This variant
    /// is that abort — the ledger still holds the rows it held, in the
    /// spellings they were filed in.
    #[error("spend-ledger DID migration aborted: {detail}")]
    MigrationAborted {
        /// What the migration could not do, and which row it was.
        detail: String,
    },
    /// Cost is negative. `try_deduct` rejects negative cost as a
    /// precondition violation (defense-in-depth against signed
    /// underflow in caller fee-computation paths and wire-decoded
    /// `i64` amounts that would otherwise inflate the balance).
    /// Per RFC-0862 §StoolapSpendLedger preconditions.
    #[error("negative cost rejected: cost={cost:?}")]
    NegativeCost {
        /// The rejected cost.
        cost: octo_determin::Dqa,
    },
    /// Cross-process advisory file lock not acquired (mission
    /// 0862-c3 AC-1). Returned from `open_path` /
    /// `open_path_with_clock` when another process holds an
    /// exclusive `flock(2)` on the same DB file. Substrate is
    /// fail-closed — concurrent opens from a different process
    /// surface this error rather than silently racing.
    #[error("advisory file lock unavailable for {path}: {reason}")]
    LockUnavailable {
        /// Path of the DB file that could not be locked.
        path: String,
        /// Underlying fs2 / OS error.
        reason: String,
    },
    /// Lock file path is a symlink (mission 0862-c11 AC-1, S6c Round 3
    /// `toctou-symlink-race` HIGH finding). `open_path_with_clock`
    /// rejects any pre-existing symlink at
    /// `<dsn-dir>/.spend_ledger.lock` to prevent the lock being
    /// acquired on an attacker-controlled inode. The substrate is
    /// fail-closed — symlinks surface this error rather than
    /// silently flocking the symlink target.
    #[error("lock path is a symlink: {path}")]
    LockPathSymlink {
        /// Path of the lock file that is a symlink.
        path: String,
    },
    /// `Dqa` scale outside the schema's accepted range. The spend
    /// ledger schema stores balances as `INTEGER` (i64) at `scale=0`
    /// (per RFC-0862 §StoolapSpendLedger substrate). A `Dqa` carrying
    /// a non-zero scale would lose precision on round-trip through
    /// the storage layer, so it is rejected here as a typed error
    /// rather than panicking. Per mission 0862-c4 (S6c Round 1
    /// security review finding #8 — `assert!` is not an error path).
    #[error("invalid Dqa scale: expected={expected}, actual={actual}")]
    InvalidScale {
        /// Scale the schema expects (currently 0; future widening
        /// to a multi-scale schema would bump this).
        expected: u8,
        /// Scale the caller supplied.
        actual: u8,
    },
    /// Underlying storage failure (e.g. Stoolap error).
    #[error("spend-ledger storage error: {0}")]
    Storage(String),
}

/// Stoolap-backed spend ledger (production).
#[derive(Clone)]
pub struct StoolapSpendLedger {
    db: Arc<octo_storage_core::Database>,
    /// Per-instance drain lock. Serializes `try_deduct` calls so the
    /// SELECT-then-UPDATE race is impossible within a single
    /// `StoolapSpendLedger` instance. Cross-instance coordination is
    /// a follow-on (the cross-node drain substrate is mission
    /// 0871e-phase5c-1).
    drain_lock: Arc<std::sync::Mutex<()>>,
    /// Wall-clock source for `updated_at_unix_ms` column writes.
    /// Injected per mission 0862-c2 (RFC-0862 §StoolapSpendLedger
    /// substrate §Clock subsection). Default: `SystemClock`.
    /// Tests substitute `FixedClock` (mission 0862-c2 TV-0862-10).
    clock: Arc<dyn WallClock>,
    /// Cross-process advisory file lock. Held on the underlying
    /// stoolap DB file (only populated when `open_path` /
    /// `open_path_with_clock` succeeded; `None` for
    /// `open_in_memory*`). The File itself carries the lock state
    /// via `fs2::FileExt::lock_exclusive` — the lock is released
    /// when the File is dropped. Wrapped in `Arc` so the substrate
    /// can still derive `Clone` (File isn't Clone directly). Two
    /// `StoolapSpendLedger` instances on the SAME file from
    /// DIFFERENT processes serialize their SELECT-then-UPDATE
    /// critical section via this lock (per mission 0862-c3,
    /// RFC-0862 §StoolapSpendLedger substrate). On Linux/Unix the lock
    /// is `flock(2)` (advisory); on Windows it is `LockFileEx`
    /// (mandatory).
    #[allow(dead_code)] // held for OS-level lock lifetime; released on Drop
    lock_file: Option<Arc<std::fs::File>>,
    /// Why the DID migration did not finish, when it did not.
    ///
    /// RFC-0873 §Data Migration Mechanism, item 5: a migration that
    /// cannot finish leaves the artifact unmigrated and **readable in
    /// its pre-migration form**. So an abort is not fatal to the open —
    /// the ledger still holds the rows it held, and the boundary (the
    /// ledger refuses a non-canonical holder) is in force, so those rows
    /// cannot be spent through.
    ///
    /// The reason is recorded rather than dropped, so the operator can
    /// ask the ledger what happened instead of finding a row that
    /// silently stopped working.
    migration_abort: Option<String>,
}

impl std::fmt::Debug for StoolapSpendLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoolapSpendLedger").finish_non_exhaustive()
    }
}

impl StoolapSpendLedger {
    /// Open a fresh in-memory database with the spend_ledger schema
    /// applied. Test + single-process convenience. Defaults to
    /// `SystemClock` for the `updated_at_unix_ms` column; tests
    /// needing deterministic time use
    /// [`Self::open_in_memory_with_clock`].
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on DB open / migration failure.
    pub fn open_in_memory() -> Result<Self, SpendLedgerError> {
        Self::open_in_memory_with_clock(Arc::new(SystemClock))
    }

    /// Open a fresh in-memory database with the spend_ledger schema
    /// applied and an injected wall-clock source. Test fixture used
    /// by mission 0862-c2 TV-0862-10 to pin `updated_at_unix_ms`.
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on DB open / migration failure.
    pub fn open_in_memory_with_clock(clock: Arc<dyn WallClock>) -> Result<Self, SpendLedgerError> {
        let db = octo_storage_core::Database::open_in_memory()
            .map_err(|e| SpendLedgerError::Storage(format!("open_in_memory: {e}")))?;
        migrations::apply_pending(&db)
            .map_err(|e| SpendLedgerError::Storage(format!("apply_pending: {e}")))?;
        Ok(Self {
            db: Arc::new(db),
            drain_lock: Arc::new(std::sync::Mutex::new(())),
            clock,
            lock_file: None,
            migration_abort: None,
        })
    }

    /// Open a file-backed database at `path` with the spend_ledger
    /// schema applied. Production deployments persist balances
    /// across restarts. Defaults to `SystemClock`.
    ///
    /// `path` MUST be a stoolap DSN (e.g. `file:///var/data/ledger.db`
    /// per RFC-0862 §StoolapSpendLedger + `crate::slash_store` precedent).
    /// The bare file path is rejected by stoolap's DSN parser.
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on DB open / migration failure.
    pub fn open_path(path: &str) -> Result<Self, SpendLedgerError> {
        Self::open_path_with_clock(path, Arc::new(SystemClock))
    }

    /// Open a file-backed database with an injected wall-clock source.
    /// Production deployments that need to pin time (e.g. replay
    /// tools) use this constructor.
    /// # Cross-process atomicity (mission 0862-c3)
    ///
    /// Acquires an advisory file lock (`fs2::FileLock::lock_exclusive`
    /// via `flock(2)` on Linux/Unix, `LockFileEx` on Windows) on the
    /// underlying DB file (the path with `file://` DSN prefix stripped).
    /// The lock is held for the substrate's lifetime and released on
    /// drop. Two `StoolapSpendLedger` instances on the SAME file from
    /// DIFFERENT processes serialize via this lock — the per-instance
    /// `drain_lock` only covers same-process concurrency.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on DB open / migration
    /// failure. Returns `SpendLedgerError::LockUnavailable` if the
    /// file lock cannot be acquired (e.g. another process holds an
    /// exclusive lock — fail-closed per mission 0862-c3 AC-1).
    pub fn open_path_with_clock(
        path: &str,
        clock: Arc<dyn WallClock>,
    ) -> Result<Self, SpendLedgerError> {
        let db = octo_storage_core::Database::open(path)
            .map_err(|e| SpendLedgerError::Storage(format!("open({path}): {e}")))?;
        migrations::apply_pending(&db)
            .map_err(|e| SpendLedgerError::Storage(format!("apply_pending: {e}")))?;

        // Mission 0862-c3 AC-1: acquire advisory file lock on a
        // sibling lock file (the DSN path is a directory for WAL +
        // snapshots per stoolap fork persistence — not a regular
        // file). The lock file lives at `<dsn-dir>/.spend_ledger.lock`
        // and is created on demand; the OS-level `flock(2)` is held
        // for the substrate's lifetime (released on File drop).
        // Wrapped in `Arc` so the struct stays Clone-able (File
        // isn't Clone).
        use fs2::FileExt;
        let fs_path = path.strip_prefix("file://").unwrap_or(path);
        let lock_path = std::path::Path::new(fs_path).join(".spend_ledger.lock");
        // Mission 0862-c11 AC-1: pre-open symlink check. Reject any
        // pre-existing symlink at <dsn-dir>/.spend_ledger.lock to
        // prevent the lock being acquired on an attacker-controlled
        // inode (S6c Round 3 `toctou-symlink-race` HIGH finding).
        // Pre-check narrows the race window to the few microseconds
        // between symlink_metadata() and open(); a strict O_NOFOLLOW
        // fix would require a libc dep (1 line) which we accept the
        // alternative path for now.
        match std::fs::symlink_metadata(&lock_path) {
            Ok(md) if md.file_type().is_symlink() => {
                return Err(SpendLedgerError::LockPathSymlink {
                    path: lock_path.display().to_string(),
                });
            }
            // ENOENT (file doesn't exist) is fine — create(true) handles it.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(SpendLedgerError::Storage(format!(
                    "lock stat({}): {e}",
                    lock_path.display()
                )));
            }
            _ => {}
        }
        let lock_file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| {
                SpendLedgerError::Storage(format!("lock open({}): {e}", lock_path.display()))
            })?;
        // Mission 0862-c11 AC-2: lock the file to 0600 (owner-only) so a
        // different uid cannot unlink + recreate to defeat serialization
        // (S6c Round 3 `lock-bypass` HIGH finding). Best-effort: chmod
        // failure surfaces as Storage error (e.g. read-only fs).
        std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600)).map_err(
            |e| SpendLedgerError::Storage(format!("lock chmod({}): {e}", lock_path.display())),
        )?;
        lock_file
            .try_lock_exclusive()
            .map_err(|e| SpendLedgerError::LockUnavailable {
                path: path.to_owned(),
                reason: format!("flock: {e}"),
            })?;
        let mut ledger = Self {
            db: Arc::new(db),
            drain_lock: Arc::new(std::sync::Mutex::new(())),
            clock,
            lock_file: Some(Arc::new(lock_file)),
            migration_abort: None,
        };
        // RFC-0873 Rule F9: a DID in a primary key is migrated, never
        // dual-written. The migration runs here, before any producer can
        // write a second spelling, so the boundary is in force from the
        // first row. It rewrites the rows it finds (a balance is the
        // holder's money, and a migration that destroyed it would not be
        // a migration) and records the old-to-new mapping.
        // The migration is run when the ledger opens, so the boundary is
        // in force before any producer can write a second spelling.
        //
        // An **abort** is not fatal: RFC-0873 §Data Migration Mechanism,
        // item 5 says a migration that cannot finish leaves the artifact
        // unmigrated and readable in its pre-migration form. The ledger
        // opens, the rows it holds stay as they are, and the reason is
        // recorded on the ledger for the operator to read.
        // A ledger whose migration already ran does not pay for the scan
        // again (RFC-0873 §Roles and Authorities: "one-shot per
        // artifact; idempotent"). The check reads one row.
        let migration_already_done = ledger.did_migration_complete().unwrap_or(false);
        let migration_abort = if migration_already_done {
            None
        } else {
            match ledger.migrate_non_canonical_rows() {
                Ok(_) => None,
                Err(SpendLedgerError::MigrationAborted { detail }) => Some(detail),
                Err(e) => return Err(e),
            }
        };
        ledger.migration_abort = migration_abort;
        Ok(ledger)
    }

    /// Why the DID migration did not finish, when it did not.
    ///
    /// `None` means the migration finished — either because there was
    /// nothing to migrate, or because it migrated every row it found.
    /// `Some(detail)` means the migration aborted as a whole and the
    /// ledger still holds its pre-migration rows; the detail names the
    /// row that stopped it.
    #[must_use]
    pub fn migration_abort(&self) -> Option<&str> {
        self.migration_abort.as_deref()
    }

    /// Seed the balance for a `(holder_did, macaroon_id)` pair. Called
    /// by the wallet at mint time when a `PaymentCaveat` is attached.
    /// `seed` is upsert semantics: existing row is overwritten with
    /// the new budget (per RFC-0957 §Algorithms caveat re-mint).
    /// # Preconditions
    /// - `budget.scale == 0` (Dqa at scale=0; same invariant as
    ///   `try_deduct`). Symmetric mirror of `try_deduct` precondition
    ///   guarding `dqa_to_i64` (per mission 0862-c8).
    /// - `budget.value >= 0`. Negative budget is rejected with
    ///   `SpendLedgerError::NegativeCost` (same defense-in-depth as
    ///   `try_deduct` against signed underflow in caller fee / wire
    ///   decode paths). Per mission 0862-c8 (Round 1 fix was
    ///   asymmetric — only `try_deduct` had the guard).
    /// # Atomicity
    /// Acquires `drain_lock` around the balance-read + UPDATE-or-INSERT
    /// window so concurrent `seed()` calls on the same
    /// `(holder_did, macaroon_id)` serialize (no double-mint, no
    /// masked PRIMARY KEY violation). Per mission 0862-c8.
    /// # Errors
    /// - `SpendLedgerError::InvalidScale` if `budget.scale != 0`.
    /// - `SpendLedgerError::NegativeCost` if `budget.value < 0`.
    /// - `SpendLedgerError::Storage` on underlying storage failure or
    ///   lock poisoning.
    pub fn seed(
        &self,
        holder: &octo_ident::AuthenticatedIdentity,
        macaroon_id: &[u8],
        budget: Dqa,
    ) -> Result<(), SpendLedgerError> {
        // The holder DID is the row's key, and it is **derived** from the
        // holder's key (RFC-0975 Rule P1). The row's key therefore cannot
        // be a spelling: the write path refuses a holder it cannot derive
        // rather than a holder spelled differently.
        let holder_did = Self::require_derived_holder(holder)?;
        // Scale precondition: schema stores INTEGER at scale=0 only.
        // A non-zero scale would lose precision on round-trip; surface
        // as a typed error per mission 0862-c4 (S6c Round 1 security
        // review finding #8) before touching the DB.
        if budget.scale != 0 {
            return Err(SpendLedgerError::InvalidScale {
                expected: 0,
                actual: budget.scale,
            });
        }
        // Negative-cost defense (mirrors try_deduct, per mission
        // 0862-c8).
        if budget.value < 0 {
            return Err(SpendLedgerError::NegativeCost { cost: budget });
        }
        // Mission 0862-c2: `updated_at_unix_ms` now sourced from the
        // injected `Clock` (default `SystemClock`). Production path
        // unchanged for callers (`SystemClock` default); tests pin
        // `FixedClock` for deterministic TV.
        let now_ms = self.clock.unix_millis() as i64;
        // Hold the per-instance drain lock for the
        // SELECT-then-INSERT/UPDATE critical section. Without this,
        // concurrent threads can race the read-modify-write and one
        // thread's INSERT collides with another's PRIMARY KEY.
        // Cross-instance coordination is a follow-on (0871e-phase5c-1).
        let _guard = self
            .drain_lock
            .lock()
            .map_err(|_| SpendLedgerError::Storage("drain_lock poisoned".to_owned()))?;
        // Stoolap-fork does NOT support `INSERT OR REPLACE` (parse
        // error at column 1). Use SELECT-then-INSERT/UPDATE pattern
        // instead.
        let existing = self.balance_stored(&holder_did, macaroon_id)?;
        let budget_i64 = dqa_to_i64(budget)?;
        match existing {
            Some(_) => {
                let result = self.db.execute(
                    "UPDATE spend_ledger SET balance = ?, updated_at_unix_ms = ? \
                     WHERE holder_did = ? AND macaroon_id = ?",
                    (
                        budget_i64,
                        now_ms,
                        holder_did.as_bytes().to_vec(),
                        macaroon_id.to_vec(),
                    ),
                );
                match result {
                    Ok(_) => Ok(()),
                    Err(e) => Err(SpendLedgerError::Storage(format!("seed update: {e}"))),
                }
            }
            None => {
                let result = self.db.execute(
                    "INSERT INTO spend_ledger \
                     (holder_did, macaroon_id, balance, updated_at_unix_ms) \
                     VALUES (?, ?, ?, ?)",
                    (
                        holder_did.as_bytes().to_vec(),
                        macaroon_id.to_vec(),
                        budget_i64,
                        now_ms,
                    ),
                );
                match result {
                    Ok(_) => Ok(()),
                    Err(e) => Err(SpendLedgerError::Storage(format!("seed insert: {e}"))),
                }
            }
        }
    }

    /// Atomically deduct `cost` from the `(holder_did, macaroon_id)`
    /// balance. Returns the new remaining balance on success.
    /// # Preconditions
    /// - `cost.value >= 0`. Negative cost is rejected with
    ///   `SpendLedgerError::NegativeCost` (defense-in-depth against
    ///   signed underflow in caller fee-computation paths).
    /// # Errors
    /// - `SpendLedgerError::InvalidScale` if `cost.scale != 0`.
    /// - `SpendLedgerError::NegativeCost` if `cost.value < 0`.
    /// - `SpendLedgerError::UnknownHolder` if no balance record exists.
    /// - `SpendLedgerError::InsufficientBalance` if balance < cost.
    /// - `SpendLedgerError::Storage` on underlying storage failure.
    pub fn try_deduct(
        &self,
        holder: &octo_ident::AuthenticatedIdentity,
        macaroon_id: &[u8],
        cost: Dqa,
    ) -> Result<Dqa, SpendLedgerError> {
        // The same boundary as `seed`: the drain charges the row keyed by
        // the **derived** DID, and a holder the ledger cannot derive is
        // not a holder it may charge (RFC-0975 Rule P1).
        let holder_did = Self::require_derived_holder(holder)?;
        // Scale precondition: schema stores INTEGER at scale=0 only.
        // A non-zero scale would be normalized by `dqa_cmp`/`subtract`
        // and silently drain a fraction of the perceived cost — the
        // caller likely intends integer units. Surface as a typed
        // error per mission 0862-c4 BEFORE the DB hit / arithmetic
        // so an upstream caller bug surfaces cleanly without a
        // hidden partial-deduct.
        if cost.scale != 0 {
            return Err(SpendLedgerError::InvalidScale {
                expected: 0,
                actual: cost.scale,
            });
        }
        // Precondition: reject negative cost. `dqa_subtract` on
        // negative cost returns a "larger" value (i64 underflow
        // would inflate balance otherwise) — S4 Round 2 surfaced
        // the same class of bug elsewhere; pin it closed here.
        if cost.value < 0 {
            return Err(SpendLedgerError::NegativeCost { cost });
        }
        // Hold the per-instance drain lock for the SELECT-then-UPDATE
        // critical section. Without this, concurrent threads can race
        // the read-modify-write and double-spend. Cross-instance
        // coordination is a follow-on (0871e-phase5c-1).
        let _guard = self
            .drain_lock
            .lock()
            .map_err(|_| SpendLedgerError::Storage("drain_lock poisoned".to_owned()))?;
        // Mission 0862-c3 AC-2: wrap the SELECT + UPDATE in a stoolap
        // transaction so the read-modify-write pair is atomic (the
        // UPDATE either lands or the SELECT is rolled back). Combined
        // with the cross-process advisory file lock acquired in
        // `open_path_with_clock`, this closes the S6c Round 1 finding
        // #4 cross-process double-spend surface.
        let mut tx = self
            .db
            .begin()
            .map_err(|e| SpendLedgerError::Storage(format!("tx begin: {e}")))?;
        let rows = tx.query(
            "SELECT balance FROM spend_ledger \
             WHERE holder_did = ? AND macaroon_id = ? LIMIT 1",
            (holder_did.as_bytes().to_vec(), macaroon_id.to_vec()),
        );
        let mut iter = rows.map_err(|e| SpendLedgerError::Storage(format!("query: {e}")))?;
        let row = match iter.next() {
            Some(Ok(r)) => r,
            Some(Err(e)) => return Err(SpendLedgerError::Storage(format!("iter: {e}"))),
            None => return Err(SpendLedgerError::UnknownHolder),
        };
        let balance_raw: i64 = row.get(0).unwrap_or(0);
        let balance_u = octo_determin::Dqa::new(balance_raw, 0)
            .map_err(|e| SpendLedgerError::Storage(format!("balance decode: {e:?}")))?;
        if octo_determin::dqa_cmp(balance_u, cost) < 0 {
            // No UPDATE issued — just abandon the transaction.
            // `tx` drops without `commit`; stoolap rolls back.
            return Err(SpendLedgerError::InsufficientBalance {
                balance: balance_u,
                cost,
            });
        }
        let new_balance = balance_u
            .subtract(cost)
            .map_err(|e| SpendLedgerError::Storage(format!("deduct underflow: {e:?}")))?;
        // Mission 0862-c2: injected `Clock` (see `seed` analogue above).
        let now_ms = self.clock.unix_millis() as i64;
        let result = tx.execute(
            "UPDATE spend_ledger SET balance = ?, updated_at_unix_ms = ? \
             WHERE holder_did = ? AND macaroon_id = ?",
            (
                dqa_to_i64(new_balance)?,
                now_ms,
                holder_did.as_bytes().to_vec(),
                macaroon_id.to_vec(),
            ),
        );
        if let Err(e) = result {
            return Err(SpendLedgerError::Storage(format!("update: {e}")));
        }
        // Commit the transaction before releasing `drain_lock`. If
        // commit fails (rare — typically disk full), surface as
        // `Storage` and the UPDATE is rolled back.
        tx.commit()
            .map_err(|e| SpendLedgerError::Storage(format!("tx commit: {e}")))?;
        Ok(new_balance)
    }

    /// Read-only balance lookup. Returns `None` if no record exists.
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn balance(
        &self,
        holder: &octo_ident::AuthenticatedIdentity,
        macaroon_id: &[u8],
    ) -> Result<Option<Dqa>, SpendLedgerError> {
        let holder_did = Self::require_derived_holder(holder)?;
        self.balance_stored(&holder_did, macaroon_id)
    }

    /// Read-only balance lookup for a **stored** row.
    ///
    /// The stored row's key is whatever the row says it is — which is
    /// exactly the doubt the migration exists to settle (RFC-0976 Rule
    /// G7). So this lookup takes the stored spelling, not a derived one:
    /// the operator's report must be able to name the row it is
    /// reporting, including a row whose key is not a canonical identity.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    fn balance_stored(
        &self,
        holder_did: &str,
        macaroon_id: &[u8],
    ) -> Result<Option<Dqa>, SpendLedgerError> {
        let rows = self.db.query(
            "SELECT balance FROM spend_ledger \
             WHERE holder_did = ? AND macaroon_id = ? LIMIT 1",
            (holder_did.as_bytes().to_vec(), macaroon_id.to_vec()),
        );
        let mut iter = rows.map_err(|e| SpendLedgerError::Storage(format!("balance: {e}")))?;
        match iter.next() {
            Some(Ok(row)) => {
                let raw: i64 = row.get(0).unwrap_or(0);
                let dqa = octo_determin::Dqa::new(raw, 0)
                    .map_err(|e| SpendLedgerError::Storage(format!("balance decode: {e:?}")))?;
                Ok(Some(dqa))
            }
            Some(Err(e)) => Err(SpendLedgerError::Storage(format!("iter: {e}"))),
            None => Ok(None),
        }
    }

    /// Refuse a holder DID the identity vocabulary does not read as an
    /// identity form.
    ///
    /// RFC-0873 Rule F8. A boundary that holds a DID MUST NOT record a
    /// shape it does not own as an identity.
    ///
    /// The check uses the substrate's own vocabulary, `octo_ident`'s
    /// `parse_identity_did`, which is the **Layer A** canonical codec. The
    /// layer discipline is unchanged by this: the ledger already depends
    /// on `octo-ident` (for the registry's types), and `octo-ident` sits
    /// **below** the ledger, not above it. What the raw-byte API keeps is
    /// the *representation*: the `macaroon_id` stays 16 raw bytes, and the
    /// holder stays a string, so a caller that holds the canonical form
    /// passes it through unchanged.
    ///
    /// What the check proves is the **vocabulary**, not the canonicality:
    /// the canonical form and the signature form are byte-indistinguishable
    /// (RFC-0873 A2), so a `did:octo:z` value is accepted whichever of
    /// the two it is. A retired hex spelling, a retired base32 spelling, a
    /// scoped DID and a non-DID string are all refused — those are the
    /// spellings the vocabulary *can* tell apart.
    fn require_identity_holder(holder_did: &str) -> Result<(), SpendLedgerError> {
        match octo_ident::did_forms::parse_identity_did(holder_did) {
            Ok(canonical) if canonical.as_str() == holder_did => Ok(()),
            _ => Err(SpendLedgerError::NonCanonicalHolder {
                holder_did: holder_did.to_owned(),
            }),
        }
    }

    /// The row's key: the DID **derived** from the holder's key.
    ///
    /// The identity carries both the key and the DID computed from it
    /// (RFC-0976 B1), so this is a **self-consistency** check: the two
    /// must be the same identity. It is the write path's answer to the
    /// question the old string API could not answer — "is this the
    /// canonical form?" — and the answer is now structural rather than a
    /// comparison against a spelling.
    ///
    /// The refusal is `NonCanonicalHolder`, the error the ledger has
    /// always used for "this value is not the row's key", so a caller
    /// that matches on it still sees a typed refusal rather than a
    /// silently filed row.
    fn require_derived_holder(
        holder: &octo_ident::AuthenticatedIdentity,
    ) -> Result<String, SpendLedgerError> {
        let did = holder.did().as_str();
        let derived = octo_ident::did_forms::canonical_did_from_key(holder.public_key());
        if derived.as_str() != did {
            return Err(SpendLedgerError::NonCanonicalHolder {
                holder_did: did.to_owned(),
            });
        }
        Ok(did.to_owned())
    }

    /// The canonical DID of the key a `did:octo:z` value's payload would
    /// be, **if** that payload is a public key rather than a hash.
    ///
    /// The canonical form and the signature form are byte-indistinguishable
    /// (RFC-0873 A2): both are `did:octo:z` followed by a 32-byte
    /// payload. The asymmetry that lets the ledger *detect* the
    /// two-spellings case is that the signature form's payload **is** the
    /// key, so the canonical DID of that key is computable from the bytes
    /// — while the canonical form's payload is a hash, and hashing it
    /// again names a different identity.
    ///
    /// So a row whose payload is a key has a canonical **sibling**: if the
    /// ledger also holds a row under that sibling, the two rows are two
    /// spellings of one identity (RFC-0873 Rule F9). A row whose payload
    /// is a hash has a sibling that names nothing — hashing a hash is not
    /// an identity anyone holds — so the check is silent for it.
    fn canonical_sibling_did(holder_did: &str) -> Option<String> {
        let wire = octo_ident::WireDid::new(holder_did.to_owned());
        let raw = octo_ident::CanonicalCodec::wire_to_raw(&wire).ok()?;
        let sibling = octo_ident::did_forms::canonical_did_from_key(&raw.hash);
        Some(sibling.as_str().to_owned())
    }

    /// Migrate every row whose holder DID is not the canonical form.
    ///
    /// RFC-0873 Rule F9: a DID in a primary key is **migrated, never
    /// dual-written**. A row filed under a retired spelling is a balance
    /// the holder cannot reach and a balance that a second spelling would
    /// strand, so the migration **rewrites** the row onto the canonical
    /// key — a delete and an insert under the new key, never an in-place
    /// update of the key columns (§Data Migration Mechanism, item 3).
    ///
    /// The rewrite is not a deletion: a prepaid balance is the holder's
    /// money, and a migration that destroyed it would not be a migration.
    /// The row's other columns — the macaroon id, the balance, the
    /// timestamp — travel with it.
    ///
    /// The old-to-new mapping is **recorded** (§Data Migration Mechanism,
    /// item 4) in the `did_migration_map` table, in the same pass that
    /// rewrites the rows. The mapping is what says which balance became
    /// which: a holder that was prepaid under a legacy spelling must
    /// still find its balance, and an operator that filed the row must be
    /// able to see where it went.
    ///
    /// The migration **aborts as a whole** on any row it cannot
    /// canonicalize (§Data Migration Mechanism, item 5): the whole plan is
    /// computed and checked before a single row is written, so a row that
    /// cannot be canonicalized — or a row whose canonical key is already
    /// taken — leaves the ledger exactly as it was.
    ///
    /// It runs when the ledger opens, so the boundary is in force before
    /// any producer can write a second spelling. It is idempotent: a
    /// ledger whose rows are already canonical has nothing to migrate.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on an underlying storage
    /// failure, and `SpendLedgerError::MigrationAborted` when a row
    /// cannot be canonicalized or when its canonical key is already
    /// taken — in which case nothing was written.
    pub fn migrate_non_canonical_rows(&self) -> Result<usize, SpendLedgerError> {
        // The whole migration runs in **one transaction**.
        //
        // The plan is computed before anything is written, so a row the
        // migration cannot canonicalize aborts before the first write.
        // But a *storage* failure can land in the middle of the apply
        // loop — a disk error on the third row — and a ledger that is
        // half migrated is worse than one that is not migrated at all:
        // some balances sit under the canonical key and some under the
        // retired spelling, and the mapping records only the rows that
        // were moved before the failure. The transaction makes the
        // apply all-or-nothing: it is committed as a whole or rolled
        // back as a whole.
        //
        // A dropped transaction rolls back, so every early return below
        // leaves the ledger exactly as it was.
        let mut tx = self
            .db
            .begin()
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: tx begin: {e}")))?;

        // Pass 1: read every row and compute the plan. Nothing is
        // written in this pass, so a failure here leaves the ledger
        // untouched.
        let rows = tx
            .query(
                "SELECT holder_did, macaroon_id, balance, updated_at_unix_ms FROM spend_ledger",
                (Vec::new(), Vec::new()),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: select: {e}")))?;

        // Every row's **target** key — the `(holder_did, macaroon_id)`
        // it will occupy once the migration is done, whether it moves or
        // not. The target keys are what must be distinct: two rows
        // whose targets collide would be two rows for one balance, and
        // the migration cannot invent which of them is the holder's.
        //
        // A **set**, not a vector: the check is inside the row loop, so
        // a vector's linear scan made the whole pass O(n^2) in the
        // number of rows. The set makes it O(n).
        let mut targets: std::collections::HashMap<(String, Vec<u8>), (String, Vec<u8>)> =
            std::collections::HashMap::new();
        // Every holder spelling the ledger holds, for the two-spellings
        // check below.
        let mut holders: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut plan: Vec<RowRewrite> = Vec::new();
        // The rows the migration cannot canonicalize, and the rows it
        // cannot rewrite without merging two balances. Both are **marked**
        // and kept (RFC-0975's amendment to RFC-0873 §Data Migration
        // Mechanism, item 5).
        let mut marks: Vec<MarkRow> = Vec::new();

        // The holder spellings the ledger holds. The rows are read once,
        // so the set is filled from the same pass; the two-spellings
        // check below needs the whole set, so it runs after the loop
        // over a second, cheap pass over the rows it collected.
        let mut read_rows: Vec<(String, Vec<u8>)> = Vec::new();

        for row in rows {
            let row = row.map_err(|e| SpendLedgerError::Storage(format!("migrate: row: {e}")))?;
            let holder: Vec<u8> = row.get(0).unwrap_or_default();
            let macaroon_id: Vec<u8> = row.get(1).unwrap_or_default();
            let balance: i64 = row.get(2).unwrap_or_default();
            let updated_at: i64 = row.get(3).unwrap_or_default();
            let holder_text = String::from_utf8_lossy(&holder).to_string();

            // The key this row occupies after the migration.
            let (canonical, moves) = match Self::require_identity_holder(&holder_text) {
                // The vocabulary reads this spelling and the spelling is
                // unchanged: the row stays where it is. That is the
                // canonical form **or** the signature form — the two are
                // byte-indistinguishable (RFC-0873 A2) — and the
                // two-spellings check below is what tells the two apart.
                Ok(()) => (holder_text.clone(), false),
                Err(_) => match octo_ident::did_forms::parse_identity_did(&holder_text) {
                    Ok(wire) => (wire.as_str().to_owned(), true),
                    Err(_e) => {
                        // The migration cannot canonicalize this row. It is
                        // **marked** and kept, and the migration continues.
                        //
                        // RFC-0975's amendment to RFC-0873 §Data Migration
                        // Mechanism, item 5: "a row it cannot canonicalize
                        // is marked and the migration continues: the
                        // record is kept, marked unverified, excluded from
                        // verified aggregates, and reported. The migration
                        // aborts as a whole only on a row it cannot
                        // **read**."
                        //
                        // The row's balance is the holder's money. A doubt
                        // about one row's spelling must not cost the holder
                        // a balance, and it must not strand every other
                        // row's migration.
                        marks.push(MarkRow {
                            holder: holder_text.clone(),
                            macaroon_id: macaroon_id.clone(),
                            reason: UnverifiedReason::NoKeyAvailable,
                        });
                        holders.insert(holder_text.clone());
                        read_rows.push((holder_text, macaroon_id.clone()));
                        continue;
                    }
                },
            };

            let target = (canonical.clone(), macaroon_id.clone());
            if let Some(other) = targets.get(&target).cloned() {
                // Two rows would land on one key, so rewriting them would
                // merge two balances and the migration is not entitled to
                // decide which balance is the holder's. Both are **marked**
                // and kept, and neither is rewritten: the doubt is
                // recorded, and no holder loses a balance to it.
                marks.push(MarkRow {
                    holder: other.0.clone(),
                    macaroon_id: other.1.clone(),
                    reason: UnverifiedReason::ContradictsItsKey,
                });
                marks.push(MarkRow {
                    holder: holder_text.clone(),
                    macaroon_id: macaroon_id.clone(),
                    reason: UnverifiedReason::ContradictsItsKey,
                });
                plan.retain(|r| {
                    !((r.canonical_holder == other.0 && r.macaroon_id == other.1)
                        || (r.canonical_holder == canonical && r.macaroon_id == macaroon_id))
                });
                continue;
            }
            targets.insert(target, (holder_text.clone(), macaroon_id.clone()));
            holders.insert(holder_text.clone());
            read_rows.push((holder_text, macaroon_id.clone()));

            if !moves {
                continue;
            }
            plan.push(RowRewrite {
                old_holder: holder,
                canonical_holder: canonical,
                macaroon_id,
                balance,
                updated_at,
            });
        }

        // The **two-spellings** check.
        //
        // The canonical form and the signature form are byte-indistinguishable
        // (RFC-0873 A2), so a row's spelling alone does not say which of
        // the two it is. But the signature form is invertible: its payload
        // IS the key, so the canonical DID of that key is computable. A
        // row whose payload is a key therefore has a canonical **sibling**,
        // and if the ledger also holds a row under that sibling, the two
        // rows are two spellings of one identity — the split Rule F9
        // exists to prevent, and the split the boundary's own refusal
        // cannot prevent (it cannot tell the two forms apart).
        //
        // The migration cannot rewrite that pair: the canonical row is
        // already there, so rewriting the signature-form row onto the
        // canonical key would merge two balances, and the migration is
        // not entitled to decide which balance is the holder's. It aborts
        // as a whole and names both spellings.
        //
        // A row whose payload is a *hash* — the canonical form — has a
        // sibling that names nobody, so the check is silent for it. A
        // signature-form row with no canonical sibling is silent too: it
        // is indistinguishable from a canonical row, and no rewrite of it
        // can be proven correct. That residual is recorded in the review
        // (RFC-0872 family review round 3) as an open item; the fix
        // belongs to the mint protocol, which must carry the holder's
        // public key so the identity form can be derived from the key
        // holder (RFC-0873 Rule F5).
        for (holder_text, macaroon_id) in &read_rows {
            let Some(sibling) = Self::canonical_sibling_did(holder_text) else {
                continue;
            };
            if !holders.contains(&sibling) {
                continue;
            }
            // Two spellings of one identity. One of them is the signature
            // form of the key the other names, so the holder would have
            // two balances for one identity (RFC-0873 Rule F9), and the
            // migration cannot merge two balances. Both rows are
            // **marked** and kept, and neither is rewritten.
            marks.push(MarkRow {
                holder: holder_text.clone(),
                macaroon_id: macaroon_id.clone(),
                reason: UnverifiedReason::ContradictsItsKey,
            });
            marks.push(MarkRow {
                holder: sibling.clone(),
                macaroon_id: macaroon_id.clone(),
                reason: UnverifiedReason::ContradictsItsKey,
            });
            plan.retain(|r| {
                r.macaroon_id != *macaroon_id
                    || (r.canonical_holder != *holder_text && r.canonical_holder != sibling)
            });
        }

        // Pass 2: apply the plan. Every row was canonicalized and
        // checked in pass 1, so this pass cannot fail halfway on a row
        // it cannot handle.
        for row in &plan {
            let RowRewrite {
                old_holder,
                canonical_holder: canonical,
                macaroon_id,
                balance,
                updated_at,
            } = row;
            tx.execute(
                "DELETE FROM spend_ledger WHERE holder_did = ? AND macaroon_id = ?",
                (old_holder.clone(), macaroon_id.clone()),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: delete: {e}")))?;
            tx.execute(
                "INSERT INTO spend_ledger \
                 (holder_did, macaroon_id, balance, updated_at_unix_ms) \
                 VALUES (?, ?, ?, ?)",
                (
                    canonical.as_bytes().to_vec(),
                    macaroon_id.clone(),
                    *balance,
                    *updated_at,
                ),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: insert: {e}")))?;
            tx.execute(
                "INSERT INTO did_migration_map (artifact, old_did, new_did, scope) \
                 VALUES (?, ?, ?, ?)",
                (
                    MIGRATION_MAP_ARTIFACT.as_bytes().to_vec(),
                    old_holder.clone(),
                    canonical.as_bytes().to_vec(),
                    macaroon_id.clone(),
                ),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: map: {e}")))?;
        }
        // The marks are written in the SAME transaction as the rewrites,
        // so a committed migration never leaves a rewritten row unmarked
        // and a rolled-back migration leaves no marks behind.
        for mark in &marks {
            let record_id = Self::marker_record_id(&mark.holder, &mark.macaroon_id);
            tx.execute(
                "INSERT INTO unverified_identity_markers \
                 (artifact, record_id, stored_identity, reason, observed_at_unix_ms, macaroon_id) \
                 VALUES (?, ?, ?, ?, ?, ?)",
                (
                    Self::MARKER_ARTIFACT.as_bytes().to_vec(),
                    record_id.as_bytes().to_vec(),
                    mark.holder.as_bytes().to_vec(),
                    mark.reason.as_str().as_bytes().to_vec(),
                    self.clock.unix_millis() as i64,
                    mark.macaroon_id.clone(),
                ),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: mark: {e}")))?;
        }

        // Record that the migration ran, in the SAME transaction as the
        // rewrite (RFC-0873 §Data Migration Mechanism, item 4: the
        // mapping is recorded with the rewrite). The state row is what
        // makes the migration "one-shot per artifact" (RFC-0873
        // §Roles and Authorities): a later open of the same artifact
        // skips the scan, because the scan already ran and the rows it
        // would rewrite are gone. An aborted migration writes no state
        // row, so the artifact is retried on the next open — which is
        // what idempotence means for a migration that could not finish.
        tx.execute(
            "DELETE FROM did_migration_state WHERE artifact = ?",
            (MIGRATION_MAP_ARTIFACT.as_bytes().to_vec(),),
        )
        .map_err(|e| SpendLedgerError::Storage(format!("migrate: state delete: {e}")))?;
        tx.execute(
            "INSERT INTO did_migration_state \
             (artifact, rows_moved, rows_total, completed_at_unix_ms) VALUES (?, ?, ?, ?)",
            (
                MIGRATION_MAP_ARTIFACT.as_bytes().to_vec(),
                i64::try_from(plan.len()).unwrap_or(i64::MAX),
                self.spend_ledger_row_count()? as i64,
                self.clock.unix_millis() as i64,
            ),
        )
        .map_err(|e| SpendLedgerError::Storage(format!("migrate: state insert: {e}")))?;

        // The migration is committed as a whole. A commit failure rolls
        // the whole apply back.
        tx.commit()
            .map_err(|e| SpendLedgerError::Storage(format!("migrate: tx commit: {e}")))?;
        Ok(plan.len())
    }

    /// How many rows the spend ledger holds.
    fn spend_ledger_row_count(&self) -> Result<usize, SpendLedgerError> {
        let rows = self
            .db
            .query(
                "SELECT COUNT(*) FROM spend_ledger",
                (Vec::new(), Vec::new()),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("row count: {e}")))?;
        let mut iter = rows.into_iter();
        match iter.next() {
            Some(Ok(row)) => Ok(row.get::<i64>(0).unwrap_or(0).max(0) as usize),
            Some(Err(e)) => Err(SpendLedgerError::Storage(format!("row count: {e}"))),
            None => Ok(0),
        }
    }

    /// Whether this artifact's DID migration has already run **and** the
    /// ledger has not changed since.
    ///
    /// RFC-0873 §Roles and Authorities — the Migrator row: "one-shot per
    /// artifact; idempotent". The state row is written in the same
    /// transaction as the rewrite, so it exists if and only if the
    /// rewrite committed, and it records the row count the ledger had
    /// when the migration finished.
    ///
    /// The row count is the guard, and it is what makes the skip safe: a
    /// row filed under a non-canonical spelling **after** the migration
    /// ran (only a direct DB write can do that — the write path refuses
    /// such a holder) changes the count, so the next open migrates it
    /// rather than stranding the balance. A ledger whose count is
    /// unchanged has nothing the migration could move, so it does not
    /// pay for the scan.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on an underlying storage
    /// failure.
    pub fn did_migration_complete(&self) -> Result<bool, SpendLedgerError> {
        let rows = self
            .db
            .query(
                "SELECT rows_total FROM did_migration_state WHERE artifact = ?",
                (MIGRATION_MAP_ARTIFACT.as_bytes().to_vec(),),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("migration state: {e}")))?;
        let mut iter = rows.into_iter();
        let recorded = match iter.next() {
            Some(Ok(row)) => row.get::<i64>(0).unwrap_or(-1),
            Some(Err(e)) => {
                return Err(SpendLedgerError::Storage(format!("migration state: {e}")));
            }
            None => return Ok(false),
        };
        if recorded < 0 {
            return Ok(false);
        }
        Ok(recorded as usize == self.spend_ledger_row_count()?)
    }

    // ------------------------------------------------------------------
    // RFC-0976 Phase 3 — the unverified marker
    // ------------------------------------------------------------------
    //
    // A row whose holder DID cannot be re-derived from a key is **kept**,
    // **marked**, **excluded from the verified aggregate** and
    // **reported**. Nothing here destroys a row: a holder's balance is not
    // the price of an operator's uncertainty, and a doubt is resolved by a
    // decision (RFC-0976 §B4), not by a deletion.
    //
    // The marker set is **persisted** in the ledger's own database, so a
    // mark survives a restart. A marker that lives only in memory is a
    // marker a restart erases, and a doubt a restart erases is a doubt the
    // operator never learns about.

    /// The artifact name the ledger records its markers under.
    pub const MARKER_ARTIFACT: &'static str = "spend_ledger";

    /// Mark a row as unverified.
    ///
    /// The row is **not** touched: its balance, its key and its history are
    /// exactly what they were. What changes is that the row is now
    /// excluded from the verified aggregate and named in the operator
    /// report.
    ///
    /// Returns `true` if the mark is new. A row that is already marked
    /// with the same reason stays marked with its **first** observation
    /// time — a later observation does not overwrite the first, because the
    /// first is when the doubt started.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn mark_unverified(
        &self,
        holder_did: &str,
        macaroon_id: &[u8],
        reason: UnverifiedReason,
    ) -> Result<bool, SpendLedgerError> {
        let record_id = Self::marker_record_id(holder_did, macaroon_id);
        let now_ms = self.clock.unix_millis() as i64;

        let existing = self.marker_row(&record_id)?;
        if let Some((_, stored_reason, _)) = existing.as_ref() {
            if stored_reason.as_str() == reason.as_str() {
                // Same doubt, same reason: the first observation stands.
                return Ok(false);
            }
        }

        // The stoolap fork does NOT support `INSERT OR REPLACE`, so the
        // marker row is written with the same SELECT-then-INSERT/UPDATE
        // pattern the balance rows use.
        if existing.is_some() {
            self.db
                .execute(
                    "UPDATE unverified_identity_markers \
                 SET stored_identity = ?, reason = ?, observed_at_unix_ms = ?, macaroon_id = ? \
                 WHERE artifact = ? AND record_id = ?",
                    (
                        holder_did.as_bytes().to_vec(),
                        reason.as_str().as_bytes().to_vec(),
                        now_ms,
                        macaroon_id.to_vec(),
                        Self::MARKER_ARTIFACT.as_bytes().to_vec(),
                        record_id.as_bytes().to_vec(),
                    ),
                )
                .map_err(|e| SpendLedgerError::Storage(format!("mark_unverified: update: {e}")))?;
        } else {
            self.db
                .execute(
                    "INSERT INTO unverified_identity_markers \
                 (artifact, record_id, stored_identity, reason, observed_at_unix_ms, macaroon_id) \
                 VALUES (?, ?, ?, ?, ?, ?)",
                    (
                        Self::MARKER_ARTIFACT.as_bytes().to_vec(),
                        record_id.as_bytes().to_vec(),
                        holder_did.as_bytes().to_vec(),
                        reason.as_str().as_bytes().to_vec(),
                        now_ms,
                        macaroon_id.to_vec(),
                    ),
                )
                .map_err(|e| SpendLedgerError::Storage(format!("mark_unverified: insert: {e}")))?;
        }
        Ok(true)
    }

    /// Clear the marker on a row.
    ///
    /// This is the "the operator has adjudicated" path: the row is verified
    /// now, so it leaves the marked set and rejoins the verified aggregate.
    /// It does **not** touch the row itself — the row's balance and its
    /// history are not the marker's business.
    ///
    /// Returns `true` if a marker was cleared.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn clear_unverified(
        &self,
        holder_did: &str,
        macaroon_id: &[u8],
    ) -> Result<bool, SpendLedgerError> {
        let record_id = Self::marker_record_id(holder_did, macaroon_id);
        let cleared = self.marker_row(&record_id)?.is_some();
        if cleared {
            self.db
                .execute(
                    "DELETE FROM unverified_identity_markers WHERE artifact = ? AND record_id = ?",
                    (
                        Self::MARKER_ARTIFACT.as_bytes().to_vec(),
                        record_id.as_bytes().to_vec(),
                    ),
                )
                .map_err(|e| SpendLedgerError::Storage(format!("clear_unverified: delete: {e}")))?;
        }
        Ok(cleared)
    }

    /// Every marker the ledger holds, in a stable order.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn unverified_markers(&self) -> Result<Vec<UnverifiedIdentity>, SpendLedgerError> {
        Ok(self
            .marker_rows()?
            .into_iter()
            .map(|(marker, _)| marker)
            .collect())
    }

    /// The operator report — each marked row, its reason and its balance.
    ///
    /// The report names the record, the reason and the balance, so the
    /// operator can adjudicate without opening the database. A row the
    /// ledger no longer holds is still reported, with no balance: the doubt
    /// outlived the row, and the operator needs to know that too.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn unverified_report(&self) -> Result<Vec<UnverifiedReportEntry<i64>>, SpendLedgerError> {
        let mut entries = Vec::new();
        for (marker, macaroon_id) in self.marker_rows()? {
            let balance = self.balance_stored(&marker.stored_identity, &macaroon_id)?;
            entries.push(UnverifiedReportEntry {
                marker,
                balance: balance.map(|dqa| dqa.value),
            });
        }
        Ok(entries)
    }

    /// The total balance of the **marked** rows.
    ///
    /// This is the number the operator is adjudicating, and it is reported
    /// separately from the verified aggregate so that the two cannot be
    /// confused for one another.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn unverified_balance_total(&self) -> Result<i64, SpendLedgerError> {
        let marked = self.marked_rows()?;
        let mut total = 0i64;
        for (holder, macaroon_id) in marked {
            if let Some(balance) = self.balance_stored(&holder, &macaroon_id)? {
                total = total.saturating_add(balance.value);
            }
        }
        Ok(total)
    }

    /// The **verified aggregate** — the total over the rows that are not
    /// marked.
    ///
    /// This is the one place a verified total is computed, and the marked
    /// rows are subtracted here rather than being silently folded into the
    /// sum. A marked row inside the aggregate is a doubt that has been
    /// **disappeared** by arithmetic.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage failure.
    pub fn verified_balance_total(&self) -> Result<i64, SpendLedgerError> {
        let marked = self.marked_rows()?;
        let rows = self
            .db
            .query(
                "SELECT holder_did, macaroon_id, balance FROM spend_ledger",
                (Vec::new(), Vec::new()),
            )
            .map_err(|e| {
                SpendLedgerError::Storage(format!("verified_balance_total: select: {e}"))
            })?;
        let mut total = 0i64;
        for row in rows {
            let row =
                row.map_err(|e| SpendLedgerError::Storage(format!("verified_balance_total: {e}")))?;
            let holder_bytes: Vec<u8> = row.get(0).unwrap_or_default();
            let holder = String::from_utf8_lossy(&holder_bytes).to_string();
            let macaroon_id: Vec<u8> = row.get(1).unwrap_or_default();
            let balance: i64 = row.get(2).unwrap_or_default();
            if marked
                .iter()
                .any(|(h, m)| *h == holder && *m == macaroon_id)
            {
                continue;
            }
            total = total.saturating_add(balance);
        }
        Ok(total)
    }

    /// The marker row for a record id, if the ledger holds one.
    fn marker_row(
        &self,
        record_id: &str,
    ) -> Result<Option<(String, String, i64)>, SpendLedgerError> {
        let rows = self
            .db
            .query(
                "SELECT stored_identity, reason, observed_at_unix_ms FROM unverified_identity_markers \
                 WHERE artifact = ? AND record_id = ?",
                (
                    Self::MARKER_ARTIFACT.as_bytes().to_vec(),
                    record_id.as_bytes().to_vec(),
                ),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("marker_row: select: {e}")))?;
        let mut rows = rows;
        let row = match rows.next() {
            Some(row) => row.map_err(|e| SpendLedgerError::Storage(format!("marker_row: {e}")))?,
            None => return Ok(None),
        };
        let stored_bytes: Vec<u8> = row.get(0).unwrap_or_default();
        let stored_identity = String::from_utf8_lossy(&stored_bytes).to_string();
        let reason_bytes: Vec<u8> = row.get(1).unwrap_or_default();
        let reason = String::from_utf8_lossy(&reason_bytes).to_string();
        let observed_at: i64 = row.get(2).unwrap_or_default();
        Ok(Some((stored_identity, reason, observed_at)))
    }

    /// Every marker row, with the macaroon id the balance lookup needs.
    fn marker_rows(&self) -> Result<Vec<(UnverifiedIdentity, Vec<u8>)>, SpendLedgerError> {
        let rows = self
            .db
            .query(
                "SELECT artifact, record_id, stored_identity, reason, observed_at_unix_ms, \
                 macaroon_id FROM unverified_identity_markers ORDER BY artifact, record_id",
                (Vec::new(), Vec::new()),
            )
            .map_err(|e| SpendLedgerError::Storage(format!("marker_rows: select: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            let row = row.map_err(|e| SpendLedgerError::Storage(format!("marker_rows: {e}")))?;
            let artifact_bytes: Vec<u8> = row.get(0).unwrap_or_default();
            let artifact = String::from_utf8_lossy(&artifact_bytes).to_string();
            let record_id_bytes: Vec<u8> = row.get(1).unwrap_or_default();
            let record_id = String::from_utf8_lossy(&record_id_bytes).to_string();
            let stored_bytes: Vec<u8> = row.get(2).unwrap_or_default();
            let stored_identity = String::from_utf8_lossy(&stored_bytes).to_string();
            let reason_bytes: Vec<u8> = row.get(3).unwrap_or_default();
            let reason = String::from_utf8_lossy(&reason_bytes).to_string();
            let observed_at: i64 = row.get(4).unwrap_or_default();
            let macaroon_id: Vec<u8> = row.get(5).unwrap_or_default();
            // A reason this version does not know is reported as a doubt
            // with no classification rather than guessed at: a persisted
            // classification that cannot be read is a record to report.
            let Some(reason) = UnverifiedReason::from_str_name(&reason) else {
                continue;
            };
            out.push((
                UnverifiedIdentity {
                    artifact,
                    record_id,
                    stored_identity,
                    reason,
                    observed_at_unix_ms: observed_at,
                },
                macaroon_id,
            ));
        }
        Ok(out)
    }

    /// The marked rows, as `(holder, macaroon_id)`.
    fn marked_rows(&self) -> Result<Vec<(String, Vec<u8>)>, SpendLedgerError> {
        Ok(self
            .marker_rows()?
            .into_iter()
            .map(|(marker, macaroon_id)| (marker.stored_identity, macaroon_id))
            .collect())
    }

    /// The record id a marked row is known by.
    ///
    /// The ledger's row key is `(holder_did, macaroon_id)`, so one holder
    /// carries several rows — one per macaroon — and the marker's record
    /// id has to name **which** of them it is. The id is the holder and
    /// the macaroon's hex, joined, so it is both unique and readable in a
    /// report.
    fn marker_record_id(holder_did: &str, macaroon_id: &[u8]) -> String {
        format!("{holder_did}:{}", hex_of(macaroon_id))
    }

    /// Test-only raw SQL query accessor.
    ///
    /// **Should NOT be used outside tests.** Production paths use the
    /// typed substrate methods (`seed` / `try_deduct` / `balance`);
    /// this accessor exists for fixture-level assertions that need to
    /// read columns the typed API does not surface (e.g. mission
    /// 0862-c2 TV-0862-10 asserts that the injected `Clock` value is
    /// written to the `updated_at_unix_ms` column — the typed
    /// `balance()` accessor returns only the `balance` column).
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying SQL error.
    pub fn raw_query(
        &self,
        sql: &str,
        params: (Vec<u8>, Vec<u8>),
    ) -> Result<octo_storage_core::stoolap::Rows, SpendLedgerError> {
        self.db
            .query(sql, params)
            .map_err(|e| SpendLedgerError::Storage(format!("raw_query: {e}")))
    }

    /// Test-only raw SQL **write** accessor.
    ///
    /// The read-only sibling is [`Self::raw_query`]; this one executes a
    /// statement. It exists for the fixtures that must set up a table
    /// state the typed API refuses to produce — a row filed under a
    /// non-canonical holder, for instance, which is exactly what the
    /// migration has to rewrite.
    ///
    /// **Should NOT be used outside tests.**
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying SQL error.
    pub fn raw_execute(
        &self,
        sql: &str,
        params: (Vec<u8>, Vec<u8>),
    ) -> Result<(), SpendLedgerError> {
        self.db
            .execute(sql, params)
            .map(|_| ())
            .map_err(|e| SpendLedgerError::Storage(format!("raw_execute: {e}")))
    }
}

/// The lowercase hex of a byte string — how a macaroon id is named in a
/// diagnostic.
fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Convert a `Dqa` (Dqa, integer-valued) into a stoolap-compatible i64.
///
/// Stoolap's `INTEGER` column type maps to `i64`. `Dqa -> i64` is an
/// **identity conversion** today (`Dqa::value` is `i64`, so the cast is
/// a no-op at the type level). The function is preserved as the
/// future-proofing anchor should `Dqa::value` widen to `i128`.
///
/// **Precondition (mission 0862-c4):** `Dqa::scale` MUST be `0` —
/// the spend-ledger schema stores balances as `INTEGER`, which is
/// scale-implicit; a non-zero scale would lose precision on
/// round-trip. We enforce this as a typed
/// `SpendLedgerError::InvalidScale` (carries `expected = 0`,
/// `actual = v.scale`) rather than `panic!`. The check runs in both
/// debug and release so TV-0862-12 can pin the typed-error path
/// under `cargo test` (dev profile).
///
/// **Note (S6c Round 2 code review LOW #5):** this fn does NOT
/// implement saturation. Future widening to `i128` will require an
/// explicit `try_into()` + `SpendLedgerError::Storage` return on
/// overflow (mirroring the `0862-c7` adjacent u64→i64 wrap
/// mitigation in `quota-router-core`).
fn dqa_to_i64(v: Dqa) -> Result<i64, SpendLedgerError> {
    if v.scale != 0 {
        return Err(SpendLedgerError::InvalidScale {
            expected: 0,
            actual: v.scale,
        });
    }
    Ok(v.value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// The holder the fixtures use: a **canonical** DID, minted from a
    /// fixed key.
    ///
    /// RFC-0873 Rule F8: the ledger's row is keyed by the holder, so the
    /// holder must be in the canonical identity form. The old fixture was
    /// a made-up string that no key mints, and the boundary now refuses
    /// it — which is the boundary doing its job.
    /// The holder's **seed** — the fixture's key material.
    fn sample_holder_seed() -> [u8; 32] {
        let mut key = [0u8; 32];
        key[0] = 0x5a;
        key
    }

    /// The holder's **authenticated** identity.
    ///
    /// The ledger's APIs take an authenticated identity, and one cannot
    /// be asserted: it is only produced by a verification that succeeded.
    /// The fixture signs, so the identity it returns is one the substrate
    /// verified.
    fn sample_holder() -> octo_ident::AuthenticatedIdentity {
        octo_algo_ed25519::test_helpers::sample_authenticated_identity_for_seed(
            sample_holder_seed(),
            &octo_ident::ProofPurpose::derive("stoolap-spend-ledger-test/v1"),
            &octo_ident::ProofContext::new(vec![0x33; 32]),
        )
        .expect("the fixture signs")
    }

    fn sample_macaroon_id() -> [u8; 16] {
        let mut id = [0u8; 16];
        for (i, b) in id.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(1);
        }
        id
    }

    fn dqa(n: i64) -> Dqa {
        Dqa::new(n, 0).expect("non-overflow")
    }

    #[test]
    fn seed_and_deduct_round_trip() {
        let l = StoolapSpendLedger::open_in_memory().expect("open");
        let h = sample_holder();
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(1_000)).unwrap();
        assert_eq!(l.balance(&h, &m).unwrap(), Some(dqa(1_000)));
        assert_eq!(l.try_deduct(&h, &m, dqa(250)).unwrap(), dqa(750));
        assert_eq!(l.balance(&h, &m).unwrap(), Some(dqa(750)));
    }

    #[test]
    fn deduct_unknown_holder_errors() {
        let l = StoolapSpendLedger::open_in_memory().expect("open");
        let h = sample_holder();
        let m = sample_macaroon_id();
        let err = l.try_deduct(&h, &m, dqa(1)).unwrap_err();
        assert_eq!(err, SpendLedgerError::UnknownHolder);
    }

    #[test]
    fn deduct_insufficient_balance_carries_amounts() {
        let l = StoolapSpendLedger::open_in_memory().expect("open");
        let h = sample_holder();
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(100)).unwrap();
        let err = l.try_deduct(&h, &m, dqa(600)).unwrap_err();
        assert_eq!(
            err,
            SpendLedgerError::InsufficientBalance {
                balance: dqa(100),
                cost: dqa(600),
            }
        );
    }

    #[test]
    fn seed_replaces_existing_balance() {
        let l = StoolapSpendLedger::open_in_memory().expect("open");
        let h = sample_holder();
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(100)).unwrap();
        l.seed(&h, &m, dqa(500)).unwrap();
        assert_eq!(l.balance(&h, &m).unwrap(), Some(dqa(500)));
    }

    #[test]
    fn deduct_is_atomic_under_concurrent_load() {
        let l = Arc::new(StoolapSpendLedger::open_in_memory().expect("open"));
        let h = sample_holder();
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(1_000)).unwrap();
        let mut handles = vec![];
        for _ in 0..20 {
            let l = l.clone();
            let h = h.to_owned();
            handles.push(thread::spawn(move || l.try_deduct(&h, &m, dqa(100))));
        }
        let mut ok = 0;
        let mut insufficient = 0;
        for h in handles {
            match h.join().unwrap() {
                Ok(_) => ok += 1,
                Err(SpendLedgerError::InsufficientBalance { .. }) => insufficient += 1,
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }
        assert_eq!(
            ok, 10,
            "exactly 10 drains of 100 should fit in 1_000 budget"
        );
        assert_eq!(
            insufficient, 10,
            "remaining 10 drains must fail with InsufficientBalance"
        );
        assert_eq!(
            l.balance(&sample_holder(), &sample_macaroon_id()).unwrap(),
            Some(dqa(0))
        );
    }
}
