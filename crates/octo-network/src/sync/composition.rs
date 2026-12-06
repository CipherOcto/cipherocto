//! The composition root: a registry opened **with** the sync, and a freshness
//! source that cannot be forgotten.
//!
//! Two missions name the same missing thing from two directions —
//! `nothing-composes-a-sync-session-and-a-holder-registry` (the freshness
//! source, the persisted advertisement record, the fail-open default) and
//! `the-revocation-row-channel-has-no-composition-root` (revocation delivery,
//! and RFC-0957-A2's R16 becoming enforceable). **This module is that one root.**
//! Landing two roots is the failure mode both missions name: each would carry
//! its own idea of which node kinds replicate, and the second would silently
//! reopen the fail-open decision the first had settled.
//!
//! # What this module decides, and why it is the one place that can
//!
//! **The fail-open default is decided here, not below.** A registry built
//! without a freshness source answers `Authoritative`. That is right for a node
//! that replicates nothing and wrong for a node that should be replicating and
//! cannot, and no layer below this one can tell the two apart — a registry does
//! not know whether its caller intended to replicate. So this module exposes
//! **two** constructors and no third:
//!
//! - [`open_replicating_registry`] — the file is opened **with** the sync, the
//!   session is built, and the source is attached. There is no way to call it
//!   and forget the source.
//! - [`open_unsynced_registry`] — for a node that cannot sync. The registry
//!   answers [`Staleness::Unknown`](octo_protocol::staleness::Staleness::Unknown)
//!   and therefore never yields an authoritative record, which is RFC-0957-A2's
//!   R16: a node that cannot sync MUST NOT serve authoritative answers.
//!
//! **The data directory is decided here too.** The advertisement record is what
//! makes a verdict survive a restart, and a node that wires the gate without a
//! persisted record denies every capability verification after a restart until
//! it hears from the writer again. The record therefore lives at
//! `<octo_home>/network/sync-advertisement-record.bin` — the same
//! `<octo_home>/network/` convention this crate already uses for local gateway
//! identity state — and a caller that names its own path is **refused** rather
//! than silently given a second location, because two roots with two ideas of
//! where a node's memory lives is the same failure as two roots with two ideas
//! of which nodes replicate.
//!
//! See RFC-0957-A2's R14, R16, AC1 and AC7, and RFC-0977's Rule F7.
//!
//! # The three decisions a composition has to make first
//!
//! Mission `the-staleness-gate-has-no-composition-root` named three, and each
//! is settled here rather than left to a caller to get wrong.
//!
//! **1. Which node identity.** `Database::open_with_sync` takes a `node_id`,
//! and `SyncSessionManager::new` derives a `SyncNodeId` from
//! `config.public_key` and `config.mission_id` — a different derivation. A
//! composition that passes both can give the file and the session **two
//! identities**, and the mission was right that nothing said which one a peer
//! sees. This root makes them agree **by construction**: the id handed to the
//! file is `SyncNodeId::derive(&config.public_key, &config.mission_id)`, the
//! same derivation the session performs, so there is no pair for a caller to
//! get wrong.
//!
//! **2. Who owns the integrity key.** The session sets it from the mission key
//! ring — `keyring.transport_key()` — and a caller that sets it too, before or
//! after, silently overwrites one or the other. This root sets it **once**, by
//! building the session over the adapter and never calling
//! `set_integrity_key` itself, so the key ring's derived key is the only one
//! the adapter carries. A caller that reaches the adapter through
//! [`ReplicatingNode::session`] and sets the key again is overwriting the key
//! ring's, and must not.
//!
//! **3. Where the data lives.** A node has at least two files, and the mission
//! was right that nothing said where. This root **derives** the record's path
//! from `octo_home` rather than accepting one, which removes the failure the
//! mission called the sharp edge: a caller cannot mistype a path it does not
//! supply, so a node cannot start with an empty record because the path was
//! wrong. What remains true is narrower and is recorded rather than fixed: a
//! **missing** record file is indistinguishable from a first start, because a
//! node genuinely cannot tell "I never wrote one" from "the path is wrong". The
//! consequence is fail-closed — an empty store answers `Unknown`, which is never
//! authoritative — so the node denies capability verification until it hears
//! from a writer, rather than vouching for anything.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use octo_ident_storage::holder_registry::{StoolapHolderRegistry, UnattributedSweep};
use octo_storage_core::Database;
use octo_sync::config::SyncConfig;
use octo_sync::identity::SyncNodeId;
use octo_sync::session::SyncSessionManager;

