//! `StoolapHolderRegistry` reference impl (RFC-0957-A1 §Schema, as amended
//! by RFC-0977).
//!
//! Backed by a `octo_storage_core::Database` with two tables:
//! - `holder_registry` (PK = `cap_root_hash` BLOB) — written at the mint,
//!   never updated, never deleted.
//! - `revocation_events` (PK = `event_id` BLOB, the content address) —
//!   written at the revoke, never updated, never deleted.
//!
//! The registry has **its own file and its own migration catalog** (see
//! [`crate::migrations`]): its rows travel over the row channel, and a row
//! that travels has to live in a file the channel can replicate.

// Pedantic lints were clean in quota-router-storage (no `pedantic`
// config there). Mission 0206-003 v3.0 moves this file to
// `octo-ident-storage` which enables `pedantic`. Relax the lints
// that produce noise but not bugs (carried forward from the
// pre-move code; documented in mission scope).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_lossless,
    clippy::needless_pass_by_value,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::uninlined_format_args,
    clippy::doc_markdown
)]
//!
//! Schema per RFC-0957-A1 §StoolapHolderRegistry Schema, as amended by
//! RFC-0977 Amendment 1. The migrations live in this crate's own catalog:
//! `crates/octo-ident-storage/migrations/v001__create_holder_registry.sql`
//! and `v002__create_revocation_events.sql`.
//!
//! Constraint semantics per RFC §Stoolap compatibility note: the parser
//! doesn't support `UNIQUE ... WHERE`; we rely on `NULL` semantics — NULL
//! `ask_id` rows are excluded from the UNIQUE constraint, so multiple
//! non-market Bearer/V1 records are allowed; market-bound records
//! (ask_id IS NOT NULL) are uniquely keyed by (ask_id, kind).

use octo_cap_macaroon::revocation::{RevocationAttribution, RevocationEvent, RevocationEventId};
use octo_cap_macaroon::{HolderKind, HolderRecord, HolderRegistry, LookupAnswer, RegistryError};
use octo_protocol::revocation::RevocationRecord;
use octo_protocol::staleness::{FreshnessSource, Staleness};
use octo_time::wall::WallClock;

use crate::migrations::apply_pending;
use crate::unattributed_report::{UnattributedReportSummary, UnattributedReporter};

/// Canonical INSERT statement for the `holder_registry` table.
/// Shared by `insert` (single-record) + `insert_dual` (atomic pair) so
/// the SQL stays in lockstep — a column added to one MUST be added to
/// the other. Mission 0969-b1 R3-N1 invariant.
const INSERT_HOLDER_SQL: &str = "INSERT INTO holder_registry \
     (cap_root_hash, kind, holder_did, holder_pub, audience_did, \
      caveats_canonical, ask_id, mint_at_millis_unix, ttl_millis_unix) \
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// Parameter tuple for `INSERT_HOLDER_SQL` (9 columns; see schema
/// `v001__create_holder_registry.sql`). Named alias to satisfy clippy
/// `type_complexity`.
type InsertParams = (
    Vec<u8>,
    i64,
    String,
    Vec<u8>,
    String,
    Vec<u8>,
    Option<Vec<u8>>,
    i64,
    i64,
);

/// Canonical INSERT statement for the `revocation_events` table.
///
/// The row is written once and never updated: a revocation that changes is a
/// revocation that can be replayed away (RFC-0977 §Data Structures).
const INSERT_REVOCATION_SQL: &str = "INSERT INTO revocation_events \
     (event_id, cap_root_hash, revoked_by_did, revoker_pub, \
      revoked_at_millis_unix, signature) \
     VALUES (?, ?, ?, ?, ?, ?)";

/// The unique index that enforces one revocation per capability.
///
/// Declared by `migrations/v002__create_revocation_events.sql` as
/// `CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash)`.
/// `revoke()` matches a collision on **this** index by name, so a violation of
/// any other constraint surfaces as an error instead of being swallowed as a
/// successful no-op.
const UNIQUE_REVOCATION_INDEX: &str = "idx_unique_revocation_cap";

/// Read the row a capability already has, in the INSERT's column order.
///
/// `revoke()` reads it to **reuse** the first revocation's timestamp and
/// signature (RFC-0977 Rule F2.1), so a second revoke of the same capability
/// writes the first row's bytes and the duplicate insert is a no-op.
const SELECT_REVOCATION_BY_CAP_SQL: &str = "SELECT event_id, cap_root_hash, revoked_by_did, \
     revoker_pub, revoked_at_millis_unix, signature \
     FROM revocation_events WHERE cap_root_hash = ?";

/// Parameter tuple for `INSERT_REVOCATION_SQL` (6 columns).
type RevocationParams = (Vec<u8>, Vec<u8>, String, Vec<u8>, i64, Vec<u8>);

/// Build the parameter tuple for `INSERT_HOLDER_SQL` from a `HolderRecord`.
fn insert_params(record: &HolderRecord) -> InsertParams {
    (
        record.cap_root_hash.to_vec(),
        record.kind.as_byte() as i64,
        record.holder_did.clone(),
        record.holder_pub.clone(),
        record.audience_did.clone(),
        record.caveats_canonical.clone(),
        record.ask_id.map(|a| a.to_vec()),
        record.mint_at_millis_unix as i64,
        record.ttl_millis_unix as i64,
    )
}

/// Map a Stoolap `execute` error to the canonical `RegistryError`
/// taxonomy. `AlreadyExists` on UNIQUE/PK collisions; `Storage` for
/// everything else.
///
/// The match is on the error's **variant**, never on its formatted text. The
/// text match this replaces (`UNIQUE` / `unique` / `PRIMARY` / `PrimaryKey`)
/// classified any error whose message happened to contain one of those words
/// as `AlreadyExists` — an error from another constraint, or a message that
/// merely mentions a key, was reported as "this already exists".
fn classify_insert_err(e: octo_storage_core::stoolap::Error) -> RegistryError {
    match e {
        octo_storage_core::stoolap::Error::UniqueConstraint { .. }
        | octo_storage_core::stoolap::Error::PrimaryKeyConstraint { .. } => {
            RegistryError::AlreadyExists
        }
        other => RegistryError::Storage(format!("{other}")),
    }
}

/// Execute `INSERT_HOLDER_SQL` against a `octo_storage_core::Database`.
fn execute_insert_db(
    db: &octo_storage_core::Database,
    record: &HolderRecord,
) -> Result<(), RegistryError> {
    db.execute(INSERT_HOLDER_SQL, insert_params(record))
        .map(|_| ())
        .map_err(classify_insert_err)
}

/// Execute `INSERT_HOLDER_SQL` against a `octo_storage_core::stoolap::ApiTransaction`.
/// Used by `insert_dual` so both records run in the same Stoolap tx.
fn execute_insert_tx(
    tx: &mut octo_storage_core::stoolap::ApiTransaction,
    record: &HolderRecord,
) -> Result<(), RegistryError> {
    tx.execute(INSERT_HOLDER_SQL, insert_params(record))
        .map(|_| ())
        .map_err(classify_insert_err)
}

/// The freshness source of a node that **cannot sync**.
///
/// It answers [`Staleness::Unknown`] always, so the registry built on it never
/// yields an authoritative record. That is RFC-0957-A2's R16 made enforceable:
/// a node that cannot sync MUST NOT serve authoritative answers, and before this
/// existed the only way to build a registry that does not sync was a constructor
/// that answers `Authoritative` — the fail-open default that is right for a node
/// replicating nothing and wrong for a node that should be replicating and
/// cannot.
///
/// `Unknown` and not `NeverSeen`: `NeverSeen` says this node holds no writer and
/// has nothing to be behind, which is a claim about a node that replicates
/// nothing. A node that cannot sync does not know what it is missing, and
/// `Unknown` is the verdict that says so.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSyncFreshness;

impl FreshnessSource for NoSyncFreshness {
    fn staleness(&self) -> Staleness {
        Staleness::Unknown
    }
}

/// Stoolap-backed registry implementation.
pub struct StoolapHolderRegistry {
    db: octo_storage_core::Database,
    /// Where the answer's freshness verdict comes from.
    ///
    /// `None` means this registry does not replicate: there is no writer it
    /// could be behind, so it answers [`Staleness::Authoritative`]. A registry
    /// whose rows arrive over the row channel is given a source, and the source
    /// is what tells the caller whether this node may speak for the writer
    /// (RFC-0977's Rule F7, mission `0977c`).
    freshness: Option<std::sync::Arc<dyn FreshnessSource>>,
    /// The bounded channel RFC-0957-A2's R19 reports unattributed revocations
    /// through. See [`crate::unattributed_report`] for the destination, the
    /// trigger and the bound.
    unattributed: std::sync::Arc<UnattributedReporter>,
}

impl std::fmt::Debug for StoolapHolderRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoolapHolderRegistry")
            .finish_non_exhaustive()
    }
}

impl StoolapHolderRegistry {
    /// Open a fresh in-memory database with the registry's schema applied.
    pub fn open_in_memory() -> Result<Self, RegistryError> {
        let db = octo_storage_core::Database::open_in_memory()
            .map_err(|e| RegistryError::Storage(format!("open_in_memory: {e}")))?;
        apply_pending(&db).map_err(|e| RegistryError::Storage(format!("apply_pending: {e}")))?;
        Ok(Self {
            db,
            freshness: None,
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        })
    }

    /// Open the registry's **own file**, with the registry's schema applied.
    ///
    /// The registry has its own file because its rows travel over the row
    /// channel: a file that is replicated is a file whose rows can be
    /// replicated, and the router's tables are not replicated.
    pub fn open_file(path: &str) -> Result<Self, RegistryError> {
        let db = octo_storage_core::Database::open(path)
            .map_err(|e| RegistryError::Storage(format!("open: {e}")))?;
        apply_pending(&db).map_err(|e| RegistryError::Storage(format!("apply_pending: {e}")))?;
        Ok(Self {
            db,
            freshness: None,
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        })
    }

    /// Wrap an existing `octo_storage_core::Database` (does NOT call `apply_pending`).
    pub fn from_database(db: octo_storage_core::Database) -> Self {
        Self {
            db,
            freshness: None,
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        }
    }

    /// Wrap an existing database **and** say where the answer's freshness comes
    /// from.
    ///
    /// This is the constructor a replicating registry uses. The source is
    /// consulted on every answer, and the verdict travels with the answer, so a
    /// caller cannot receive a record without also receiving the statement about
    /// how much of the writer's log this node has applied.
    pub fn from_database_with_freshness(
        db: octo_storage_core::Database,
        freshness: std::sync::Arc<dyn FreshnessSource>,
    ) -> Self {
        Self {
            db,
            freshness: Some(freshness),
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        }
    }

    /// Attach a freshness source to this registry.
    ///
    /// A registry built by `open_in_memory`, `open_file` or `from_database`
    /// answers [`Staleness::Authoritative`]: it was given no way to know whether
    /// it is behind a writer, and a claim it cannot support is not one it should
    /// make. A registry whose rows arrive over the row channel is given a source
    /// here, or built with `from_database_with_freshness`.
    #[must_use]
    pub fn with_freshness(mut self, freshness: std::sync::Arc<dyn FreshnessSource>) -> Self {
        self.freshness = Some(freshness);
        self
    }

    /// Open a caller-supplied database **with** the registry's schema applied
    /// and a freshness source attached.
    ///
    /// This is the constructor a composition root uses. The composition root
    /// opens the registry's file **with the sync** — which is what supplies the
    /// database — and this constructor is what applies the schema to that
    /// database. `from_database_with_freshness` deliberately does not apply it,
    /// because it wraps a database whose schema the caller has already applied;
    /// a caller that opens a file itself would otherwise have to reach into the
    /// migration catalog to finish the job.
    ///
    /// See RFC-0957-A2's R16 and mission
    /// `the-revocation-row-channel-has-no-composition-root`.
    pub fn open_database_with_freshness(
        db: octo_storage_core::Database,
        freshness: std::sync::Arc<dyn FreshnessSource>,
    ) -> Result<Self, RegistryError> {
        apply_pending(&db).map_err(|e| RegistryError::Storage(format!("apply_pending: {e}")))?;
        Ok(Self {
            db,
            freshness: Some(freshness),
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        })
    }

    /// Open a caller-supplied database for a node that **cannot sync**, with the
    /// registry's schema applied.
    ///
    /// The registry answers [`Staleness::Unknown`] and therefore never yields an
    /// authoritative record. This is RFC-0957-A2's R16 made enforceable: a node
    /// that holds the registry and serves requests against it MUST open the
    /// file with the sync, and a node that cannot sync MUST NOT serve
    /// authoritative answers. A registry built by `open_file` answers
    /// `Authoritative` — which is right for a node that replicates nothing and
    /// serves only itself, and wrong for a node that is supposed to replicate
    /// and cannot. **The composition root is the only place that knows which
    /// kind of node it is building**, so this constructor is the one a
    /// composition root calls for the second kind.
    ///
    /// See RFC-0957-A2's R16 and mission
    /// `the-revocation-row-channel-has-no-composition-root`.
    pub fn open_database_unsynced(db: octo_storage_core::Database) -> Result<Self, RegistryError> {
        apply_pending(&db).map_err(|e| RegistryError::Storage(format!("apply_pending: {e}")))?;
        Ok(Self {
            db,
            freshness: Some(std::sync::Arc::new(NoSyncFreshness)),
            unattributed: std::sync::Arc::new(UnattributedReporter::new()),
        })
    }

    /// The verdict this registry will attach to its answers right now.
    #[must_use]
    pub fn staleness(&self) -> Staleness {
        self.freshness
            .as_ref()
            .map_or(Staleness::Authoritative, |source| source.staleness())
    }

    /// The writer's **authority check** — a precondition of the write
    /// (RFC-0957-A2 Rule R8, RFC-0977 Amendment 2).
    ///
    /// The check runs here, at the writer, and not at the peer, for two
    /// reasons the review found and the RFC now states:
    ///
    /// - A delegation's caveats may live in a row the peer does not hold, so
    ///   a peer-side check would fail closed exactly in the delegated case.
    /// - The check would otherwise need a wall clock to decide whether a
    ///   delegation has expired, and the tree's determinism requirements
    ///   forbid a clock in the apply path.
    ///
    /// **What is evaluated here, and what is not.**
    ///
    /// - **Rule R1 (the holder may revoke)** is evaluated: the record's
    ///   revoker is compared with the holder record's `holder_did` through
    ///   `identity_dids_equal_checked` (RFC-0873 Rule F4). A comparison that
    ///   **cannot be made** is a refusal, not a `false`.
    /// - **Rule R2 (the issuer may revoke)** and **Rule R3 (a delegate may
    ///   revoke)** are **refused, not accepted**. The registry holds no
    ///   issuer column and no delegation caveats, so neither branch is
    ///   evaluable with the data the registry has. Refusing is what Rule R4
    ///   requires of a revoke that satisfies none of R1, R2 or R3 — and it is
    ///   the only safe answer, because accepting an unevaluable branch would
    ///   accept every revoke.
    fn check_authority(&self, record: &RevocationRecord) -> Result<(), RegistryError> {
        let Some(holder) = self.lookup(&record.cap_root_hash)? else {
            return Err(RegistryError::AuthorityNotEstablished(format!(
                "this registry holds no record for the capability {:?}, so no revoker is \
                 authorized to revoke it",
                record.cap_root_hash
            )));
        };

        // Rule R1: the revoker is the holder.
        match octo_ident::identity_dids_equal_checked(
            record.revoked_by_did.as_str(),
            &holder.holder_did,
        ) {
            Ok(true) => Ok(()),
            Ok(false) => Err(RegistryError::AuthorityNotEstablished(format!(
                "the revocation names {:?}, and the capability's holder is {:?}; the holder may \
                 revoke it, the issuer and a delegate may not be established here",
                record.revoked_by_did.as_str(),
                holder.holder_did
            ))),
            Err(e) => Err(RegistryError::AuthorityNotEstablished(format!(
                "the revoker's identity could not be compared with the holder's: {e}"
            ))),
        }
    }

    fn row_to_record(
        row: octo_storage_core::stoolap::ResultRow,
    ) -> Result<HolderRecord, RegistryError> {
        let kind_byte: i64 = row
            .get(1)
            .map_err(|e| RegistryError::Storage(format!("kind: {e}")))?;
        let kind = HolderKind::from_byte(kind_byte as u8).unwrap_or(HolderKind::V1);
        let ask_id: Option<Vec<u8>> = row.get(6).ok();
        let ask_id_arr = ask_id
            .and_then(|v| if v.len() == 32 { Some(v) } else { None })
            .and_then(|v| v.try_into().ok());
        let cap_root_hash_raw: Vec<u8> = row
            .get(0)
            .map_err(|e| RegistryError::Storage(format!("cap_root_hash: {e}")))?;
        let holder_pub_raw: Vec<u8> = row
            .get(3)
            .map_err(|e| RegistryError::Storage(format!("holder_pub: {e}")))?;
        let holder_did: String = row
            .get(2)
            .map_err(|e| RegistryError::Storage(format!("holder_did: {e}")))?;
        let audience_did: String = row
            .get(4)
            .map_err(|e| RegistryError::Storage(format!("audience_did: {e}")))?;
        let caveats_canonical: Vec<u8> = row
            .get(5)
            .map_err(|e| RegistryError::Storage(format!("caveats_canonical: {e}")))?;
        let mint_at_millis_unix: i64 = row
            .get(7)
            .map_err(|e| RegistryError::Storage(format!("mint_at_millis_unix: {e}")))?;
        let ttl_millis_unix: i64 = row
            .get(8)
            .map_err(|e| RegistryError::Storage(format!("ttl_millis_unix: {e}")))?;
        let mut cap_root_hash = [0u8; 32];
        if cap_root_hash_raw.len() == 32 {
            cap_root_hash.copy_from_slice(&cap_root_hash_raw);
        }
        // The holder key is taken exactly as stored, at whatever width the
        // algorithm used (mission `0009-e8`).
        //
        // This replaces a `if len() == 32 { copy_from_slice } else { leave it
        // zeroed }` dance that failed *open*: a stored key of any other length
        // produced a record carrying `[0u8; 32]` — a real-looking but wrong
        // key — instead of an error. The fixed-width type is what made that
        // branch look necessary.
        let holder_pub = holder_pub_raw;
        Ok(HolderRecord {
            cap_root_hash,
            kind,
            holder_did,
            holder_pub,
            audience_did,
            caveats_canonical,
            ask_id: ask_id_arr,
            mint_at_millis_unix: mint_at_millis_unix as u64,
            ttl_millis_unix: ttl_millis_unix as u64,
        })
    }
}