/// The advertisement record's file name, under `<octo_home>/network/`.
const ADVERTISEMENT_RECORD_FILE: &str = "sync-advertisement-record.bin";

/// Why a node could not be composed.
#[derive(Debug, thiserror::Error)]
pub enum CompositionError {
    /// The registry's file could not be opened with the sync.
    #[error("the registry's file could not be opened with the sync: {0}")]
    OpenWithSync(String),
    /// The registry's file could not be opened at all.
    #[error("the registry's file could not be opened: {0}")]
    Open(String),
    /// The node's network directory could not be created.
    #[error("the node's network directory at {path} could not be created: {source}")]
    DataDirectory {
        /// The directory that could not be created.
        path: String,
        /// Why.
        source: std::io::Error,
    },
    /// The caller named its own advertisement record.
    #[error(
        "the configuration already names an advertisement record at {0}, and the composition \
         root owns that location: a second location is a second root"
    )]
    AdvertisementPathAlreadySet(String),
    /// The sync session could not be built.
    #[error("the sync session could not be built: {0}")]
    Session(String),
    /// The registry's schema could not be applied.
    #[error("the registry's schema could not be applied: {0}")]
    Schema(String),
    /// The node could not classify the revocations it holds.
    #[error(
        "this node could not report the revocations it cannot attribute: {0}. \
         RFC-0957-A2's R19 makes that report the whole of the remaining defence \
         against an unattributed revocation, so a node that cannot produce it is \
         not opened rather than opened without it"
    )]
    UnattributedReport(String),
}

/// The applied-rows observer a composed node registers.
///
/// The session is Layer B and knows nothing about revocations; this crate holds
/// both and is the one place that can say what a node owes about the rows it
/// holds. Rows that arrive over the row channel are applied by the substrate and
/// never pass through `revoke()`, so without this the report for a row that
/// arrived **while the node was running** would wait for the next open.
struct UnattributedRevocationObserver {
    sweep: UnattributedSweep,
}

impl octo_sync::observer::AppliedRowsObserver for UnattributedRevocationObserver {
    fn on_rows_applied(&self) -> Result<(), String> {
        // The rows are already applied. A sweep that fails is reported as a
        // failure on the apply that triggered it — loud, and never swallowed —
        // because a node that cannot classify what it holds must not look as
        // though it did.
        self.sweep
            .sweep()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// A node whose registry replicates: the registry and the session that carries
/// its rows, composed together.
pub struct ReplicatingNode {
    /// The registry, opened over the file **with** the sync, answering through
    /// the session's freshness source.
    pub registry: StoolapHolderRegistry,
    /// The session whose row channel carries the registry's rows.
    pub session: SyncSessionManager,
}

impl std::fmt::Debug for ReplicatingNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplicatingNode")
            .field("node_id", &self.session.node_id())
            .field("staleness", &self.registry.staleness())
            .finish_non_exhaustive()
    }
}

/// Where this node keeps its advertisement record.
///
/// `<octo_home>/network/sync-advertisement-record.bin` — the same
/// `<octo_home>/network/` convention `mon::local_gateway_identity` already uses.
#[must_use]
pub fn advertisement_record_path(octo_home: &Path) -> PathBuf {
    octo_home.join("network").join(ADVERTISEMENT_RECORD_FILE)
}

/// Compose a node whose registry **replicates**.
///
/// The registry's file is opened with the sync, the session is built over the
/// adapter that open hands back, and the freshness source is the session's own
/// — `octo_sync::freshness::for_session`, which is the whole wiring in one call
/// and cannot be called wrongly. The advertisement record is persisted at
/// [`advertisement_record_path`], so a restart keeps the node's verdict instead
/// of denying every capability verification until it hears from the writer
/// again.
///
/// # Errors
///
/// - [`CompositionError::AdvertisementPathAlreadySet`] when the configuration
///   already names a record: this root owns the location.
/// - [`CompositionError::DataDirectory`] when the node's network directory
///   cannot be created.
/// - [`CompositionError::OpenWithSync`] when the substrate refuses the file.
/// - [`CompositionError::Session`] when the session cannot be built — including
///   when the persisted record exists and does not decode, which is refused
///   rather than read as empty.
/// - [`CompositionError::Schema`] when the registry's schema cannot be applied.
pub fn open_replicating_registry(
    registry_path: &str,
    octo_home: &Path,
    config: SyncConfig,
    mission_root_key: &[u8; 32],
) -> Result<ReplicatingNode, CompositionError> {
    if let Some(existing) = config.advertisement_path.as_ref() {
        return Err(CompositionError::AdvertisementPathAlreadySet(
            existing.display().to_string(),
        ));
    }

    let record_path = advertisement_record_path(octo_home);
    if let Some(parent) = record_path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| CompositionError::DataDirectory {
            path: parent.display().to_string(),
            source,
        })?;
    }

    // One identity: the adapter's node id is the one the session derives, so the
    // substrate and the session agree about who this node is.
    let node_id = SyncNodeId::derive(&config.public_key, &config.mission_id).0;
    let (db, adapter) = Database::open_with_sync(registry_path, config.mission_id, node_id)
        .map_err(|error| CompositionError::OpenWithSync(error.to_string()))?;

    let session = SyncSessionManager::new(
        adapter,
        config.with_advertisement_path(record_path),
        mission_root_key,
    )
    .map_err(|error| CompositionError::Session(error.to_string()))?;

    let freshness = Arc::new(octo_sync::freshness::for_session(&session));
    let registry = StoolapHolderRegistry::open_database_with_freshness(db, freshness)
        .map_err(|error| CompositionError::Schema(error.to_string()))?;

    // RFC-0957-A2's R19, at the root: every revocation this node already holds
    // is classified once, here, and the ones that cannot be attributed are
    // reported through the bounded channel. The rows that arrived over the row
    // channel never passed through `revoke()`, so this is the only place a
    // composed node can be made to look at them. An open that cannot classify
    // its rows **refuses** — a node that cannot produce the report must not
    // serve, because the report is the whole of the remaining defence.
    registry
        .report_unattributed_revocations()
        .map_err(|error| CompositionError::UnattributedReport(error.to_string()))?;

    // The same obligation for the rows that arrive **while the node runs**: the
    // session notifies this observer after it applies anything, and the observer
    // sweeps the same channel — one channel, one bound, one summary.
    session.set_applied_rows_observer(Arc::new(UnattributedRevocationObserver {
        sweep: registry.unattributed_sweep(),
    }));

    Ok(ReplicatingNode { registry, session })
}

/// Compose a node that **cannot sync**.
///
/// The registry answers `Unknown` and therefore never yields an authoritative
/// record, so RFC-0957-A2's R16 is enforceable rather than merely unmet: a node
/// that cannot sync MUST NOT serve authoritative answers.
///
/// # Errors
///
/// - [`CompositionError::Open`] when the file cannot be opened.
/// - [`CompositionError::Schema`] when the registry's schema cannot be applied.
pub fn open_unsynced_registry(
    registry_path: &str,
) -> Result<StoolapHolderRegistry, CompositionError> {
    let db =
        Database::open(registry_path).map_err(|error| CompositionError::Open(error.to_string()))?;
    let registry = StoolapHolderRegistry::open_database_unsynced(db)
        .map_err(|error| CompositionError::Schema(error.to_string()))?;

    // A node that cannot sync still holds revocations, and it still owes the
    // operator the report for the ones it cannot attribute. It answers
    // `Unknown` and never vouches for a record, but R19's obligation does not
    // depend on whether this node replicates.
    registry
        .report_unattributed_revocations()
        .map_err(|error| CompositionError::UnattributedReport(error.to_string()))?;

    Ok(registry)
}