/// The row this capability already has, as the parameters that would write
/// it again — **RFC-0977 Rule F2.1's reuse**.
///
/// `None` means no row exists for the capability, and the caller's own
/// record is written. `Some` means a row does, and the caller writes **that
/// row's bytes**: the first revocation's `revoked_at_millis_unix` and its
/// signature, so the second write is byte-identical and the duplicate
/// insert is a no-op rather than a violation.
///
/// A read that fails is an error and not an absence: treating an unreadable
/// row as "no row" would let the caller's own record collide with the
/// uniqueness constraint as a violation, which is the outcome F2.1 exists
/// to prevent.
fn existing_revocation(
    db: &octo_storage_core::Database,
    cap_root_hash: &[u8; 32],
) -> Result<Option<RevocationParams>, RegistryError> {
    let rows = db
        .query(SELECT_REVOCATION_BY_CAP_SQL, (cap_root_hash.to_vec(),))
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read: {e}")))?;

    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    let row = row.map_err(|e| RegistryError::Storage(format!("revoke reuse read: {e}")))?;

    let event_id = row
        .get::<Vec<u8>>(0)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read event_id: {e}")))?;
    let cap = row
        .get::<Vec<u8>>(1)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read cap: {e}")))?;
    let did = row
        .get::<String>(2)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read did: {e}")))?;
    let pub_key = row
        .get::<Vec<u8>>(3)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read pub: {e}")))?;
    let at = row
        .get::<i64>(4)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read at: {e}")))?;
    let signature = row
        .get::<Vec<u8>>(5)
        .map_err(|e| RegistryError::Storage(format!("revoke reuse read sig: {e}")))?;
    Ok(Some((event_id, cap, did, pub_key, at, signature)))
}

impl StoolapHolderRegistry {
    /// Classify one capability's revocation row, and report it through the
    /// bounded channel if this node cannot attribute it.
    ///
    /// A row that cannot be **read** is reported too: an unreadable row cannot
    /// be attributed, and skipping it would let the channel claim a coverage it
    /// does not have.
    fn report_row(&self, cap_root_hash: &[u8; 32]) {
        report_row_in(&self.db, &self.unattributed, cap_root_hash);
    }

    /// Sweep **every** revocation row this node holds, and report the ones that
    /// cannot be attributed (RFC-0957-A2's R19).
    ///
    /// This is the sweep half of the trigger: it covers the rows this node did
    /// not write — rows that arrived over the row channel, which the substrate
    /// applies without passing through [`HolderRegistry::revoke`]. It is
    /// idempotent, because the channel reports each capability once per process.
    ///
    /// # Cost, stated rather than assumed away
    ///
    /// The sweep reads **every** row in `revocation_events` and verifies each
    /// one. That is `O(rows)`, and nothing bounds the number of rows while
    /// mission
    /// `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
    /// is open — so the sweep's cost is a consequence of that open gap, not a
    /// property this method can fix. What this module does bound is what the
    /// sweep **emits**.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Storage`] when the rows cannot be read, or when a row's
    /// `cap_root_hash` is not 32 bytes — a malformed key is a substrate-level
    /// corruption this method refuses to skip, because a sweep that skips rows
    /// is a report that cannot be trusted to have covered anything.
    pub fn report_unattributed_revocations(
        &self,
    ) -> Result<UnattributedReportSummary, RegistryError> {
        sweep_unattributed(&self.db, &self.unattributed)
    }

    /// What the unattributed-revocation report channel holds right now.
    #[must_use]
    pub fn unattributed_report_summary(&self) -> UnattributedReportSummary {
        self.unattributed.summary()
    }

    /// A handle that can sweep this registry's rows **without** the registry.
    ///
    /// The composition root needs one: an observer registered on a sync session
    /// outlives the call that built the node, and the session is a different
    /// crate. The handle holds a cheap clone of the database handle and a shared
    /// reference to the same report channel, so a sweep through it is the same
    /// sweep — one channel, one bound, one summary.
    #[must_use]
    pub fn unattributed_sweep(&self) -> UnattributedSweep {
        UnattributedSweep {
            db: self.db.clone(),
            reporter: std::sync::Arc::clone(&self.unattributed),
        }
    }
}

/// A registry's unattributed-revocation sweep, held independently of the
/// registry.
///
/// See [`StoolapHolderRegistry::unattributed_sweep`].
#[derive(Clone)]
pub struct UnattributedSweep {
    db: octo_storage_core::Database,
    reporter: std::sync::Arc<UnattributedReporter>,
}

impl std::fmt::Debug for UnattributedSweep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnattributedSweep")
            .field("summary", &self.reporter.summary())
            .finish_non_exhaustive()
    }
}

impl UnattributedSweep {
    /// Sweep every revocation row this node holds, and report the ones that
    /// cannot be attributed. Identical to
    /// [`StoolapHolderRegistry::report_unattributed_revocations`], including its
    /// errors and its cost.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Storage`] when the rows cannot be read, or when a row's
    /// `cap_root_hash` is not 32 bytes.
    pub fn sweep(&self) -> Result<UnattributedReportSummary, RegistryError> {
        sweep_unattributed(&self.db, &self.reporter)
    }

    /// What the shared report channel holds right now.
    #[must_use]
    pub fn summary(&self) -> UnattributedReportSummary {
        self.reporter.summary()
    }
}

/// Classify one capability's revocation row, and report it through `reporter`
/// if it cannot be attributed.
///
/// A row that cannot be **read** is reported too: an unreadable row cannot be
/// attributed, and skipping it would let the channel claim a coverage it does
/// not have.
fn report_row_in(
    db: &octo_storage_core::Database,
    reporter: &UnattributedReporter,
    cap_root_hash: &[u8; 32],
) {
    match read_revocation_event(db, cap_root_hash) {
        Ok(Some((_, RevocationAttribution::Unattributed { reason }))) => {
            reporter.record(cap_root_hash, &reason);
        }
        Ok(Some((_, RevocationAttribution::Attributed(_))) | None) => {}
        Err(e) => {
            reporter.record(cap_root_hash, &format!("the row could not be read: {e}"));
        }
    }
}

/// Sweep **every** revocation row in `db`, reporting the ones that cannot be
/// attributed through `reporter`.
///
/// `O(rows)`: nothing bounds the number of rows while mission
/// `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
/// is open, so this cost is a consequence of that gap. What the channel bounds
/// is what the sweep **emits**.
///
/// # Errors
///
/// [`RegistryError::Storage`] when the rows cannot be read, or when a row's
/// `cap_root_hash` is not 32 bytes — a sweep that skips rows is a report that
/// cannot be trusted to have covered anything.
fn sweep_unattributed(
    db: &octo_storage_core::Database,
    reporter: &UnattributedReporter,
) -> Result<UnattributedReportSummary, RegistryError> {
    let rows = db
        .query("SELECT cap_root_hash FROM revocation_events", ())
        .map_err(|e| RegistryError::Storage(format!("unattributed sweep: {e}")))?;

    for row_result in rows {
        let row = row_result
            .map_err(|e| RegistryError::Storage(format!("unattributed sweep row: {e}")))?;
        let raw: Vec<u8> = row
            .get(0)
            .map_err(|e| RegistryError::Storage(format!("unattributed sweep cap: {e}")))?;
        let cap: [u8; 32] = raw.try_into().map_err(|v: Vec<u8>| {
            RegistryError::Storage(format!(
                "unattributed sweep: a revocation row's cap_root_hash is {} bytes, not 32",
                v.len()
            ))
        })?;
        report_row_in(db, reporter, &cap);
    }

    // The per-capability bound, checked rather than assumed. The table declares
    // `UNIQUE(cap_root_hash)`, and the writer's path enforces it — but the
    // replicated apply resolves a primary-key conflict and does not consult a
    // unique index, so a peer can hold two rows for one capability. The registry
    // cannot refuse the second row: the substrate has already installed it. What
    // it can do is refuse to be silent, and that is what this pass is.
    //
    // A capability named here is **still revoked** — presence is the read
    // predicate, and two rows answer revoked exactly as one does. This reports a
    // bound violation, not a revived capability.
    //
    // **The `HAVING` clause is deliberately absent, and the reason was measured.**
    // On the pinned substrate, `GROUP BY cap_root_hash` returns the real counts —
    // a capability with two rows reports `2` — but the same query with
    // `HAVING COUNT(*) > 1` returns **no rows at all**. The planner appears to
    // trust the unique index on `cap_root_hash`, which is exactly the index the
    // replicated apply does not enforce, so the clause filters away the very
    // rows this pass exists to find. The count is therefore read in Rust, where
    // nothing can assume the bound holds.
    let duplicated = db
        .query(
            "SELECT cap_root_hash, COUNT(*) FROM revocation_events GROUP BY cap_root_hash",
            (),
        )
        .map_err(|e| RegistryError::Storage(format!("duplicate sweep: {e}")))?;

    for row_result in duplicated {
        let row =
            row_result.map_err(|e| RegistryError::Storage(format!("duplicate sweep row: {e}")))?;
        let raw: Vec<u8> = row
            .get(0)
            .map_err(|e| RegistryError::Storage(format!("duplicate sweep cap: {e}")))?;
        let count: i64 = row
            .get(1)
            .map_err(|e| RegistryError::Storage(format!("duplicate sweep count: {e}")))?;
        if count < 2 {
            continue;
        }
        let cap: [u8; 32] = raw.try_into().map_err(|v: Vec<u8>| {
            RegistryError::Storage(format!(
                "duplicate sweep: a revocation row's cap_root_hash is {} bytes, not 32",
                v.len()
            ))
        })?;
        reporter.record_duplicate(&cap, count);
    }

    Ok(reporter.summary())
}

impl HolderRegistry for StoolapHolderRegistry {
    fn lookup(&self, cap_root_hash: &[u8; 32]) -> Result<Option<HolderRecord>, RegistryError> {
        let rows = self
            .db
            .query(
                "SELECT cap_root_hash, kind, holder_did, holder_pub, audience_did, \
             caveats_canonical, ask_id, mint_at_millis_unix, ttl_millis_unix \
             FROM holder_registry WHERE cap_root_hash = ?",
                (cap_root_hash.to_vec(),),
            )
            .map_err(|e| RegistryError::Storage(format!("lookup: {e}")))?;
        let mut iter = rows.into_iter();
        match iter.next() {
            None => Ok(None),
            Some(row_result) => {
                let row = row_result.map_err(|e| RegistryError::Storage(format!("row: {e}")))?;
                Ok(Some(Self::row_to_record(row)?))
            }
        }
    }

    fn lookup_by_ask(
        &self,
        ask_id: &[u8; 32],
        kind: HolderKind,
    ) -> Result<Option<HolderRecord>, RegistryError> {
        let rows = self
            .db
            .query(
                "SELECT cap_root_hash, kind, holder_did, holder_pub, audience_did, \
             caveats_canonical, ask_id, mint_at_millis_unix, ttl_millis_unix \
             FROM holder_registry WHERE ask_id = ? AND kind = ?",
                (ask_id.to_vec(), kind.as_byte() as i64),
            )
            .map_err(|e| RegistryError::Storage(format!("lookup_by_ask: {e}")))?;
        let mut iter = rows.into_iter();
        match iter.next() {
            None => Ok(None),
            Some(row_result) => {
                let row = row_result.map_err(|e| RegistryError::Storage(format!("row: {e}")))?;
                Ok(Some(Self::row_to_record(row)?))
            }
        }
    }

    fn lookup_active(
        &self,
        cap_root_hash: &[u8; 32],
        clock: &dyn WallClock,
    ) -> Result<LookupAnswer, RegistryError> {
        // The verdict is read **first**, and it rides on every answer this
        // method returns — including the answers that carry no record. A caller
        // that is told "no record" must also be told whether this node could
        // have known of a record it has not applied yet.
        let staleness = self.staleness();

        // The revocation is answered from the **event row**, not from the
        // holder record: the record carries no revocation state, so a
        // capability is revoked iff a revocation event row exists for it
        // (RFC-0977 §Algorithms).
        if self.is_revoked(cap_root_hash)? {
            // The revocation is **stated**, not left to look like an absence:
            // `LookupAnswer::with(None, ..)` is the shape "there is no such
            // capability", and RFC-0957-A2's R19 forbids serving a revocation as
            // though it were ordinary. No signature is verified here — presence
            // is the predicate, and the attribution is the report channel's job.
            return Ok(LookupAnswer::revoked(staleness));
        }
        match self.lookup(cap_root_hash)? {
            None => Ok(LookupAnswer::with(None, staleness)),
            Some(r) => {
                if r.is_active_at(clock.unix_millis()) {
                    Ok(LookupAnswer::with(Some(r), staleness))
                } else {
                    Ok(LookupAnswer::with(None, staleness))
                }
            }
        }
    }

    fn insert(&self, record: HolderRecord) -> Result<(), RegistryError> {
        execute_insert_db(&self.db, &record)
    }

    /// Atomic dual-record insert (RFC-0969 §Phase 2 atomicity invariant).
    /// Both records persist or neither does. Mission 0969-b1.
    ///
    /// Uses Stoolap `Database::begin()` to open a transaction, inserts
    /// the bearer + capability records via the same SQL the single-record
    /// `insert` uses, then commits. On any failure the `Transaction`
    /// wrapper auto-rolls back on `Drop` (per Stoolap `Drop` impl), so
    /// neither record is visible to subsequent queries.
    ///
    /// Error mapping mirrors `insert`:
    /// - `RegistryError::AlreadyExists` if either PK collides (UNIQUE
    ///   constraint on `cap_root_hash` or `(ask_id, kind)`).
    /// - `RegistryError::Storage(reason)` for any other failure
    ///   (transaction begin, SQL execution, commit).
    fn insert_dual(
        &self,
        bearer: HolderRecord,
        capability: HolderRecord,
    ) -> Result<(), RegistryError> {
        // Open Stoolap transaction (auto-rollback on Drop if not committed).
        let mut tx = self
            .db
            .begin()
            .map_err(|e| RegistryError::Storage(format!("insert_dual begin: {e}")))?;

        // Insert bearer first. If this fails, the tx is dropped → auto-rollback,
        // capability is never attempted.
        execute_insert_tx(&mut tx, &bearer)?;

        // Insert capability. If this fails, the tx is dropped → auto-rollback,
        // bearer is rolled back too.
        execute_insert_tx(&mut tx, &capability)?;

        // Commit. If commit fails, the tx is still in scope and Drop
        // attempts rollback (defense in depth — Stoolap's commit failure
        // path leaves the tx usable per `Database::begin` contract).
        tx.commit()
            .map_err(|e| RegistryError::Storage(format!("insert_dual commit: {e}")))?;
        Ok(())
    }

    fn revoke(&self, record: &RevocationRecord) -> Result<(), RegistryError> {
        // 1. The record must check out: the signature verifies over the
        //    content address, and the DID is the one the key derives. A
        //    record that does not check out is not written (RFC-0957-A2
        //    Rule R7).
        record.check().map_err(|e| {
            RegistryError::RevocationInvalid(format!(
                "the revocation record does not check out: {e}"
            ))
        })?;

        // 2. The authority check, **at the writer**, as a precondition of the
        //    write (RFC-0957-A2 Rule R8). A failure writes no row and leaves
        //    the capability active.
        self.check_authority(record)?;

        // 3. **The reuse** (RFC-0977 Rule F2.1). A second revoke of the same
        //    capability MUST reuse the first event row's
        //    `revoked_at_millis_unix` and its signature, so the second write is
        //    byte-identical to the first and the duplicate insert is a no-op
        //    rather than a violation. Without the reuse the second revoke would
        //    carry a different wall clock, hash to a different address, and
        //    collide with the uniqueness constraint as a **violation**.
        //
        //    So the row that is written is the row that is already there, when
        //    there is one. The authority check above has already passed on the
        //    caller's own record, and reusing the stored bytes cannot widen
        //    anything: the write that follows can only reproduce a row the
        //    registry already holds.
        let params: RevocationParams =
            if let Some(existing) = existing_revocation(&self.db, &record.cap_root_hash)? {
                existing
            } else {
                let event = RevocationEvent::from_record(record);
                (
                    event.event_id.as_bytes().to_vec(),
                    event.cap_root_hash.to_vec(),
                    event.revoked_by_did.clone(),
                    event.revoker_pub.clone(),
                    event.revoked_at_millis_unix as i64,
                    event.signature.clone(),
                )
            };
        let outcome = match self.db.execute(INSERT_REVOCATION_SQL, params.clone()) {
            Ok(_) => Ok(()),
            // The per-capability bound fired: `UNIQUE(cap_root_hash)` refused a
            // second revocation of the same capability. The substrate reports it
            // as a **structured** `UniqueConstraint` naming the index, so it is
            // matched by variant and by index name — never by scanning the
            // error's text.
            //
            // This used to match `UNIQUE` / `unique` / `PRIMARY` / `PrimaryKey`
            // in the formatted message, which swallowed a violation of **any**
            // uniqueness constraint the same way: a constraint on another column
            // or another index would have been reported to the caller as a
            // successful no-op. Matching the variant and the index is what makes
            // the no-op mean what it says.
            //
            // **A primary-key collision is deliberately NOT treated as a no-op.**
            // `event_id` is the content address, so a PK collision would mean the
            // same revocation was written twice under one key — which
            // `tests/substrate_uniqueness_behaviour.rs` shows the substrate does
            // not currently enforce through this path, and which is exactly the
            // defect RFC-0957-A2's R11 is about. Masking it would hide the one
            // case that must be seen.
            Err(octo_storage_core::stoolap::Error::UniqueConstraint { index, .. })
                if index == UNIQUE_REVOCATION_INDEX =>
            {
                // The per-capability bound fired, and the read-back tells what
                // the row already there is.
                //
                // * **The reuse made the write byte-identical** — which is the
                //   normal path now that F2.1's reuse is implemented: the row
                //   already holds the `event_id` this call wrote, so RFC-0977's
                //   Rule R11 makes it a no-op. One row, state unchanged, no
                //   error.
                //
                // * **The row there is a different one.** The reuse reads the
                //   stored row and writes it back, so this cannot come from a
                //   second `revoke()` of the same capability — it needs a row
                //   this method did not write (a concurrent writer, or a row
                //   that arrived by another path), and RFC-0978's Rule R9
                //   requires **key conflict** among the distinguishable causes
                //   the error surface carries. It is reported, never swallowed.
                let existing = self
                    .db
                    .query(
                        "SELECT event_id FROM revocation_events WHERE cap_root_hash = ?",
                        (params.1.clone(),),
                    )
                    .map_err(|e| RegistryError::Storage(format!("revoke conflict read: {e}")))?;
                let existing_id = existing
                    .into_iter()
                    .next()
                    .and_then(std::result::Result::ok)
                    .and_then(|row| row.get::<Vec<u8>>(0).ok());

                match existing_id {
                    Some(id) if id == params.0 => Ok(()),
                    Some(id) => Err(RegistryError::RevocationKeyConflict(format!(
                        "a revocation with a different event_id already holds this \
                         capability ({} bytes, first byte {:#04x}); the record offered \
                         a different content address",
                        id.len(),
                        id.first().copied().unwrap_or_default()
                    ))),
                    // The index refused a row that a read cannot find, so the
                    // two disagree. That is not a no-op and not a conflict — it
                    // is a state the substrate should not be in, and it must
                    // surface rather than be guessed at.
                    None => Err(RegistryError::Storage(
                        "revoke: the unique index refused the row, but no row for \
                         this capability can be read back"
                            .to_owned(),
                    )),
                }
            }
            Err(e) => Err(RegistryError::Storage(format!("revoke: {e}"))),
        };
        outcome?;

        // RFC-0957-A2's R19, at the writer: the row this call left in place is
        // classified once, here, and reported if it cannot be attributed. This
        // is the *first sight* half of the trigger, and it matters most on the
        // F2.1 reuse path — the bytes written may be a row this method did not
        // author and cannot attribute.
        self.report_row(&record.cap_root_hash);
        Ok(())
    }

    fn is_revoked(&self, cap_root_hash: &[u8; 32]) -> Result<bool, RegistryError> {
        // **Existence only.** RFC-0977's Rule F6 says a capability is revoked
        // **iff** a revocation event row exists for it, and its §Algorithms note
        // is explicit that "`is_revoked` says so without verifying anything".
        //
        // This used to answer `self.revocation_event(..)?.is_some()`, which
        // rebuilt the record from the row, checked the row's key against the
        // record's content address and verified the Ed25519 signature — and
        // then discarded every bit of it, because only `.is_some()` survived.
        // `lookup_active` answers revocation through this method, so **every
        // capability lookup that hit a revoked capability paid a signature
        // verification for a verdict that does not depend on it.**
        //
        // The attribution is a separate question with a separate caller:
        // `revocation_event` still verifies, and still reports an unverifiable
        // row as `Unattributed` with the revocation standing. Keeping the two
        // apart is what makes the read predicate cheap without weakening it —
        // a row's presence is the predicate, and its signature decides only who
        // is named.
        let rows = self
            .db
            .query(
                "SELECT 1 FROM revocation_events WHERE cap_root_hash = ?",
                (cap_root_hash.to_vec(),),
            )
            .map_err(|e| RegistryError::Storage(format!("is_revoked: {e}")))?;
        Ok(rows.into_iter().next().is_some())
    }

    fn revocation_event(
        &self,
        cap_root_hash: &[u8; 32],
    ) -> Result<Option<(RevocationEventId, RevocationAttribution)>, RegistryError> {
        read_revocation_event(&self.db, cap_root_hash)
    }
}

/// Read one capability's revocation row and say what this node can say about
/// its attribution.
///
/// The row is **checked, not trusted**: the record is rebuilt from the row, the
/// row's key is checked against the record's content address, and the record's
/// signature and DID binding are verified. A row that fails any of those is
/// **unattributed** — the revocation still stands and the revoker is not named
/// (RFC-0977 Rule F5).
///
/// Free-standing so that [`UnattributedSweep`] can classify rows without a
/// registry: the two must not drift into two readings of one row.
///
/// # Errors
///
/// [`RegistryError::Storage`] when the row cannot be read, or when its
/// `event_id` is not 32 bytes — an unreadable row is an error here, and the
/// sweep reports it rather than skipping it.
fn read_revocation_event(
    db: &octo_storage_core::Database,
    cap_root_hash: &[u8; 32],
) -> Result<Option<(RevocationEventId, RevocationAttribution)>, RegistryError> {
    {
        let rows = db
            .query(
                "SELECT event_id, revoked_by_did, revoker_pub, revoked_at_millis_unix, signature \
             FROM revocation_events WHERE cap_root_hash = ?",
                (cap_root_hash.to_vec(),),
            )
            .map_err(|e| RegistryError::Storage(format!("revocation_event: {e}")))?;
        let mut iter = rows.into_iter();
        let Some(row_result) = iter.next() else {
            return Ok(None);
        };
        let row = row_result.map_err(|e| RegistryError::Storage(format!("row: {e}")))?;
        let event_id_raw: Vec<u8> = row
            .get(0)
            .map_err(|e| RegistryError::Storage(format!("event_id: {e}")))?;
        let event_id: [u8; 32] = event_id_raw
            .try_into()
            .map_err(|_| RegistryError::Storage("the event id is not 32 bytes".to_owned()))?;
        let revoked_by_did: String = row
            .get(1)
            .map_err(|e| RegistryError::Storage(format!("revoked_by_did: {e}")))?;
        let revoker_pub: Vec<u8> = row
            .get(2)
            .map_err(|e| RegistryError::Storage(format!("revoker_pub: {e}")))?;
        let revoked_at_millis_unix: i64 = row
            .get(3)
            .map_err(|e| RegistryError::Storage(format!("revoked_at_millis_unix: {e}")))?;
        let signature: Vec<u8> = row
            .get(4)
            .map_err(|e| RegistryError::Storage(format!("signature: {e}")))?;

        let event = RevocationEvent {
            event_id: RevocationEventId::from_bytes(event_id),
            cap_root_hash: *cap_root_hash,
            revoked_by_did,
            revoker_pub,
            revoked_at_millis_unix: revoked_at_millis_unix as u64,
            signature,
        };
        Ok(Some((event.event_id, event.attribution())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unattributed_report::MAX_REPORTED_CAPABILITIES;
    use ed25519_dalek::{Signer, SigningKey};
    use octo_cap_macaroon::BearerCapsule;
    use octo_ident::did_forms::canonical_did_from_key;
    use octo_protocol::authorization::Ed25519SignatureBytes;
    use octo_time::wall::FixedClock;

    fn bearer() -> BearerCapsule {
        BearerCapsule::new([0x42; 32], vec![0x01], [0x55; 64])
    }

    fn reg() -> StoolapHolderRegistry {
        StoolapHolderRegistry::open_in_memory().unwrap()
    }

    fn rec_with_pub(pub_key: [u8; 32]) -> HolderRecord {
        HolderRecord::from_bearer(
            &bearer(),
            &pub_key,
            &octo_ident::test_helpers::sample_did(234),
            [0x33; 32],
            1_700_000_000_000,
        )
    }

    /// A holder record whose `holder_did` is the **canonical** DID of its
    /// key — the shape a revocation's authority check compares against.
    ///
    /// The seed fixes the key pair, so a test can make a holder and a
    /// revocation by the same party.
    fn holder_with_canonical_did(seed: u8, ttl_millis_unix: u64) -> HolderRecord {
        let pub_key = SigningKey::from_bytes(&[seed; 32])
            .verifying_key()
            .to_bytes();
        let did = canonical_did_from_key(&pub_key);
        HolderRecord::from_bearer(
            &bearer(),
            &pub_key,
            did.as_str(),
            [0x33; 32],
            ttl_millis_unix,
        )
    }

    /// A signed revocation record, made by the holder whose key pair the seed
    /// fixes.
    ///
    /// The signature covers the record's **content address** (RFC-0977
    /// Amendment 2, Rule R6), and the record names the holder's canonical
    /// DID beside the verifying key.
    fn signed_revocation(cap_root_hash: [u8; 32], seed: u8) -> RevocationRecord {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let pub_key = signing.verifying_key().to_bytes();
        let mut record = RevocationRecord {
            cap_root_hash,
            revoked_by_did: canonical_did_from_key(&pub_key),
            revoker_pub: pub_key,
            revoked_at_millis_unix: 1_700_000_000_500,
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        let address = record.content_address();
        record.signature = Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));
        record
    }

    #[test]
    fn tv1_lookup_hit() {
        let r = reg();
        let rec = rec_with_pub([0x77; 32]);
        r.insert(rec.clone()).unwrap();
        let got = r.lookup(&rec.cap_root_hash).unwrap();
        assert_eq!(
            got,
            Some(rec),
            "TV1: Lookup Hit must return inserted record"
        );
    }

    #[test]
    fn tv2_lookup_miss() {
        let r = reg();
        let got = r.lookup(&[0xAA; 32]).unwrap();
        assert_eq!(got, None, "TV2: Lookup Miss must return None");
    }

    #[test]
    fn tv3_insert_duplicate_pk() {
        let r = reg();
        let rec = rec_with_pub([0x77; 32]);
        r.insert(rec.clone()).unwrap();
        let err = r.insert(rec.clone()).unwrap_err();
        assert!(
            matches!(err, RegistryError::AlreadyExists),
            "TV3: second insert must fail with AlreadyExists, got {err:?}"
        );
    }

    /// TV4: a revocation is an **event row**, and the holder row does not
    /// carry it. The record is still there after the revoke — the row is
    /// never updated and never deleted — and the capability is not active.
    #[test]
    fn tv4_revoke_then_lookup_active_returns_none() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        let record = signed_revocation(rec.cap_root_hash, 0x77);
        r.revoke(&record).unwrap();

        let after = r.lookup(&rec.cap_root_hash).unwrap();
        assert!(
            after.is_some(),
            "TV4: lookup after revoke must still return the record"
        );
        assert!(
            r.is_revoked(&rec.cap_root_hash).unwrap(),
            "TV4: the revocation is an event row, and the row is there"
        );
        let active = r
            .lookup_active(&rec.cap_root_hash, &FixedClock::new(1_700_000_000_600))
            .unwrap();
        assert!(
            active.record.is_none(),
            "TV4: lookup_active on revoked must return None"
        );
    }

    /// The same revocation written twice is **one row**, and the second write
    /// is a no-op (RFC-0957-A2 Rule R11).
    #[test]
    fn the_same_revocation_written_twice_leaves_one_row() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        let record = signed_revocation(rec.cap_root_hash, 0x77);

        r.revoke(&record).unwrap();
        r.revoke(&record).unwrap();

        let rows =
            r.db.query(
                "SELECT event_id FROM revocation_events WHERE cap_root_hash = ?",
                (rec.cap_root_hash.to_vec(),),
            )
            .unwrap();
        let count = rows.into_iter().count();
        assert_eq!(
            count, 1,
            "the same revocation written twice must leave one row"
        );
    }

    /// A revoke whose revoker is not the holder writes **no row** and leaves
    /// the capability active (RFC-0957-A2 Rule R4).
    #[test]
    fn a_revoke_by_a_stranger_is_refused_and_writes_nothing() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();

        // A stranger's key: the record is well formed and correctly signed,
        // but the stranger is not the holder.
        let record = signed_revocation(rec.cap_root_hash, 0x99);
        let err = r
            .revoke(&record)
            .expect_err("a stranger's revoke must be refused");
        assert!(
            matches!(err, RegistryError::AuthorityNotEstablished(_)),
            "TV-R4: the refusal must name the authority, got {err:?}"
        );

        assert!(
            !r.is_revoked(&rec.cap_root_hash).unwrap(),
            "a refused revoke must leave the capability active"
        );
    }

    /// A record whose signature does not verify is refused, and no row is
    /// written.
    #[test]
    fn a_forged_revocation_is_refused_and_writes_nothing() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();

        let mut record = signed_revocation(rec.cap_root_hash, 0x77);
        record.signature = Ed25519SignatureBytes([0xAB; 64]);
        let err = r
            .revoke(&record)
            .expect_err("a forged revoke must be refused");
        assert!(
            matches!(err, RegistryError::RevocationInvalid(_)),
            "the refusal must name the record, got {err:?}"
        );
        assert!(!r.is_revoked(&rec.cap_root_hash).unwrap());
    }

    #[test]
    fn tv6_four_kind_agnosticism() {
        let r = reg();
        // Insert one per HolderKind.
        let b = HolderRecord::from_bearer(
            &bearer(),
            &[0x77; 32],
            "did:octo:b",
            [0x33; 32],
            1_700_000_000_000,
        );
        r.insert(b.clone()).unwrap();
        let v1 = HolderRecord::from_capability(
            &octo_cap_macaroon::CapabilityTokenLike {
                cap_root_hash: [0x11; 32],
                class: octo_cap_macaroon::CapabilityClass::V1,
            },
            &[0x22; 32],
            "did:octo:v1",
            None,
            1_700_000_000_000,
        );
        r.insert(v1.clone()).unwrap();
        let zk = HolderRecord::from_capability(
            &octo_cap_macaroon::CapabilityTokenLike {
                cap_root_hash: [0x44; 32],
                class: octo_cap_macaroon::CapabilityClass::ZKBearing,
            },
            &[0x55; 32],
            &octo_ident::test_helpers::sample_did(196),
            None,
            1_700_000_000_000,
        );
        r.insert(zk.clone()).unwrap();
        // HopCapability is owned by 0970-a; we test it via direct insert.
        let hop = HolderRecord {
            cap_root_hash: [0x66; 32],
            kind: HolderKind::HopCapability,
            holder_did: octo_ident::test_helpers::sample_did(104),
            holder_pub: vec![0x77; 32],
            audience_did: octo_ident::test_helpers::sample_did(23),
            caveats_canonical: vec![],
            ask_id: None,
            mint_at_millis_unix: 1_700_000_000_000,
            ttl_millis_unix: 1_700_000_000_000,
        };
        r.insert(hop.clone()).unwrap();

        // TV6: each round-trips; lookup returns the same kind byte.
        for expected in [&b, &v1, &zk, &hop] {
            let got = r.lookup(&expected.cap_root_hash).unwrap().unwrap();
            assert_eq!(got.kind, expected.kind, "TV6: kind byte must round-trip");
        }
    }

    #[test]
    fn tv12_lookup_by_ask_unique() {
        let r = reg();
        let ask_id = [0x33; 32];
        let b = HolderRecord::from_bearer(
            &bearer(),
            &[0x77; 32],
            "did:octo:b",
            ask_id,
            1_700_000_000_000,
        );
        r.insert(b.clone()).unwrap();
        // Same (ask_id, kind) → must fail; UNIQUE on (ask_id, kind).
        let b2 = HolderRecord::from_bearer(
            &BearerCapsule::new([0x99; 32], vec![], [0x55; 64]),
            &[0x88; 32],
            "did:octo:b2",
            ask_id,
            1_700_000_000_000,
        );
        let err = r.insert(b2).unwrap_err();
        assert!(
            matches!(err, RegistryError::AlreadyExists),
            "TV12: duplicate (ask_id, kind) must fail AlreadyExists, got {err:?}"
        );
        // Different ask_id, same kind → allowed.
        let b3 = HolderRecord::from_bearer(
            &BearerCapsule::new([0xAA; 32], vec![], [0x55; 64]),
            &[0x77; 32],
            "did:octo:b",
            [0x44; 32],
            1_700_000_000_000,
        );
        r.insert(b3).unwrap();
        // lookup_by_ask returns the first inserted.
        let got = r.lookup_by_ask(&ask_id, HolderKind::Bearer).unwrap();
        assert_eq!(got, Some(b), "TV12: lookup_by_ask returns unique record");
    }

    #[test]
    fn tv13_debug_redaction_holds_across_schema() {
        let r = reg();
        let rec = rec_with_pub([0x77; 32]);
        r.insert(rec.clone()).unwrap();
        // Insert + lookup: ensure the schema round-trip preserves the Debug
        // redaction (manual impl is on the Rust type, not the schema).
        let got = r.lookup(&rec.cap_root_hash).unwrap().unwrap();
        let s = format!("{:?}", got);
        assert!(
            s.contains("redacted"),
            "TV13: expected redaction marker: {s}"
        );
        assert!(!s.contains("7777"), "TV13: leaked holder_pub bytes: {s}");
        assert!(!s.contains("4242"), "TV13: leaked cap_root_hash bytes: {s}");
    }

    #[test]
    fn tv14_revoked_distinct_from_ttl() {
        // A record with ttl_millis_unix=0 is perpetual: lookup_active at any
        // now MUST return Some — as long as it is not revoked.
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 0);
        r.insert(rec.clone()).unwrap();
        let clock = FixedClock::new(u64::MAX);
        let active = r.lookup_active(&rec.cap_root_hash, &clock).unwrap();
        assert!(
            active.record.is_some(),
            "TV14: ttl=0 + not revoked = perpetual active"
        );

        // The revocation is an event row, and it is what makes the record
        // inactive — not a field on the record, and not the clock.
        r.revoke(&signed_revocation(rec.cap_root_hash, 0x77))
            .unwrap();
        let active = r.lookup_active(&rec.cap_root_hash, &clock).unwrap();
        assert!(
            active.record.is_none(),
            "TV14: revoked record must not be active"
        );
    }

    // ---- Mission 0977c: the verdict rides on the answer ----

    /// A source that always gives the same verdict.
    struct FixedFreshness(Staleness);

    impl FreshnessSource for FixedFreshness {
        fn staleness(&self) -> Staleness {
            self.0
        }
    }

    #[test]
    fn a_registry_with_no_source_answers_authoritatively() {
        let r = reg();
        let rec = holder_with_canonical_did(0x51, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        let answer = r
            .lookup_active(&rec.cap_root_hash, &FixedClock::new(1_700_000_000_600))
            .unwrap();
        assert_eq!(answer.staleness, Staleness::Authoritative);
        assert!(answer.is_authoritative());
    }

    #[test]
    fn an_answer_carries_the_verdict_the_source_gives() {
        let r = reg().with_freshness(std::sync::Arc::new(FixedFreshness(Staleness::Stale)));
        // ttl = 0 with a clock at the end of time is a perpetual record, so the
        // only thing under test here is the verdict.
        let rec = holder_with_canonical_did(0x52, 0);
        r.insert(rec.clone()).unwrap();
        let answer = r
            .lookup_active(&rec.cap_root_hash, &FixedClock::new(u64::MAX))
            .unwrap();
        // The record is there, and the node says it is behind. Both halves
        // travel together: a caller cannot see one without the other.
        assert!(answer.record.is_some());
        assert_eq!(answer.staleness, Staleness::Stale);
        assert!(!answer.is_authoritative());
        assert!(
            answer.authoritative_record().is_none(),
            "a caller that needs authority must not act on a stale answer"
        );
    }

    #[test]
    fn the_verdict_rides_on_an_answer_that_carries_no_record() {
        // A caller told "no record" must also be told whether this node could
        // have known of a record it has not applied yet. That is the whole
        // point of the gate: absence is not evidence of absence.
        let r = reg().with_freshness(std::sync::Arc::new(FixedFreshness(Staleness::Unknown)));
        let answer = r
            .lookup_active(&[0x53; 32], &FixedClock::new(1_700_000_000_600))
            .unwrap();
        assert!(answer.record.is_none());
        assert_eq!(answer.staleness, Staleness::Unknown);
        assert!(!answer.is_authoritative());
    }

    #[test]
    fn the_verdict_rides_on_a_revoked_answer_too() {
        let r = reg().with_freshness(std::sync::Arc::new(FixedFreshness(Staleness::Stale)));
        let rec = holder_with_canonical_did(0x54, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        r.revoke(&signed_revocation(rec.cap_root_hash, 0x54))
            .unwrap();
        let answer = r
            .lookup_active(&rec.cap_root_hash, &FixedClock::new(1_700_000_000_600))
            .unwrap();
        assert!(answer.record.is_none(), "a revoked record is not active");
        assert_eq!(answer.staleness, Staleness::Stale);
    }

    // ---- Mission 0969-b1: TV9-I1/I2/I3 atomic insert_dual tests ----

    fn capability_v1(cap_root_hash: [u8; 32]) -> HolderRecord {
        HolderRecord::from_capability(
            &octo_cap_macaroon::CapabilityTokenLike {
                cap_root_hash,
                class: octo_cap_macaroon::CapabilityClass::V1,
            },
            &[0x88; 32],
            &octo_ident::test_helpers::sample_did(207),
            Some([0x33; 32]),
            1_700_000_000_000,
        )
    }

    fn bearer_with_pub_and_hash(
        capsule_hash: [u8; 32],
        holder_pub: [u8; 32],
        ask_id: [u8; 32],
    ) -> HolderRecord {
        HolderRecord::from_bearer(
            &BearerCapsule::new(capsule_hash, vec![0x01, 0x02, 0x03], [0x55; 64]),
            &holder_pub,
            &octo_ident::test_helpers::sample_did(118),
            ask_id,
            1_700_000_000_000,
        )
    }

    /// TV9-I1: `insert_dual` happy path — both records persist atomically.
    /// Mission 0969-b1 AC: `lookup_by_ask(ask_id, HolderKind::Bearer)` returns
    /// the bearer record AND `lookup_by_ask(ask_id, HolderKind::V1)` returns
    /// the capability record after a single `insert_dual` call.
    #[test]
    fn tv9_i1_insert_dual_happy_path() {
        let r = reg();
        let ask_id = [0x33; 32];
        let bearer = bearer_with_pub_and_hash([0x42; 32], [0x77; 32], ask_id);
        let capability = capability_v1([0x11; 32]);

        r.insert_dual(bearer.clone(), capability.clone()).unwrap();

        let bearer_got = r
            .lookup_by_ask(&ask_id, HolderKind::Bearer)
            .unwrap()
            .expect("TV9-I1: bearer must persist after dual insert");
        let cap_got = r
            .lookup_by_ask(&ask_id, HolderKind::V1)
            .unwrap()
            .expect("TV9-I1: capability must persist after dual insert");

        assert_eq!(bearer_got.cap_root_hash, bearer.cap_root_hash);
        assert_eq!(bearer_got.kind, HolderKind::Bearer);
        assert_eq!(cap_got.cap_root_hash, capability.cap_root_hash);
        assert_eq!(cap_got.kind, HolderKind::V1);
    }

    /// TV9-I2: atomicity failure path — capability insert forced to fail
    /// (PK collision with a pre-existing record). Assert: the bearer record
    /// MUST NOT persist. Mission 0969-b1 AC.
    #[test]
    fn tv9_i2_insert_dual_rollback_on_capability_failure() {
        let r = reg();
        let ask_id = [0x33; 32];

        // Pre-existing capability record with the SAME cap_root_hash as the
        // one we're about to dual-insert. This forces a PK collision on the
        // capability insert (UNIQUE on cap_root_hash).
        let pre_cap = capability_v1([0x11; 32]);
        r.insert(pre_cap.clone()).unwrap();

        let bearer = bearer_with_pub_and_hash([0x42; 32], [0x77; 32], ask_id);
        let capability = capability_v1([0x11; 32]); // SAME cap_root_hash → collision

        let err = r
            .insert_dual(bearer.clone(), capability.clone())
            .unwrap_err();
        assert!(
            matches!(err, RegistryError::AlreadyExists),
            "TV9-I2: capability PK collision must surface AlreadyExists, got {err:?}"
        );

        // Bearer MUST NOT persist (atomicity guarantee).
        let bearer_got = r.lookup(&bearer.cap_root_hash).unwrap();
        assert!(
            bearer_got.is_none(),
            "TV9-I2: bearer MUST be rolled back on capability failure, got {bearer_got:?}"
        );
        let bearer_by_ask = r.lookup_by_ask(&ask_id, HolderKind::Bearer).unwrap();
        assert!(
            bearer_by_ask.is_none(),
            "TV9-I2: bearer (by ask_id) MUST NOT persist, got {bearer_by_ask:?}"
        );

        // Pre-existing capability still present (not touched by failed dual).
        let pre_cap_got = r.lookup(&pre_cap.cap_root_hash).unwrap();
        assert_eq!(
            pre_cap_got,
            Some(pre_cap),
            "TV9-I2: pre-existing capability must remain"
        );
    }

    /// TV9-I3: bearer PK collision — `insert_dual` returns AlreadyExists,
    /// capability is never attempted. Mission 0969-b1 AC.
    #[test]
    fn tv9_i3_insert_dual_aborts_on_bearer_pk_collision() {
        let r = reg();
        let ask_id = [0x33; 32];

        // Pre-existing bearer with the SAME cap_root_hash AND same ask_id
        // as the dual-insert input — forces collision on BOTH the PK
        // (`cap_root_hash`) and the `(ask_id, kind)` UNIQUE index.
        let pre_bearer = bearer_with_pub_and_hash([0x42; 32], [0x77; 32], ask_id);
        r.insert(pre_bearer.clone()).unwrap();

        let bearer = bearer_with_pub_and_hash([0x42; 32], [0xAA; 32], ask_id);
        let capability = capability_v1([0x11; 32]);

        let err = r
            .insert_dual(bearer.clone(), capability.clone())
            .unwrap_err();
        assert!(
            matches!(err, RegistryError::AlreadyExists),
            "TV9-I3: bearer PK collision must surface AlreadyExists, got {err:?}"
        );

        // Capability was never attempted → not present.
        let cap_got = r.lookup(&capability.cap_root_hash).unwrap();
        assert!(
            cap_got.is_none(),
            "TV9-I3: capability MUST NOT be attempted on bearer PK collision, got {cap_got:?}"
        );

        // Pre-existing bearer untouched.
        let pre_got = r.lookup(&pre_bearer.cap_root_hash).unwrap();
        assert_eq!(
            pre_got,
            Some(pre_bearer),
            "TV9-I3: pre-existing bearer must remain"
        );
    }

    /// Write a revocation row **directly**, the way a row that arrived over the
    /// row channel is present.
    ///
    /// The registry's own `revoke()` refuses a record that does not check out,
    /// so a row this node cannot attribute can only exist by a path other than
    /// a local revoke — which is exactly why the sweep exists.
    fn forge_unattributed_row(r: &StoolapHolderRegistry, cap_root_hash: [u8; 32]) {
        r.db.execute(
            INSERT_REVOCATION_SQL,
            (
                // Not the content address of any record the row carries, so the
                // row cannot be attributed.
                vec![0xEE; 32],
                cap_root_hash.to_vec(),
                "did:example:forged".to_owned(),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .unwrap();
    }

    /// A row this node cannot attribute is reported **once** by the sweep, and
    /// a second sweep reports nothing new — the trigger is once per row, not per
    /// read and not per sweep.
    #[test]
    fn an_unattributed_row_is_reported_once_by_the_sweep() {
        let r = reg();
        forge_unattributed_row(&r, [0xA1; 32]);

        let first = r.report_unattributed_revocations().unwrap();
        assert_eq!(first.reported, 1, "the sweep must report the row");
        assert_eq!(first.suppressed, 0);

        let second = r.report_unattributed_revocations().unwrap();
        assert_eq!(
            second.reported, 1,
            "a second sweep must not report the same row again"
        );
        assert_eq!(second.suppressed, 0);
    }

    /// A row this node **can** attribute is not reported: the channel carries
    /// unattributed rows only, and reporting every revocation would make it
    /// useless.
    #[test]
    fn an_attributed_row_is_not_reported() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        r.revoke(&signed_revocation(rec.cap_root_hash, 0x77))
            .unwrap();

        let summary = r.report_unattributed_revocations().unwrap();
        assert_eq!(summary.reported, 0);
        assert_eq!(summary.suppressed, 0);
        assert!(!summary.channel_full);
    }

    /// The channel is bounded **in total**: past the cap, rows are counted and
    /// not reported individually, so a peer that receives unbounded rows cannot
    /// make this node's report channel grow without limit.
    #[test]
    fn the_report_channel_is_bounded_in_total() {
        let r = reg();
        let overflow = 5;
        for i in 0..(MAX_REPORTED_CAPABILITIES + overflow) {
            let mut cap = [0u8; 32];
            cap[0] = i as u8;
            cap[1] = 0xC0;
            forge_unattributed_row(&r, cap);
        }

        let summary = r.report_unattributed_revocations().unwrap();
        assert_eq!(
            summary.reported, MAX_REPORTED_CAPABILITIES,
            "the channel must stop reporting at the cap"
        );
        assert_eq!(
            summary.suppressed, overflow as u64,
            "the rows past the cap must be counted, not silently dropped"
        );
        assert!(summary.channel_full);
    }

    /// A row that cannot be **read** is reported rather than skipped: a sweep
    /// that skips rows is a report that cannot be trusted to have covered
    /// anything.
    #[test]
    fn a_row_that_cannot_be_read_is_reported_rather_than_skipped() {
        let r = reg();
        r.db.execute(
            INSERT_REVOCATION_SQL,
            (
                vec![0x01, 0x02, 0x03, 0x04, 0x05], // an event id that is not 32 bytes
                [0xB2; 32].to_vec(),
                "did:example:unreadable".to_owned(),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .unwrap();

        let summary = r.report_unattributed_revocations().unwrap();
        assert_eq!(
            summary.reported, 1,
            "an unreadable row cannot be attributed, so it must be reported"
        );
    }

    /// A revocation is **not** an absence: RFC-0957-A2's R19 forbids serving a
    /// revocation as though it were ordinary, and before `LookupAnswer` carried
    /// the distinction a revoked capability answered the same shape as a
    /// capability that was never minted.
    #[test]
    fn a_revoked_capability_is_distinguishable_from_an_absent_one() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        r.revoke(&signed_revocation(rec.cap_root_hash, 0x77))
            .unwrap();

        let clock = FixedClock::new(1_700_000_000_600);
        let revoked = r.lookup_active(&rec.cap_root_hash, &clock).unwrap();
        let absent = r.lookup_active(&[0xAA; 32], &clock).unwrap();

        assert!(revoked.is_revoked(), "a revoked capability must say so");
        assert!(!absent.is_revoked(), "an absent capability is not revoked");
        assert!(revoked.record.is_none() && absent.record.is_none());
        assert_ne!(
            revoked, absent,
            "the two answers must not be the same value"
        );
    }

    /// The revoker's DID is length-bounded at the substrate, and the bound is
    /// above every DID a legitimate revocation can carry.
    ///
    /// The bound in `v002` is 54 characters. A canonical DID is ten characters
    /// of prefix and at most 44 of base58, so 54 is the ceiling — and the writer
    /// cannot produce anything else, because `RevocationRecord::check` refuses a
    /// record whose DID is not the one its key derives.
    #[test]
    fn no_canonical_revoker_did_exceeds_the_substrate_bound() {
        const BOUND: usize = 54;
        let mut longest = 0usize;
        for seed in 0..20_000u32 {
            let mut key = [0u8; 32];
            key[..4].copy_from_slice(&seed.to_le_bytes());
            let did = canonical_did_from_key(&key);
            longest = longest.max(did.as_str().len());
        }
        assert!(
            longest <= BOUND,
            "a canonical DID of {longest} characters would be refused by the schema's bound of {BOUND}"
        );
        assert!(
            longest >= BOUND - 1,
            "the bound should be tight: the longest observed DID was {longest}"
        );
    }

    /// A row whose revoker DID is longer than the bound is **refused by the
    /// substrate**, so it is never stored — the per-row size bound holds for
    /// rows this crate did not author, not only for the writer's own.
    #[test]
    fn the_substrate_refuses_a_revoker_did_longer_than_the_bound() {
        let r = reg();
        let refused = r.db.execute(
            INSERT_REVOCATION_SQL,
            (
                vec![0xEE; 32],
                [0xE1; 32].to_vec(),
                "d".repeat(55),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        );
        assert!(
            refused.is_err(),
            "a 55-character revoker DID must be refused by the schema's bound"
        );

        // And the row at the bound is accepted, so the bound denies nothing a
        // legitimate revocation carries.
        r.db.execute(
            INSERT_REVOCATION_SQL,
            (
                vec![0xEF; 32],
                [0xE2; 32].to_vec(),
                "d".repeat(54),
                vec![0x11; 32],
                1_700_000_000_500_i64,
                vec![0xAB; 64],
            ),
        )
        .expect("a 54-character revoker DID is within the bound");
    }

    /// An RFC-0979 operational key **cannot** author a revocation for its
    /// identity, so operational-key rotation cannot reach revocation today.
    ///
    /// This is the constraint that makes D8 an RFC-level question rather than a
    /// missing feature. `RevocationRecord::check` requires the record's DID to be
    /// the one its own key derives, so the signing key must be the key that
    /// derives the identity's canonical DID — the **root** key, which RFC-0979
    /// keeps cold and which cannot rotate without moving the DID. No operational
    /// purpose for revocation is allocated (`EnvelopeSign` and `KeyAgreement`
    /// only), and an operational key's DID is a different identity, so even an
    /// allocated purpose would not satisfy the check as it stands.
    #[test]
    fn an_operational_key_cannot_author_a_revocation_for_its_identity() {
        use octo_ident::operational_key::{derive_operational_key, OperationalPurpose};

        let root = SigningKey::from_bytes(&[0x77; 32]);
        let root_pub = root.verifying_key().to_bytes();
        let identity_did = canonical_did_from_key(&root_pub);

        // RFC-0979 derives the operational key from the root's **private** key.
        let operational_seed =
            derive_operational_key(&root.to_bytes(), 1, OperationalPurpose::EnvelopeSign)
                .expect("the derivation succeeds");
        let operational = SigningKey::from_bytes(&operational_seed);
        let operational_pub = operational.verifying_key().to_bytes();

        // The record names the identity and is correctly signed by the
        // operational key over its own content address.
        let mut record = RevocationRecord {
            cap_root_hash: [0x51; 32],
            revoked_by_did: identity_did.clone(),
            revoker_pub: operational_pub,
            revoked_at_millis_unix: 1_700_000_000_500,
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        let address = record.content_address();
        record.signature =
            Ed25519SignatureBytes::from_signature(&operational.sign(address.as_bytes()));

        assert!(
            record.check().is_err(),
            "a revocation signed by an operational key must not check out against the identity's DID"
        );

        // And naming the operational key's own DID would make it a **different**
        // identity's revocation, not this identity's.
        assert_ne!(
            canonical_did_from_key(&operational_pub).as_str(),
            identity_did.as_str(),
            "an operational key derives its own DID, so it cannot revoke for the identity"
        );
    }

    /// The sweep handle classifies the same rows through the **same** channel,
    /// so an observer that outlives the registry cannot become a second reading
    /// of what this node holds.
    #[test]
    fn a_sweep_handle_shares_the_registrys_channel() {
        let r = reg();
        forge_unattributed_row(&r, [0xD1; 32]);

        let sweep = r.unattributed_sweep();
        let summary = sweep.sweep().expect("the handle sweeps");
        assert_eq!(summary.reported, 1);
        assert_eq!(
            r.unattributed_report_summary().reported,
            1,
            "the registry and the handle must see one channel"
        );
        assert_eq!(
            sweep.sweep().expect("the handle sweeps again").reported,
            1,
            "a second sweep through the handle reports nothing new"
        );
    }

    /// The `revoke()` half of the trigger: a writer whose write **reused** an
    /// existing row (RFC-0977 Rule F2.1) leaves an unattributed row in place,
    /// and the hook must report it.
    #[test]
    fn a_revoke_that_reuses_an_unattributed_row_reports_it() {
        let r = reg();
        let rec = holder_with_canonical_did(0x77, 1_700_000_000_000);
        r.insert(rec.clone()).unwrap();
        forge_unattributed_row(&r, rec.cap_root_hash);

        r.revoke(&signed_revocation(rec.cap_root_hash, 0x77))
            .unwrap();

        assert_eq!(
            r.unattributed_report_summary().reported,
            1,
            "the row left in place is the unattributed one, and it must be reported"
        );
    }
}
