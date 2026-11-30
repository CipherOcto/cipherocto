//! Agent substrate — RFC-0011-c §9.10 `[ADD]` signatures.
//!
//! Layer B additions for the `octo agent` subcommand family. The CLI
//! (`octo-cli`, Layer C/D) consumes these types via re-exports from
//! `octo_wallet::{AgentManifest, AgentState, AgentSummary, AgentFilter,
//! CapabilityId, register_agent, ...}`.
//!
//! ## Phase status
//!
//! Phase 1 (this module): types + a process-global in-memory agent
//! registry plus the `register_agent` free function. The 6-step
//! capability validation pipeline (RFC-0002 §Capability Validation)
//! runs in `octo_cap_macaroon` substrate; Phase 1 emits
//! `CapabilityValidationFailed(usize)` only when the substrate signals
//! a failure in a future wiring. The replay protection hook
//! (RFC-0011-c §9.7) likewise defers to the macaroon substrate.
//!
//! ## Determinism contract (RFC-0008 Class B)
//!
//! `register_agent` is a pure function of `(manifest_digest, active_did)`:
//! the same inputs produce the same `agent_id`. Duplicate registrations
//! are detected by `agent_id` equality **and** by the manifest's stable
//! `manifest_id` (the RFC-0873 migration moves the `agent_id` without
//! moving the `manifest_id`), and emit `AgentAlreadyExists`.
//! Cross-replica determinism is preserved as long as the process-global
//! registry state matches; Phase 1 is in-process only.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent_persist;
use crate::error::WalletError;
use crate::identity_record::Did;

/// Process-global in-memory agent registry + cached wallet root for
/// the cross-process persistence boundary.
///
/// Phase 1 (mission 0011-x-s-a-wallet-store-identity
/// §Cross-process Persistence) extends the original in-memory
/// `BTreeMap<Uuid, AgentRecord>` with a lazily-hydrated disk
/// projection: each `register_agent` / `transition_agent` mutates
/// the in-memory map and then persists the projection to
/// `<wallet_root>/agent_registry.json` via [`agent_persist`]. A
/// process restart rehydrates the map from the same file via
/// [`hydrate_from_disk`].
///
/// The static is intentionally `BTreeMap`-keyed by `Uuid` so that
/// iteration order is deterministic across runs (RFC-0008 Class B
/// determinism contract). The lock is acquired on every
/// register/read; the critical sections are O(log n) and contention
/// is negligible for the operator CLI (not a hot loop).
///
/// `wallet_root` is `Some` when the hydration step found a wallet
/// root; `None` when the wallet could not be resolved at hydration
/// time. Mutations with `wallet_root = None` skip the persist step
/// (no-op persistence) so tests that don't set up `OCTO_HOME` keep
/// the in-memory substrate-faithful contract; production code that
/// mutates the registry is expected to run with a valid wallet
/// root.
pub(crate) struct AgentRegistryState {
    /// In-memory records. Source of truth at runtime.
    pub(crate) records: BTreeMap<Uuid, AgentRecord>,
    /// Cached wallet root for the persistence layer. `None` when
    /// hydration could not resolve a wallet root (e.g., `OCTO_HOME`
    /// is unset in a test that doesn't set it up).
    pub(crate) wallet_root: Option<PathBuf>,
    /// The old-to-new `agent_id` mapping the RFC-0873 migration
    /// recorded (Rule F10), old id first.
    ///
    /// It is carried in memory so the persistence layer writes it back
    /// with the records: a registry that was migrated keeps the mapping
    /// that says which agent moved where, and a caller that knew an
    /// agent under its old id can find it under the new one.
    pub(crate) old_to_new_agent_id: BTreeMap<Uuid, Uuid>,
    /// The holder DIDs the RFC-0873 migration **left untouched**, each
    /// named.
    ///
    /// An entry whose holder DID names a key the wallet's identity index
    /// does not hold, or whose holder DID is not an identity form at
    /// all, has nothing to re-mint from. RFC-0873's inventory row says
    /// such a value is left untouched; the point of recording it is
    /// that "left untouched" is a fact the operator should be able to
    /// read, not a silent outcome.
    pub(crate) untouched_holder_dids: Vec<String>,
    /// Why the registry could not be hydrated, when it could not.
    ///
    /// A hydration failure used to be swallowed: the registry started
    /// empty and the caller saw "no agents" — which reads exactly like
    /// an agent list that happens to be empty. The error is recorded
    /// here instead, and the CLI reports it.
    pub(crate) hydration_error: Option<String>,
}

static AGENT_REGISTRY: OnceLock<Mutex<AgentRegistryState>> = OnceLock::new();

/// Accessor for the process-global agent registry. First call
/// hydrates from disk via [`hydrate_from_disk`] (best-effort; an
/// unresolvable wallet root or a missing file is not an error — the
/// in-memory map starts empty and the first mutation's persist step
/// re-resolves the wallet root lazily).
pub(crate) fn registry() -> &'static Mutex<AgentRegistryState> {
    AGENT_REGISTRY.get_or_init(|| match hydrate_from_disk() {
        Ok(hydrated) => Mutex::new(AgentRegistryState {
            records: hydrated.records,
            wallet_root: Some(hydrated.wallet_root),
            old_to_new_agent_id: hydrated.old_to_new_agent_id,
            untouched_holder_dids: hydrated.untouched_holder_dids,
            hydration_error: None,
        }),
        Err(e) => Mutex::new(AgentRegistryState {
            records: BTreeMap::new(),
            wallet_root: None,
            old_to_new_agent_id: BTreeMap::new(),
            untouched_holder_dids: Vec::new(),
            hydration_error: Some(e.to_string()),
        }),
    })
}

/// First-call hydration: open the wallet, read
/// `<wallet_root>/agent_registry.json`, and rebuild the in-memory
/// `BTreeMap<Uuid, AgentRecord>`.
///
/// The `transitioning: bool` flag is RAII-only (RFC-0015-b §X.1) and
/// is **never** persisted; a rehydrated record always starts with
/// `transitioning = false`, which is the correct state for a fresh
/// process boundary (a `transition_agent` in flight when the process
/// died would either have committed its audit event and reset the
/// flag, or aborted; either way the in-memory flag is cleared on
/// rehydration).
fn hydrate_from_disk() -> Result<HydratedRegistry, WalletError> {
    let store = crate::identity_store::WalletStore::open()?;
    let root = store.root().to_path_buf();
    let persisted = agent_persist::load(&root)
        .map_err(|e| WalletError::AgentPersist(format!("hydrate_from_disk load: {e}")))?;

    // RFC-0873 Rules F10/F11: the registry's holder DIDs are rewritten
    // to the canonical identity form, and the `agent_id` of each entry
    // is recomputed over the new holder DID — the id is derived from
    // the holder DID, so rewriting the DID moves the id.
    //
    // **The key source is the wallet's identity index**, which the
    // store above has already migrated (RFC-0873 A6): it holds the
    // canonical DID of every identity it knows, and it knows them by
    // their **key**. A registry entry whose holder DID is a retired hex
    // spelling of a key the index holds is rewritten to that key's
    // canonical DID — whichever of the two retired spellings it was
    // filed under, because the condition is about the key. An entry
    // whose holder DID names a key the index does not hold is left
    // untouched and reported; so is one whose holder DID is not an
    // identity form at all — a placeholder such as
    // `did:octo:determinism-<uuid>` is not an identity, and rewriting
    // it would break the agent path's own equality check. No production
    // path writes such a value; it appears in test fixtures only.
    let migrated =
        agent_persist::migrate_registry_to_canonical(&persisted, &store.canonical_did_by_key());
    let persisted = migrated.registry;
    let untouched_holder_dids = migrated.untouched_holder_dids;

    // The rewritten registry is written back, so the migration is not
    // repeated on the next open and the on-disk file stops carrying
    // legacy spellings.
    //
    // A write failure is **reported**, not swallowed, for the same
    // reason the wallet index's write failure is reported: the file on
    // disk is the cross-process boundary, and a registry that still
    // carries legacy spellings on disk is a fact the operator needs to
    // know about. The next open migrates again and lands on the same
    // records — the migration is deterministic — so nothing is lost by
    // refusing.
    agent_persist::save(&root, &persisted).map_err(|e| {
        WalletError::AgentPersist(format!(
            "hydrate_from_disk: the registry was migrated in memory but could not be written \
             back: {e}. The file on disk still carries the legacy spellings and will be \
             migrated again on the next open."
        ))
    })?;

    let mut records = BTreeMap::new();
    for (uuid, p) in persisted.records {
        records.insert(
            uuid,
            AgentRecord {
                manifest: p.manifest,
                holder_did: Did::from(p.holder_did.as_str()),
                registered_at_unix: p.registered_at_unix,
                state: p.state,
                transitioning: false,
                signature_stale: p.signature_stale,
            },
        );
    }
    Ok(HydratedRegistry {
        records,
        wallet_root: root,
        old_to_new_agent_id: migrated.old_to_new_agent_id,
        untouched_holder_dids,
    })
}

/// What the agent registry's hydration reads off disk.
struct HydratedRegistry {
    /// The records, keyed by `agent_id`.
    records: BTreeMap<Uuid, AgentRecord>,
    /// The wallet root the registry file lives under.
    wallet_root: PathBuf,
    /// The old-to-new `agent_id` mapping the migration recorded.
    old_to_new_agent_id: BTreeMap<Uuid, Uuid>,
    /// The holder DIDs the migration left untouched.
    untouched_holder_dids: Vec<String>,
}

/// Persist the in-memory records to disk. Best-effort by design: if
/// `wallet_root` is `None` (the hydration step could not resolve a
/// wallet root), this is a no-op. Callers should treat the
/// `Err(_)` return as fail-closed and roll back the in-memory
/// mutation that triggered the persist call.
///
/// The wallet directory is created lazily on first persist
/// (mirroring the wallet's own lazy-create-on-first-write contract
/// per `WalletStore::open` AC-4 — the open step does not create
/// directories). This lets the agent registry live alongside
/// `store.json` from the very first `register_agent` call.
///
/// The `&AgentRegistryState` borrow (rather than `&Mutex<...>`) lets
/// the caller drop the lock before invoking the helper, mirroring
/// the audit-rollback pattern in `transition_agent`: the in-memory
/// mutation runs inside the lock; the IO runs outside.
pub(crate) fn persist_state(state: &AgentRegistryState) -> Result<(), WalletError> {
    let Some(wallet_root) = state.wallet_root.as_deref() else {
        return Ok(());
    };
    // Lazy-create the wallet directory if it does not exist yet
    // (the wallet substrate's AC-4 contract — `WalletStore::open`
    // does not create directories; the first write does).
    std::fs::create_dir_all(wallet_root)
        .map_err(|e| WalletError::AgentPersist(format!("persist_state mkdir: {e}")))?;
    let persisted = agent_persist::PersistedRegistry {
        records: state
            .records
            .iter()
            .map(|(uuid, r)| {
                (
                    *uuid,
                    agent_persist::PersistedRecord {
                        manifest: r.manifest.clone(),
                        holder_did: r.holder_did.as_str().to_owned(),
                        registered_at_unix: r.registered_at_unix,
                        state: r.state,
                        signature_stale: r.signature_stale,
                    },
                )
            })
            .collect(),
        // The old-to-new `agent_id` mapping the migration recorded
        // (RFC-0873 Rule F10) is carried through the write, so a
        // registry that was migrated keeps the mapping that says which
        // agent moved where.
        old_to_new_agent_id: state.old_to_new_agent_id.clone(),
    };
    agent_persist::save(wallet_root, &persisted)
        .map_err(|e| WalletError::AgentPersist(format!("persist_state save: {e}")))
}

#[derive(Debug, Clone)]
pub(crate) struct AgentRecord {
    #[allow(dead_code)]
    // Deferred cleanup: separate mission scope.
    pub(crate) manifest: AgentManifest,
    #[allow(dead_code)]
    // Deferred cleanup: separate mission scope.
    pub(crate) holder_did: Did,
    #[allow(dead_code)]
    // Deferred cleanup: separate mission scope.
    pub(crate) registered_at_unix: u64,
    /// Current lifecycle state (RFC-0015-a §6.1). Defaults to
    /// `Registered` for records created by `register_agent`; mutated
    /// additively by `transition_agent` on `Registered → Running` and
    /// `Running → Terminated` edges. Terminal state is
    /// `Terminated` (no further transitions permitted).
    pub(crate) state: AgentState,
    /// In-flight transition flag for `AlreadyInTransition` activation
    /// (RFC-0015-b §X.1). `false` for records not currently in a
    /// transition; set to `true` inside the canonical GLOBAL
    /// `std::sync::Mutex` lock during a `transition_agent`
    /// invocation, reset to `false` by the RAII guard on scope exit.
    /// Additive; forward-compat for future persistence serialization
    /// (the struct is currently in-memory only).
    pub(crate) transitioning: bool,
    /// Whether the manifest's `signature_hex` no longer signs the bytes
    /// on disk.
    ///
    /// Set by the RFC-0873 migration: rewriting the manifest's holder
    /// DID changes the manifest's canonical JSON, and the holder's
    /// signature was made over the pre-migration JSON. The holder's key
    /// is not available at migration time, so the signature cannot be
    /// re-made there; the residual is recorded and surfaced instead of
    /// being hidden. A record registered normally is never stale.
    pub(crate) signature_stale: bool,
}

/// Canonical agent manifest wire form — RFC-0002 §Agent Manifest.
///
/// `signature_hex` is the holder's Ed25519 signature over the canonical
/// JSON form of the remaining fields (RFC-0002 §Agent Manifest wire
/// contract). The 6-step validation pipeline (RFC-0002 §Capability
/// Validation) verifies this signature at step 1; Phase 1 accepts the
/// field structurally and defers signature verification to the
/// macaroon substrate (wired by future amendment).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentManifest {
    /// Stable manifest identifier (UUIDv5 over `(holder_did, label,
    /// created_at_unix)` or the operator-supplied id from the manifest
    /// file — Phase 1 accepts any UUIDv4 string).
    pub manifest_id: Uuid,
    /// Holder DID — RFC-0010 form. Must equal the `active_did` passed
    /// to `register_agent` (RFC-0002 §Agent Manifest §Holder Binding).
    pub holder_did: String,
    /// Optional operator-supplied label (e.g., `"build-runner-01"`).
    /// Stored in substrate, surfaced through `AgentSummary::label`.
    #[serde(default)]
    pub label: Option<String>,
    /// Unix seconds at which the manifest was authored.
    pub created_at_unix: u64,
    /// Holder signature over the canonical JSON (RFC-0002 §Agent
    /// Manifest §Signature). Phase 1 stores the bytes; verification
    /// defers to the macaroon substrate.
    pub signature_hex: String,
}

impl AgentManifest {
    /// Parse an `AgentManifest` from its canonical JSON wire form.
    ///
    /// Returns `WalletError::ManifestParse { path, reason }` with the
    /// caller-supplied `path` label on failure. The CLI passes the
    /// `--manifest-path` value so operator errors surface the file
    /// they specified.
    pub fn from_json(path: &str, body: &str) -> Result<Self, WalletError> {
        serde_json::from_str::<Self>(body).map_err(|e| WalletError::ManifestParse {
            path: path.to_string(),
            reason: format!("{e}"),
        })
    }

    /// Deterministic BLAKE3-256 digest of the manifest (RFC-0002 §Agent
    /// Manifest §Canonical Hash). Used as the replay-protection
    /// identifier (RFC-0011-c §9.7) and surfaced through
    /// `AgentCreateOutput::manifest_digest`.
    pub fn digest_hex(&self) -> String {
        // Canonical serialization: serde_json's default ordering is
        // field-declaration order on this struct (no `serde(skip)` /
        // `#[serde(flatten)]` indirection), which is stable across
        // compilations.
        let canonical = serde_json::to_vec(self)
            .expect("AgentManifest serialization is infallible (no custom Serialize impls)");
        let digest = octo_cap_macaroon::blake3_hash(&canonical);
        hex::encode(&digest[..])
    }
}

/// Agent lifecycle state — RFC-0002 §Agent Lifecycle.
///
/// `#[non_exhaustive]` per `docs/architecture/design-principles.md`
/// §Extension over enumeration: future states (e.g., `Suspended`,
/// `Draining`) land additively without breaking matchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AgentState {
    /// Registered with the wallet substrate; not yet running. The
    /// `Registered` state is the terminal state for `octo agent
    /// create` (RFC-0011-c §9.3.1).
    Registered,
    /// Currently running under `octo-runtime` (RFC-0011-c §9.3.2
    /// `agent run`). Wired by `0011-c-agent-run-subcommand`.
    Running,
    /// Terminated (RFC-0011-c §9.3.4 `agent destroy`). Terminal state.
    Terminated,
}

impl AgentState {
    /// Stable lowercase label for envelope rendering.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentState::Registered => "registered",
            AgentState::Running => "running",
            AgentState::Terminated => "terminated",
        }
    }

    /// Iterate all known stable states (canonical ordering).
    ///
    /// Used by `octo-cli` `parse_state_filter` to enumerate valid
    /// `--state` argument values without duplicating the label list
    /// per-crate. Backwards-compat: state additions land via
    /// `#[non_exhaustive]` on the enum and `iter()` returns a fixed
    /// slice of the three Phase 1 stable states, so future enum
    /// extensions do not break callers that iterate the slice.
    #[must_use]
    pub fn iter() -> &'static [AgentState] {
        &[
            AgentState::Registered,
            AgentState::Running,
            AgentState::Terminated,
        ]
    }
}

/// One row of `list_owned_agents` — RFC-0011-c §9.10 `AgentSummary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSummary {
    /// Deterministic `agent_id` derived from `(manifest_digest,
    /// active_did)`.
    pub agent_id: Uuid,
    /// Subject DID (RFC-0010 form). Mirrors `AgentManifest::holder_did`
    /// at registration time.
    pub holder_did: String,
    /// Lifecycle state.
    pub state: AgentState,
    /// Optional operator label.
    pub label: Option<String>,
    /// Unix seconds at which the agent was registered.
    pub registered_at_unix: u64,
    /// BLAKE3-256 digest of the canonical manifest (RFC-0002 §Agent
    /// Manifest §Canonical Hash).
    pub manifest_digest: String,
}

/// Filter for `list_owned_agents` — RFC-0011-c §9.10.
///
/// Phase 1 only uses `holder_did` (the rest land with
/// `0011-c-agent-list-subcommand`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFilter {
    /// Restrict to a specific holder DID (RFC-0010 form).
    pub holder_did: Option<String>,
    /// Restrict to a specific lifecycle state.
    pub state: Option<AgentState>,
    /// Maximum rows returned (`None` = no cap; substrate applies a
    /// hard ceiling of 1024).
    pub limit: Option<usize>,
    /// Opaque cursor (forward-compat for Phase 2).
    pub cursor: Option<String>,
}

/// Capability root identifier — RFC-0011-c §9.10 `CapabilityId`.
///
/// 32-byte identifier for the macaroon referenced by `capability_root`
/// in the `register_agent` signature. The CLI parses the operator's
/// `--capability-root <hex>` argument into this newtype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CapabilityId(pub [u8; 32]);

/// Receipt returned by `transition_agent` — RFC-0015-a Appendix A
/// (operative intent; missions reference `TransitionReceipt`).
///
/// Captures the full transition audit trail in one substrate-faithful
/// projection: the canonical `agent_id`, the typed `previous_state` +
/// `current_state` pair (matches the `AgentState` enum byte-for-byte),
/// the unix-seconds timestamp at which the substrate applied the
/// transition (best-effort wall-clock per `cli_fns::now_unix_secs`),
/// and the 32-byte BLAKE3-256 chain-hash of the audit event that
/// committed this transition (CLI surfaces as Hex32 per
/// `OctoCliError::InvalidStateTransition` mirror pattern).
///
/// # Layer discipline + field-level invariants
///
/// - `agent_id` is the canonical UUID (RFC-0010 form) of the
///   transitioned record (the registry stores the manifest's
///   `manifest_id` as the agent key — `transition_agent` returns it
///   verbatim).
/// - `previous_state` and `current_state` are typed `AgentState`
///   variants; the CLI converts to `as_str()` at the envelope
///   boundary for stable wire form (`registered` / `running` /
///   `terminated`).
/// - `transitioned_at_unix` is best-effort `SystemTime::now()`;
///   Phase 2 follow-on swaps to the substrate monotonic clock per
///   RFC-0008 Class B determinism.
/// - `audit_log_entry` is the canonical chain-hash from
///   `append_agent_transition_event`; `None` only when the state transition
///   was an idempotent self-transition (no audit event emitted per
///   RFC-0015-a §6.1 idempotency contract) OR when the audit append
///   was rolled back (function never returns in that case, so
///   `Some(_)` is the only invariant at the receipt level).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionReceipt {
    /// Canonical UUID of the transitioned agent.
    pub agent_id: Uuid,
    /// State before the transition.
    pub previous_state: AgentState,
    /// State after the transition.
    pub current_state: AgentState,
    /// Unix-seconds timestamp at which the substrate applied the
    /// transition.
    pub transitioned_at_unix: u64,
    /// BLAKE3-256 chain-hash of the audit event that committed this
    /// transition (Hex32 wire form per RFC-0015-a Appendix A).
    pub audit_log_entry: [u8; 32],
}

/// Best-effort wall-clock for `transitioned_at_unix` (Phase 2 unblock).
/// Routes through `cli_fns::now_unix_secs` so the wall-clock source
/// is single-sourced (RFC-0015 §6.2.5 substrate-faithful invariant).
fn now_unix_secs() -> u64 {
    crate::cli_fns::now_unix_secs()
}

/// Transition an agent's lifecycle state — RFC-0015-a §6.1.
///
/// State-machine guard (per RFC-0015-a Appendix A):
/// - `Registered → Running`: valid (`run` mission)
/// - `Running → Terminated`: valid (`destroy` mission)
/// - `Terminated → *`: rejected (`InvalidStateTransition`; terminal state)
/// - `Registered → Terminated`: rejected (`InvalidStateTransition`;
///   skipping `Running` is not a valid edge)
/// - self-transition `state == target`: idempotent success, returns
///   `TransitionReceipt` with `previous_state == current_state` and
///   `audit_log_entry == [0u8; 32]` (no audit event emitted per the
///   §6.1 idempotency contract — re-running a `run` against an
///   already-running agent is a no-op, not a duplicate audit event).
///
/// # Caller-attestation + security (RFC-0011 §Lifecycle Requirements)
///
/// `caller_did` MUST match the agent's `holder_did`; on mismatch,
/// `ForbiddenHolderMismatch` is returned (multi-DID enumeration
/// prevention). Lookup-first ordering: the substrate resolves the
/// record, verifies the holder DID, and only then reads the state —
/// never branches on the holder DID before the lookup.
///
/// # Audit append + rollback contract (RFC-0015-a §6.1)
///
/// On a successful state-machine transition, this function constructs
/// an `AuditEvent` with `event_kind = AuditEventKind::AgentTransition
/// { agent_id, from, to, reason }` (the variant is cfg-gated via
/// `octo-audit-internal`) and calls `append_agent_transition_event`
/// to commit it to the sink. If the audit append fails (e.g., sink not configured,
/// feature flag off, IO error), the state transition is ROLLED BACK
/// to the previous state and `WalletError::AuditUnavailable` is
/// returned. The `agent_id` lookup result is consumed before the
/// rollback so the caller-attestation check is not re-run.
///
/// # Reason scrubbing
///
/// If `reason.is_some()`, `validate_reason` is invoked first (256-byte
/// cap + control-character rejection per RFC-0015 §6.2.5); the
/// scrubbed reason is stored in the audit event payload.
pub fn transition_agent(
    caller_did: &Did,
    uuid: Uuid,
    target: AgentState,
    reason: Option<&str>,
) -> Result<TransitionReceipt, WalletError> {
    // 1. Reason scrub: control-char + length check (RFC-0015 §6.2.5).
    //    No-op when `reason` is `None`.
    if let Some(r) = reason {
        validate_reason(r)?;
    }

    // 2. Lock the registry. `WalletError::Config` on poisoning
    //    (fail-closed per the established `octo-wallet` pattern —
    //    other call sites in this module use the same mapping).
    let mut state = registry()
        .lock()
        .map_err(|_| WalletError::Config("agent registry mutex poisoned".to_string()))?;

    // 3. Point lookup + caller-attestation. `AgentNotFound` is the
    //    substrate-faithful miss variant; `ForbiddenHolderMismatch`
    //    is the multi-DID enumeration prevention guard.
    let record = state
        .records
        .get_mut(&uuid)
        .ok_or(WalletError::AgentNotFound(uuid))?;

    if record.holder_did.as_str() != caller_did.as_str() {
        return Err(WalletError::ForbiddenHolderMismatch);
    }

    let from = record.state;

    // 4. Self-transition idempotency (RFC-0015-a §6.1 contract).
    //    No audit event emitted; `audit_log_entry` is zeroed per the
    //    TransitionReceipt invariant comment.
    if from == target {
        return Ok(TransitionReceipt {
            agent_id: uuid,
            previous_state: from,
            current_state: from,
            transitioned_at_unix: now_unix_secs(),
            audit_log_entry: [0u8; 32],
        });
    }

    // 5. State-machine guard. The two valid edges are
    //    `Registered → Running` (run mission) and
    //    `Running → Terminated` (destroy mission). All other
    //    transitions are rejected with `InvalidStateTransition`.
    let valid_edge = matches!(
        (from, target),
        (AgentState::Registered, AgentState::Running)
            | (AgentState::Running, AgentState::Terminated)
    );
    if !valid_edge {
        return Err(WalletError::InvalidStateTransition { from, to: target });
    }

    // 6. In-flight flag activation (RFC-0015-b §X.1). Reads the
    //    `transitioning` flag INSIDE the canonical GLOBAL
    //    `std::sync::Mutex` lock; on `true`, returns
    //    `AlreadyInTransition(uuid)` WITHOUT state mutation and
    //    WITHOUT audit append. On `false`, sets the flag; the flag
    //    is reset to `false` on BOTH the success-return and
    //    audit-rollback early-return paths below (explicit reset;
    //    `record` borrow is held throughout so the lock-and-reset
    //    pair is atomic from any concurrent caller's perspective).
    if record.transitioning {
        return Err(WalletError::AlreadyInTransition(uuid));
    }
    record.transitioning = true;

    // 6. Apply state mutation. Persist follows; if it fails, we
    //    roll back to `from`. The audit append is the LAST step so
    //    a persist failure is observable before the audit event is
    //    committed (mirrors the audit-rollback pattern of "audit is
    //    the final commit").
    record.state = target;
    let transitioned_at_unix = now_unix_secs();

    // 6.5 Persist the in-memory state to disk (mission
    //     0011-x-s-a-wallet-store-identity §Cross-process
    //     Persistence). On failure, roll back the in-memory state
    //     mutation to `from` AND reset the in-flight flag, mirroring
    //     the audit-rollback contract. The `&state` borrow is
    //     released after the call so the rollback's re-borrow via
    //     `state.records.get_mut(&uuid)` is allowed.
    if let Err(e) = persist_state(&state) {
        if let Some(r) = state.records.get_mut(&uuid) {
            r.state = from;
            r.transitioning = false;
        }
        return Err(e);
    }

    // 7. Build + append the audit event. The `AgentTransition`
    //    variant is cfg-gated via `octo-audit-internal`; when the
    //    feature is off, this branch is unreachable, so the
    //    function falls through to `WalletError::AuditUnavailable`
    //    (fail-closed per the audit append + rollback contract).
    #[cfg(feature = "octo-audit-internal")]
    let audit_result = {
        use octo_audit::audit_write::{append_agent_transition_event, AgentTransitionPayload};
        let payload = AgentTransitionPayload {
            agent_id: uuid,
            from: from.as_str().to_owned(),
            to: target.as_str().to_owned(),
            reason: reason.map(str::to_owned),
        };
        append_agent_transition_event(&payload, transitioned_at_unix)
            .map_err(|e| WalletError::AuditUnavailable(format!("{e:?}")))
    };

    #[cfg(not(feature = "octo-audit-internal"))]
    let audit_result: Result<[u8; 32], WalletError> = Err(WalletError::AuditUnavailable(
        "octo-audit-internal feature not enabled (RFC-0015-a §6.5 paired-acceptance bridge)"
            .to_string(),
    ));

    // 8. Audit append + rollback contract (RFC-0015-a §6.1). On
    //    audit failure, the state mutation is rolled back to `from`
    //    AND the in-flight flag is reset before the function returns
    //    so the registry remains consistent and concurrent callers
    //    can re-attempt the transition. The disk is already at
    //    `target` (the persist step succeeded), so the in-memory
    //    rollback leaves the registry temporarily divergent; the
    //    next mutation's persist step will resync the disk.
    let chain_hash = match audit_result {
        Ok(hash) => hash,
        Err(e) => {
            if let Some(r) = state.records.get_mut(&uuid) {
                r.state = from;
                r.transitioning = false;
            }
            return Err(e);
        }
    };

    // 9. Success path: reset the in-flight flag before returning
    //    so concurrent callers can proceed.
    if let Some(r) = state.records.get_mut(&uuid) {
        r.transitioning = false;
    }

    Ok(TransitionReceipt {
        agent_id: uuid,
        previous_state: from,
        current_state: target,
        transitioned_at_unix,
        audit_log_entry: chain_hash,
    })
}

/// List all agents owned by the caller-attested DID, filtered server-side
/// (RFC-0015 §6.2.1).
///
/// SECURITY: HIGH (caller-attestation pattern per RFC-0011
/// §Lifecycle Requirements). The `caller_did` MUST be the
/// caller-attested active DID; the substrate enforces
/// `filter.holder_did.is_none() || filter.holder_did == caller_did`
/// (`ForbiddenHolderMismatch` on mismatch, multi-DID enumeration
/// prevention).
///
/// Sorting: `registered_at_unix DESC` with secondary sort by `agent_id`
/// ASC for determinism (per RFC-0008 Class B). Limit: clamp at 1024
/// (substrate hard ceiling per RFC-0015 §6.2.1). Cursor: opaque token
/// reserved for Phase 2 (currently ignored). Read-only: no state
/// mutation.
pub fn list_owned_agents(
    caller_did: &Did,
    filter: &AgentFilter,
) -> Result<Vec<AgentSummary>, WalletError> {
    let effective_holder = filter
        .holder_did
        .as_deref()
        .unwrap_or_else(|| caller_did.as_str());
    if effective_holder != caller_did.as_str() {
        return Err(WalletError::ForbiddenHolderMismatch);
    }

    let limit = filter.limit.unwrap_or(1024).min(1024);

    let registry = registry()
        .lock()
        .map_err(|_| WalletError::Config("agent registry mutex poisoned".to_string()))?;

    let mut summaries: Vec<AgentSummary> = registry
        .records
        .values()
        .filter(|record| record.holder_did.as_str() == effective_holder)
        .filter(|record| match filter.state {
            Some(s) => record.state == s,
            None => true,
        })
        .map(|record| AgentSummary {
            agent_id: record.manifest.manifest_id,
            holder_did: record.holder_did.as_str().to_owned(),
            state: record.state,
            label: record.manifest.label.clone(),
            registered_at_unix: record.registered_at_unix,
            manifest_digest: record.manifest.digest_hex(),
        })
        .collect();

    summaries.sort_by(|a, b| {
        b.registered_at_unix
            .cmp(&a.registered_at_unix)
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });
    summaries.truncate(limit);
    Ok(summaries)
}

/// Point lookup of an agent manifest by canonical UUID
/// (RFC-0015 §6.2.6).
///
/// Substrate-faithful to the in-memory `BTreeMap<Uuid, AgentRecord>`
/// registry. Returns the canonical `AgentManifest` on hit;
/// `WalletError::AgentNotFound(uuid)` on miss. Caller-attestation
/// enforced: caller DID must equal the agent's holder DID or
/// `WalletError::ForbiddenHolderMismatch` is raised. No mutation.
pub fn lookup_agent(caller_did: &Did, uuid: Uuid) -> Result<AgentManifest, WalletError> {
    let registry = registry()
        .lock()
        .map_err(|_| WalletError::Config("agent registry mutex poisoned".to_string()))?;

    let record = registry
        .records
        .get(&uuid)
        .ok_or(WalletError::AgentNotFound(uuid))?;

    // RFC-0015-b §X.2 existence-leak closure: normalize the not-owned
    // case to `AgentNotFound` so a caller cannot probe for Uuids
    // belonging to other DIDs. The `ForbiddenHolderMismatch` variant
    // remains reserved for `transition_agent` caller-attestation per
    // parent RFC-0015-a §6.1 (2).
    if record.holder_did.as_str() != caller_did.as_str() {
        return Err(WalletError::AgentNotFound(uuid));
    }

    Ok(record.manifest.clone())
}

/// Why the agent registry could not be hydrated, when it could not.
///
/// A registry that could not be read is not an empty registry. The
/// error is recorded here so a caller can tell the two apart instead of
/// reading "no agents" for a registry it never read.
#[must_use]
pub fn agent_registry_hydration_error() -> Option<String> {
    registry()
        .lock()
        .map_or(None, |state| state.hydration_error.clone())
}

/// Register an agent into a registry state, refusing a duplicate.
///
/// The decision lives in its own function so it can be exercised
/// without the process-global registry: `crate::cli_fns::register_agent`
/// locks the global state, calls this, and persists the result.
///
/// Two refusals, in this order:
///
/// 1. the derived `agent_id` is already a key of the registry — the
///    operator submitted the same manifest twice;
/// 2. a record for the **same manifest id and the same holder** is
///    already there. The second refusal is what RFC-0873 forces: the
///    migration moves the `agent_id` of an already-registered agent
///    (the manifest's digest covers the `signature_hex` the rewrite
///    leaves stale), so the id alone cannot recognise the agent, and
///    without the second refusal a re-registration would insert a
///    second record for one agent.
///
/// The holder is compared canonically (RFC-0873 Rule F4), so a retired
/// spelling of the holder DID and its canonical form are one identity.
pub(crate) fn register_into_state(
    state: &mut AgentRegistryState,
    manifest: &AgentManifest,
    active_did: &Did,
) -> Result<Uuid, WalletError> {
    let agent_id = crate::agent_id::agent_id_for(manifest, active_did.as_str());
    if state.records.contains_key(&agent_id) {
        return Err(WalletError::AgentAlreadyExists(agent_id));
    }
    if let Some(existing) = existing_agent_id(
        state
            .records
            .iter()
            .map(|(key, record)| (*key, &record.manifest, record.holder_did.as_str())),
        manifest.manifest_id,
        active_did.as_str(),
    ) {
        return Err(WalletError::AgentAlreadyExists(existing));
    }
    let registered_at_unix = crate::cli_fns::now_unix_secs();
    state.records.insert(
        agent_id,
        AgentRecord {
            manifest: manifest.clone(),
            holder_did: active_did.clone(),
            registered_at_unix,
            state: AgentState::Registered,
            transitioning: false,
            // A freshly registered manifest carries the holder's own
            // signature over the manifest as submitted, so it is not
            // stale.
            signature_stale: false,
        },
    );
    Ok(agent_id)
}

/// The registry key of the record that already holds the agent with
/// this manifest id for this holder — if one exists.
///
/// **Why the manifest id and not the `agent_id`.** RFC-0873: the
/// migrated `agent_id` is derived over the **rewritten** manifest, whose
/// digest covers the manifest's `signature_hex`, and the holder's
/// signature covers the manifest's canonical JSON — so rewriting the
/// holder DID changes the signature, the digest, and with them the id.
/// The migrated id is therefore *not* the id the register path derives
/// for the same agent, and comparing `agent_id`s alone cannot detect
/// that the agent is already registered: a re-registration of an
/// already-migrated agent would land on a second id and insert a
/// second record for one agent. The manifest's `manifest_id` is the
/// agent's stable identifier, and the migration does not touch it, so
/// it is what the register path compares.
///
/// The holder is compared **canonically** (RFC-0873 Rule F4): a retired
/// spelling of the holder DID and its canonical form are one identity,
/// so a re-registration under either spelling is the same agent. A
/// holder that cannot be read as an identity compares as "not the same",
/// so a non-identity placeholder never blocks a registration.
#[must_use]
pub fn existing_agent_id<'a, I>(entries: I, manifest_id: Uuid, holder_did: &str) -> Option<Uuid>
where
    I: IntoIterator<Item = (Uuid, &'a AgentManifest, &'a str)>,
{
    entries
        .into_iter()
        .find_map(|(key, manifest, record_holder)| {
            (manifest.manifest_id == manifest_id
                && octo_ident::did_forms::identity_dids_equal(record_holder, holder_did))
            .then_some(key)
        })
}

/// The agents whose stored manifest carries a **stale signature**.
///
/// RFC-0002 §Agent Manifest: the `signature_hex` is the holder's
/// signature over the canonical JSON of the manifest's other fields.
/// The RFC-0873 migration rewrites the manifest's holder DID, so that
/// JSON changes and the signature no longer signs the bytes on disk.
/// The holder's key is not at hand at migration time, so the signature
/// cannot be re-made there; the residual is recorded instead of being
/// hidden, and this list is how a caller learns of it.
///
/// Each entry is the manifest's id (the id `octo agent list` shows)
/// and the record's holder DID.
#[must_use]
pub fn stale_signature_agents() -> Vec<(Uuid, String)> {
    registry()
        .lock()
        .map(|state| {
            state
                .records
                .values()
                .filter(|record| record.signature_stale)
                .map(|record| {
                    (
                        record.manifest.manifest_id,
                        record.holder_did.as_str().to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The holder DIDs the RFC-0873 migration **left untouched**.
///
/// An entry whose holder DID names a key the wallet's identity index
/// does not hold, or whose holder DID is not an identity form at all,
/// is left as it was: there is no key to re-mint it from, and guessing
/// a form for it would be a guess.
///
/// The list is the report. RFC-0873's inventory row says such a value
/// is left untouched; a caller that reads this list learns which
/// entries that was.
#[must_use]
pub fn uncanonical_agent_holder_dids() -> Vec<String> {
    registry()
        .lock()
        .map(|state| state.untouched_holder_dids.clone())
        .unwrap_or_default()
}

/// The `agent_id` an agent had **before** the RFC-0873 migration, if it
/// moved.
///
/// The agent's `agent_id` is a content address — a UUIDv5 over the
/// manifest digest and the holder DID — so canonicalizing the holder DID
/// moves it (RFC-0873 Rule F10). A caller that knew an agent under its
/// old id asks this for the id it now has.
///
/// The mapping is recorded by the migration and persisted in the
/// registry file, so the answer survives the process that computed it.
#[must_use]
pub fn agent_id_after_migration(old_agent_id: Uuid) -> Option<Uuid> {
    let registry = registry().lock().ok()?;
    registry.old_to_new_agent_id.get(&old_agent_id).copied()
}

/// Point lookup of an agent state by canonical UUID
/// (RFC-0015 §6.2.6 + RFC-0011-c §9.3.5 attach precondition).
///
/// Substrate-faithful to the in-memory `BTreeMap<Uuid, AgentRecord>`
/// registry. Returns the current `AgentState` on hit; `AgentNotFound`
/// on miss. Caller-attestation enforced: caller DID must equal the
/// agent's holder DID or `ForbiddenHolderMismatch` is raised
/// (multi-DID enumeration prevention). No mutation; lock released
/// before return (state read is `Copy`).
///
/// Used by the `octo agent attach` subcommand to gate
/// `OctoCliError::AgentNotRunning(Uuid)` (exit 48) — read-only
/// precondition per RFC-0011-c §9.3.5.
pub fn read_agent_state(caller_did: &Did, uuid: Uuid) -> Result<AgentState, WalletError> {
    let registry = registry()
        .lock()
        .map_err(|_| WalletError::Config("agent registry mutex poisoned".to_string()))?;

    let record = registry
        .records
        .get(&uuid)
        .ok_or(WalletError::AgentNotFound(uuid))?;

    if record.holder_did.as_str() != caller_did.as_str() {
        return Err(WalletError::ForbiddenHolderMismatch);
    }

    Ok(record.state)
}

/// Substrate-faithful control-character filter primitive
/// (RFC-0015 §6.2.5).
///
/// Returns:
/// - `Ok(())` if `reason` is empty OR contains only ASCII printable +
///   non-control Unicode (`U+0020+`).
/// - `Err(WalletError::ReasonContainsControlChars(<U+XXXX>))` if
///   `reason` contains any control character in `U+0000`-`U+001F` or
///   `U+007F`. The variant carries the offending character as a
///   `String` in hex-escaped code-point notation (e.g., `<U+001B>`
///   for ESC), NEVER the raw byte — `Display` impl MUST NOT echo
///   attacker bytes back to the terminal.
/// - `Err(WalletError::ReasonTooLong(len))` if `reason.len() > 256`.
///
/// Pure function on UTF-8 input; no IO, no state mutation.
pub fn validate_reason(reason: &str) -> Result<(), WalletError> {
    const REASON_MAX_BYTES: usize = 256;

    if reason.len() > REASON_MAX_BYTES {
        return Err(WalletError::ReasonTooLong(reason.len()));
    }

    for ch in reason.chars() {
        let cp = ch as u32;
        if (cp < 0x20) || cp == 0x7F {
            return Err(WalletError::ReasonContainsControlChars(format!(
                "<U+{cp:04X}>"
            )));
        }
    }

    Ok(())
}

impl CapabilityId {
    /// Parse a 64-char lowercase hex string into a `CapabilityId`.
    ///
    /// # Errors
    /// Returns `WalletError::InvalidSlotId` on any non-hex byte or
    /// length mismatch (the substrate uses the same variant for all
    /// raw-bytes parsing failures per RFC-0011 §Error Handling).
    pub fn from_hex(s: &str) -> Result<Self, WalletError> {
        if s.len() != 64 {
            return Err(WalletError::InvalidSlotId(format!(
                "capability_root must be 64 hex chars (got {})",
                s.len()
            )));
        }
        let mut out = [0u8; 32];
        hex::decode_to_slice(s, &mut out).map_err(|e| WalletError::InvalidSlotId(e.to_string()))?;
        Ok(Self(out))
    }
}

// ===========================================================================
// §9.3.7 companion amendment — `AgentRegistry` trait façade
// ===========================================================================

/// Per-extension trait for agent registry backends (RFC-0011-c §9.3.7
/// companion amendment; per-extension-crates pattern per
/// `docs/architecture/design-principles.md` §User extensibility).
///
/// Mirrors the `RevocationStore` trait shape (RFC-0011-c §F.7.5
/// paired amendment) so future persistence adapters (Layer D
/// crates — e.g., `octo-wallet-agents-sql`) can be dropped in
/// without modifying the substrate. The default impl is
/// `InMemoryAgentRegistry` — a thin façade over the existing
/// process-global `AGENT_REGISTRY` static + free-fn surface.
///
/// # Substrate-faithful contract
///
/// Implementors MUST preserve:
/// - **Determinism** (RFC-0008 Class B) — the same `(manifest,
///   active_did)` produces the same `agent_id`.
/// - **Caller-attestation** (RFC-0011 §Lifecycle Requirements) — the
///   `caller_did` MUST equal the agent's holder DID on lookup +
///   transition paths; mismatch → `ForbiddenHolderMismatch` on write
///   paths or `AgentNotFound` on read paths (per RFC-0015-b §X.2
///   existence-leak closure).
/// - **State-machine guard** (RFC-0015-a §6.1) — `Registered →
///   Running` and `Running → Terminated` only; all other
///   transitions are `InvalidStateTransition`.
/// - **Audit append + rollback** — `transition_agent` MUST append
///   an `AgentTransition` audit event; on append failure, roll
///   back the state mutation AND reset the in-flight flag.
pub trait AgentRegistry: Send + Sync + std::fmt::Debug {
    /// Register a new agent (RFC-0011-c §9.3.1).
    ///
    /// Deterministic in `(manifest, active_did)`. Idempotent on
    /// duplicate `agent_id` — returns `AgentAlreadyExists`.
    fn register_agent(
        &self,
        manifest: &AgentManifest,
        capability_root: &CapabilityId,
        active_did: &Did,
    ) -> Result<Uuid, WalletError>;

    /// State-machine transition (RFC-0015-a §6.1).
    ///
    /// Caller-attested. Self-transition idempotent (no audit event).
    /// Audit append + rollback on audit failure.
    ///
    /// **Preconditions (impls MUST satisfy):**
    /// - MUST invoke `validate_reason(reason)` on the `reason`
    ///   parameter BEFORE any state mutation. Per RFC-0015 §6.2.5
    ///   the free fn rejects ESC/control bytes; trait impls inherit
    ///   the same guard by routing through the free fn or by
    ///   replicating the control-char filter.
    /// - MUST preserve the `octo-audit-internal` feature-gate
    ///   pattern (per RFC-0015-a §6.5 paired-acceptance bridge).
    ///   The gate is the compile-time cfg, not a runtime
    ///   registration step. Append failure triggers fail-CLOSED
    ///   rollback (never silently swallow the append).
    fn transition_agent(
        &self,
        caller_did: &Did,
        agent_id: Uuid,
        target: AgentState,
        reason: Option<&str>,
    ) -> Result<TransitionReceipt, WalletError>;

    /// Point lookup of the canonical manifest (RFC-0015 §6.2.6).
    fn lookup_agent(&self, caller_did: &Did, agent_id: Uuid) -> Result<AgentManifest, WalletError>;

    /// Point lookup of the current state (RFC-0015 §6.2.6 +
    /// RFC-0011-c §9.3.5 attach precondition).
    fn read_agent_state(&self, caller_did: &Did, agent_id: Uuid)
        -> Result<AgentState, WalletError>;

    /// Caller-attested list with server-side filter (RFC-0015
    /// §6.2.1). Sorting: `registered_at_unix DESC` + `agent_id ASC`.
    fn list_owned_agents(
        &self,
        caller_did: &Did,
        filter: &AgentFilter,
    ) -> Result<Vec<AgentSummary>, WalletError>;

    /// Per-impl diagnostic identity (used by `tracing::error!` for
    /// substrate observability sites; matches the
    /// `RevocationStore::kind` convention from RFC-0011-c §F.7.5).
    fn kind(&self) -> &'static str;
}

/// In-memory default implementation of `AgentRegistry` — thin
/// façade over the existing free-fn surface (RFC-0011-c §9.3.7).
///
/// Every method delegates to the corresponding free function in
/// this module or `crate::cli_fns::register_agent`. The free-fn
/// surface remains the canonical entry point (CLI consumes it
/// directly); the trait exists to provide a future swap-point for
/// persistence adapters per `docs/architecture/design-principles.md`
/// §User extensibility. Zero behavioral change vs. the free-fn
/// path (substrate-faithful by construction — `InMemoryAgentRegistry`
/// IS the free-fn surface).
#[derive(Debug, Default, Clone, Copy)]
pub struct InMemoryAgentRegistry;

impl AgentRegistry for InMemoryAgentRegistry {
    fn register_agent(
        &self,
        manifest: &AgentManifest,
        capability_root: &CapabilityId,
        active_did: &Did,
    ) -> Result<Uuid, WalletError> {
        crate::cli_fns::register_agent(manifest, capability_root, active_did)
    }

    fn transition_agent(
        &self,
        caller_did: &Did,
        agent_id: Uuid,
        target: AgentState,
        reason: Option<&str>,
    ) -> Result<TransitionReceipt, WalletError> {
        transition_agent(caller_did, agent_id, target, reason)
    }

    fn lookup_agent(&self, caller_did: &Did, agent_id: Uuid) -> Result<AgentManifest, WalletError> {
        lookup_agent(caller_did, agent_id)
    }

    fn read_agent_state(
        &self,
        caller_did: &Did,
        agent_id: Uuid,
    ) -> Result<AgentState, WalletError> {
        read_agent_state(caller_did, agent_id)
    }

    fn list_owned_agents(
        &self,
        caller_did: &Did,
        filter: &AgentFilter,
    ) -> Result<Vec<AgentSummary>, WalletError> {
        list_owned_agents(caller_did, filter)
    }

    fn kind(&self) -> &'static str {
        "InMemoryAgentRegistry"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> AgentManifest {
        AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: "did:octo:zTest".to_string(),
            label: Some("test".to_string()),
            created_at_unix: 1_700_000_000,
            signature_hex: "00".repeat(64),
        }
    }

    /// The register path refuses a re-registration of an agent whose
    /// `agent_id` moved.
    ///
    /// The RFC-0873 migration rewrites the manifest's holder DID, which
    /// moves the manifest's digest and with it the `agent_id` — so the
    /// id alone cannot recognise the agent. The manifest's
    /// `manifest_id` does not move, so the register path compares it
    /// (and the holder) and refuses the duplicate.
    #[test]
    fn a_re_registration_of_an_agent_whose_id_moved_is_refused() {
        let manifest = sample_manifest();
        let holder = Did::new(manifest.holder_did.clone());
        let mut state = AgentRegistryState {
            records: BTreeMap::new(),
            wallet_root: None,
            old_to_new_agent_id: BTreeMap::new(),
            untouched_holder_dids: Vec::new(),
            hydration_error: None,
        };

        let first = register_into_state(&mut state, &manifest, &holder).expect("registered");
        assert_eq!(state.records.len(), 1, "the agent is registered");

        // The same manifest under the same holder is a duplicate.
        let err = register_into_state(&mut state, &manifest, &holder)
            .expect_err("the same manifest twice is a duplicate");
        assert!(
            matches!(err, WalletError::AgentAlreadyExists(_)),
            "unexpected error: {err:?}"
        );
        assert_eq!(state.records.len(), 1, "and no second record was inserted");

        // The same manifest id under a **different** holder is a
        // different agent: it is registered.
        let other_holder = Did::new("did:octo:zOther".to_owned());
        let second =
            register_into_state(&mut state, &manifest, &other_holder).expect("a second agent");
        assert_ne!(first, second, "a different holder is a different agent");
        assert_eq!(state.records.len(), 2, "both agents are registered");
    }

    #[test]
    fn manifest_roundtrip_json() {
        let m = sample_manifest();
        let s = serde_json::to_string(&m).unwrap();
        let back = AgentManifest::from_json("/dev/null", &s).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn manifest_parse_error_carries_path() {
        let err = AgentManifest::from_json("/tmp/missing.json", "not json").unwrap_err();
        match err {
            WalletError::ManifestParse { path, reason } => {
                assert_eq!(path, "/tmp/missing.json");
                assert!(!reason.is_empty());
            }
            other => panic!("expected ManifestParse, got {other:?}"),
        }
    }

    #[test]
    fn manifest_digest_is_deterministic() {
        let m = sample_manifest();
        assert_eq!(m.digest_hex(), m.digest_hex());
        assert_eq!(64, m.digest_hex().len(), "BLAKE3-256 = 32 bytes = 64 hex");
    }

    #[test]
    fn agent_state_as_str_is_lowercase() {
        assert_eq!(AgentState::Registered.as_str(), "registered");
        assert_eq!(AgentState::Running.as_str(), "running");
        assert_eq!(AgentState::Terminated.as_str(), "terminated");
    }

    #[test]
    fn capability_id_parses_canonical_hex() {
        let hex = "ab".repeat(32);
        let cid = CapabilityId::from_hex(&hex).unwrap();
        assert_eq!(cid.0, [0xab; 32]);
    }

    #[test]
    fn capability_id_rejects_short_hex() {
        let err = CapabilityId::from_hex("abcd").unwrap_err();
        assert!(matches!(err, WalletError::InvalidSlotId(_)));
    }

    #[test]
    fn register_agent_is_deterministic_for_same_inputs() {
        // Determinism contract (RFC-0011-c §9.10, RFC-0008 Class B):
        // for Phase 1, `register_agent` derives `agent_id` from
        // `(manifest, active_did)` only — the `capability_root`
        // argument is accepted in the signature and recorded for the
        // macaroon substrate to consume, but the Phase 1 derivation
        // path (`cli_fns::register_agent`) ignores it (see
        // `#[allow(unused_variables)]` on the parameter). Phase 2
        // will fold `capability_root` into the derivation. This test
        // pins the Phase 1 invariant: calling twice with the same
        // `(manifest, active_did)` MUST surface `AgentAlreadyExists`
        // with the same UUID — proof of reproducibility.
        let manifest = AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: format!("did:octo:determinism-{}", Uuid::new_v4()),
            label: Some("determinism".to_string()),
            created_at_unix: 1_700_000_000,
            signature_hex: "00".repeat(64),
        };
        let cap_root = CapabilityId([0x42; 32]);
        let did = Did::from(manifest.holder_did.as_str());

        let first = crate::cli_fns::register_agent(&manifest, &cap_root, &did)
            .expect("first call must succeed");

        let second = crate::cli_fns::register_agent(&manifest, &cap_root, &did);
        match second {
            Err(WalletError::AgentAlreadyExists(uuid)) => {
                assert_eq!(
                    uuid, first,
                    "second registration MUST surface the same agent_id (deterministic derivation)",
                );
            }
            other => panic!(
                "second registration must return AgentAlreadyExists with the same UUID, got: {other:?}",
            ),
        }
    }

    #[test]
    fn register_agent_distinct_inputs_yield_distinct_ids() {
        // The dual of the determinism contract: distinct
        // `(manifest, did)` pairs MUST yield distinct `agent_id`s
        // (the UUIDv5 derivation is collision-resistant modulo
        // RFC 4122 §4.3). Together with `…_for_same_inputs` this
        // pins the substrate's derivation invariants end-to-end.
        let m_one = AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: format!("did:octo:collision-a-{}", Uuid::new_v4()),
            label: Some("a".to_string()),
            created_at_unix: 1_700_000_001,
            signature_hex: "00".repeat(64),
        };
        let m_two = AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: format!("did:octo:collision-b-{}", Uuid::new_v4()),
            label: Some("b".to_string()),
            created_at_unix: 1_700_000_002,
            signature_hex: "00".repeat(64),
        };
        let cap = CapabilityId([0x07; 32]);
        let did_a = Did::from(m_one.holder_did.as_str());
        let did_b = Did::from(m_two.holder_did.as_str());

        let a = crate::cli_fns::register_agent(&m_one, &cap, &did_a).expect("register a");
        let b = crate::cli_fns::register_agent(&m_two, &cap, &did_b).expect("register b");
        assert_ne!(a, b, "distinct inputs MUST yield distinct agent_ids");
    }

    // ----- Read-path surface tests (RFC-0015 §6.2.1, §6.2.5, §6.2.6) -----

    #[test]
    fn validate_reason_accepts_printable() {
        // RFC-0015 §6.2.5: ASCII printable + non-control Unicode passes.
        assert!(validate_reason("").is_ok());
        assert!(validate_reason("hello world").is_ok());
        assert!(validate_reason("non-control unicode: café — 漢字").is_ok());
    }

    #[test]
    fn validate_reason_rejects_esc_byte() {
        // RFC-0015 §6.2.5: U+001B (ESC) is in the rejected range.
        // Payload must be hex-escaped code-point notation, NEVER the
        // raw byte (pager-hijack mitigation).
        let bad = "evil\u{001B}pager";
        let err = validate_reason(bad).unwrap_err();
        match err {
            WalletError::ReasonContainsControlChars(s) => {
                assert_eq!(s, "<U+001B>", "payload must be hex-escaped, not raw byte");
            }
            other => panic!("expected ReasonContainsControlChars, got {other:?}"),
        }
    }

    #[test]
    fn validate_reason_rejects_del_byte() {
        // RFC-0015 §6.2.5: U+007F (DEL) is also rejected.
        let bad = "post\u{007F}malicious";
        let err = validate_reason(bad).unwrap_err();
        assert!(matches!(err, WalletError::ReasonContainsControlChars(_)));
    }

    #[test]
    fn validate_reason_rejects_oversize() {
        // RFC-0015 §6.2.5: input over 256 bytes fails. Payload carries
        // the offending byte length as usize.
        let too_long = "x".repeat(257);
        let err = validate_reason(&too_long).unwrap_err();
        match err {
            WalletError::ReasonTooLong(len) => assert_eq!(len, 257),
            other => panic!("expected ReasonTooLong, got {other:?}"),
        }
    }

    #[test]
    fn lookup_agent_miss_returns_agent_not_found() {
        // RFC-0015 §6.2.6: unknown UUID returns AgentNotFound with the
        // searched UUID in the payload. Use a random UUID that
        // (statistically) has never been registered.
        let did = Did::from("did:octo:unknown-uuid-test");
        let err = lookup_agent(&did, Uuid::new_v4()).unwrap_err();
        match err {
            WalletError::AgentNotFound(uuid) => {
                assert_eq!(uuid.get_version_num(), 4, "Uuid payload preserved");
            }
            other => panic!("expected AgentNotFound, got {other:?}"),
        }
    }

    #[test]
    fn list_owned_agents_rejects_filter_holder_mismatch() {
        // RFC-0015 §6.2.1: filter.holder_did differs from caller_did
        // MUST raise ForbiddenHolderMismatch (multi-DID enumeration
        // prevention).
        let caller = Did::from("did:octo:caller-a");
        let filter = AgentFilter {
            holder_did: Some("did:octo:something-else".to_string()),
            ..Default::default()
        };
        let err = list_owned_agents(&caller, &filter).unwrap_err();
        assert!(matches!(err, WalletError::ForbiddenHolderMismatch));
    }

    // ----- Write-path surface tests (RFC-0015-a §6.1, Appendix A) -----

    /// Register an agent with deterministic inputs and return its
    /// UUID. Helper for the `transition_agent_*` tests.
    fn register_one() -> (Uuid, Did) {
        let manifest = AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: format!("did:octo:transition-test-{}", Uuid::new_v4()),
            label: Some("transition-test".to_string()),
            created_at_unix: 1_700_000_010,
            signature_hex: "00".repeat(64),
        };
        let cap = CapabilityId([0x05; 32]);
        let did = Did::from(manifest.holder_did.as_str());
        let uuid = crate::cli_fns::register_agent(&manifest, &cap, &did)
            .expect("register_agent must succeed in test");
        (uuid, did)
    }

    #[test]
    fn transition_agent_unknown_uuid_returns_agent_not_found() {
        // RFC-0015-a §6.1: point-lookup miss returns AgentNotFound.
        // The miss happens BEFORE the state-machine guard, so no
        // event lookup, no audit append.
        let did = Did::from("did:octo:transition-miss");
        let err = transition_agent(&did, Uuid::new_v4(), AgentState::Running, None).unwrap_err();
        match err {
            WalletError::AgentNotFound(uuid) => {
                assert_eq!(uuid.get_version_num(), 4);
            }
            other => panic!("expected AgentNotFound, got {other:?}"),
        }
    }

    #[test]
    fn transition_agent_caller_attestation_guard() {
        // RFC-0015-a §6.1 + RFC-0011 §Lifecycle Requirements: caller_did
        // must match record.holder_did. Lookup-first ordering — the
        // lookup succeeds, the holder DID differs, then
        // ForbiddenHolderMismatch is returned (multi-DID enumeration
        // prevention). The error type alone proves the guard fired
        // BEFORE the state-machine transition (lookup-first ordering);
        // the substrate's `ForbiddenHolderMismatch` branch carries no
        // state mutation by construction.
        let (uuid, _holder) = register_one();
        let other = Did::from("did:octo:different-caller");
        let err = transition_agent(&other, uuid, AgentState::Running, None).unwrap_err();
        assert!(matches!(err, WalletError::ForbiddenHolderMismatch));
    }

    #[test]
    fn transition_agent_self_transition_is_idempotent() {
        // RFC-0015-a §6.1 idempotency contract: re-running a
        // `run`-equivalent transition against an already-Running
        // agent MUST be a no-op success (`previous_state == current_state`),
        // NOT a duplicate audit event. The receipt's `audit_log_entry`
        // is zeroed (no audit append path was taken).
        //
        // We can't reach Running without an audit feature, so the
        // self-transition test exercises the Registered → Registered
        // branch which is structurally identical (no audit append,
        // zeroed chain-hash).
        let (uuid, holder) = register_one();
        let receipt =
            transition_agent(&holder, uuid, AgentState::Registered, None).expect("self-transit");
        assert_eq!(receipt.previous_state, AgentState::Registered);
        assert_eq!(receipt.current_state, AgentState::Registered);
        assert_eq!(
            receipt.audit_log_entry, [0u8; 32],
            "self-transition MUST NOT emit an audit event",
        );
    }

    #[test]
    fn transition_agent_rejects_registered_to_terminated() {
        // RFC-0015-a Appendix A state-machine guard: the only valid
        // edge from Registered is Running. Registered → Terminated
        // (skipping Running) MUST be rejected with
        // InvalidStateTransition (the typed `from`/`to` enum payload).
        let (uuid, holder) = register_one();
        let err = transition_agent(&holder, uuid, AgentState::Terminated, None).unwrap_err();
        match err {
            WalletError::InvalidStateTransition { from, to } => {
                assert_eq!(from, AgentState::Registered);
                assert_eq!(to, AgentState::Terminated);
            }
            other => panic!("expected InvalidStateTransition, got {other:?}"),
        }
    }

    #[test]
    fn transition_agent_runs_through_audit_unavailable_fail_closed_path() {
        // Default-build (no `octo-audit-internal` feature): the
        // function reaches step 7 (audit append), the feature-off
        // branch returns AuditUnavailable, step 8 rolls the state
        // mutation back. The caller sees AuditUnavailable.
        //
        // The `#[cfg(feature = "octo-audit-internal")]` branch is
        // exercised when the feature is enabled (separate CI lane);
        // this test pins the feature-off substrate-faithful contract.
        let (uuid, holder) = register_one();
        let err = transition_agent(&holder, uuid, AgentState::Running, None).unwrap_err();
        match err {
            WalletError::AuditUnavailable(msg) => {
                assert!(
                    msg.contains("octo-audit-internal") || msg.contains("sink"),
                    "AuditUnavailable message MUST reference the feature gate or sink state, got: {msg}",
                );
            }
            other => panic!("expected AuditUnavailable, got {other:?}"),
        }
    }

    #[test]
    fn transition_agent_oversize_reason_rejected_before_state_change() {
        // RFC-0015 §6.2.5: validate_reason runs BEFORE the registry
        // lock + lookup; the agent_id never even reaches the
        // caller-attestation path. We use a fresh UUID so any
        // mutation would be impossible (the agent isn't registered)
        // — the test pins the contract that ReasonTooLong surfaces
        // FIRST regardless of agent existence.
        let did = Did::from("did:octo:oversize-reason-test");
        let too_long = "x".repeat(257);
        let err = transition_agent(&did, Uuid::new_v4(), AgentState::Running, Some(&too_long))
            .unwrap_err();
        assert!(matches!(err, WalletError::ReasonTooLong(257)));
    }

    #[test]
    fn transition_agent_control_char_reason_rejected_before_state_change() {
        // RFC-0015 §6.2.5: ESC byte triggers ReasonContainsControlChars
        // (hex-escaped code-point form, never raw byte).
        let did = Did::from("did:octo:ctrl-char-reason-test");
        let bad = "evil\u{001B}pager";
        let err =
            transition_agent(&did, Uuid::new_v4(), AgentState::Running, Some(bad)).unwrap_err();
        match err {
            WalletError::ReasonContainsControlChars(s) => assert_eq!(s, "<U+001B>"),
            other => panic!("expected ReasonContainsControlChars, got {other:?}"),
        }
    }

    #[test]
    fn lookup_agent_not_owned_uuid_normalizes_to_agent_not_found() {
        // RFC-0015-b §X.2 TV-WLT-AGT-25: `lookup_agent` existence-leak
        // closure. The previous behavior returned
        // `ForbiddenHolderMismatch` on caller-DID mismatch, enabling
        // multi-DID enumeration (a caller could probe for Uuids
        // belonging to other DIDs by distinguishing the two error
        // variants). Now both unknown-Uuid and not-owned-Uuid cases
        // normalize to `WalletError::AgentNotFound(uuid)`. The
        // `ForbiddenHolderMismatch` variant remains reserved for
        // `transition_agent` caller-attestation.
        let (uuid, _holder) = register_one();
        let other = Did::from("did:octo:enumeration-attempt");
        let err = lookup_agent(&other, uuid).unwrap_err();
        match err {
            WalletError::AgentNotFound(returned_uuid) => assert_eq!(returned_uuid, uuid),
            other => panic!(
                "expected AgentNotFound (RFC-0015-b §X.2 existence-leak closure), got {other:?}"
            ),
        }
    }

    #[test]
    fn transition_agent_terminal_state_reactivation_rejected() {
        // RFC-0015-b §X.3 TV-WLT-AGT-27: `Terminated → Running`
        // (terminal state reactivation) MUST be rejected with
        // `InvalidStateTransition`. The state-machine guard's
        // `matches!` pattern only permits `(Registered, Running)` and
        // `(Running, Terminated)`; all other edges including
        // `(Terminated, _)` are rejected. We mutate the record state
        // directly in-test (the `octo-audit-internal` feature is off
        // in the default-build test lane, so we cannot reach
        // `Terminated` via `transition_agent` itself).
        let (uuid, holder) = register_one();
        {
            let mut reg = registry().lock().expect("registry lock");
            let record = reg.records.get_mut(&uuid).expect("record exists");
            record.state = AgentState::Terminated;
        }
        let err = transition_agent(&holder, uuid, AgentState::Running, None).unwrap_err();
        match err {
            WalletError::InvalidStateTransition { from, to } => {
                assert_eq!(from, AgentState::Terminated);
                assert_eq!(to, AgentState::Running);
            }
            other => panic!("expected InvalidStateTransition, got {other:?}"),
        }
    }

    #[test]
    fn transition_agent_in_flight_flag_activation_returns_already_in_transition() {
        // RFC-0015-b §X.1 TV-WLT-AGT-29: in-flight flag activation.
        // The canonical GLOBAL `std::sync::Mutex` serializes lock
        // acquisition, so a "concurrent" caller serializes behind
        // the lock. To exercise the in-flight flag path
        // deterministically, we manually set the flag inside a fresh
        // record, then call `transition_agent` and verify it returns
        // `AlreadyInTransition` WITHOUT state mutation. The flag was
        // pre-set by the test (simulating an in-flight transition
        // from another caller); the function observes the flag and
        // rejects WITHOUT mutating it. Cleanup: the flag is reset
        // BEFORE assertions so any assertion panic does not poison
        // the canonical GLOBAL `std::sync::Mutex` and break sibling
        // tests.
        let (uuid, holder) = register_one();

        // Scope 1: pre-set the in-flight flag (simulates a
        // concurrent caller mid-transition). The lock is released
        // BEFORE we call `transition_agent` because
        // `transition_agent` re-acquires the canonical GLOBAL
        // `std::sync::Mutex`; holding it across the call would
        // self-deadlock (std::sync::Mutex is not re-entrant).
        {
            let mut reg = registry().lock().expect("registry lock");
            let record = reg.records.get_mut(&uuid).expect("record exists");
            record.transitioning = true; // simulate in-flight
        } // lock released

        // The flag is set; `transition_agent` observes it inside the
        // freshly-acquired lock and returns `AlreadyInTransition`
        // WITHOUT state mutation and WITHOUT audit append.
        let err = transition_agent(&holder, uuid, AgentState::Running, None).expect_err(
            "in-flight flag set; transition_agent must reject with AlreadyInTransition",
        );

        // Scope 2: cleanup the in-flight flag + capture state-after.
        // Cleanup happens BEFORE assertions so an assertion panic
        // cannot leave the flag stuck on `true` and poison sibling
        // tests that share the canonical GLOBAL
        // `std::sync::Mutex`. Lock is released BEFORE assertions.
        let state_after = {
            let mut reg = registry().lock().expect("registry lock");
            let record = reg.records.get_mut(&uuid).expect("record exists");
            record.transitioning = false; // cleanup
            record.state
        }; // lock released

        assert!(
            matches!(err, WalletError::AlreadyInTransition(_)),
            "expected AlreadyInTransition, got {err:?}"
        );
        assert_eq!(
            state_after,
            AgentState::Registered,
            "no state mutation on in-flight rejection"
        );
    }

    // ===================================================================
    // §9.3.7 AgentRegistry trait façade tests
    // ===================================================================

    #[test]
    fn agent_registry_kind_returns_canonical_string() {
        // Per-impl diagnostic identity (RFC-0011-c §F.7.5); Arc<dyn> dispatch pins object-safety.
        let arc: std::sync::Arc<dyn AgentRegistry> = std::sync::Arc::new(InMemoryAgentRegistry);
        assert_eq!(arc.kind(), "InMemoryAgentRegistry");
    }

    #[test]
    fn agent_registry_send_sync_via_arc() {
        // Compile-time check: `Arc<InMemoryAgentRegistry>` satisfies
        // Send + Sync (per the `AgentRegistry: Send + Sync` super-trait).
        const _: fn() = || {
            fn assert_send_sync<T: Send + Sync>() {}
            assert_send_sync::<InMemoryAgentRegistry>();
            assert_send_sync::<std::sync::Arc<dyn AgentRegistry>>();
        };
    }

    #[test]
    fn agent_registry_dispatches_through_free_fn_surface() {
        // Substrate-faithfulness: the trait façade MUST delegate to
        // the existing free-fn surface with zero behavior change.
        // This test pins the contract by exercising the audit-free
        // paths (register, lookup, read_state, list) via the trait
        // and asserting the same shapes the CLI observes. The
        // `transition_agent` audit-dependent path is covered by the
        // existing transition_agent tests in this module; the trait
        // dispatch adds zero behavior change so a duplicate happy-path
        // test would just exercise the free-fn path twice.
        // `validate_reason` is pure (no `&self`) and intentionally
        // absent from the trait per the no-parallel-abstraction
        // discipline; the free fn is the canonical entry point.
        let registry = InMemoryAgentRegistry;
        let manifest = AgentManifest {
            manifest_id: Uuid::new_v4(),
            holder_did: format!("did:octo:registry-trait-{}", Uuid::new_v4()),
            label: Some("trait-façade".to_string()),
            created_at_unix: 1_700_000_000,
            signature_hex: "00".repeat(64),
        };
        let holder_did = Did::from(manifest.holder_did.as_str());
        let cap = CapabilityId([0x42u8; 32]);

        let agent_id = registry
            .register_agent(&manifest, &cap, &holder_did)
            .expect("register via trait");
        let dup = registry
            .register_agent(&manifest, &cap, &holder_did)
            .expect_err("duplicate must surface AgentAlreadyExists");
        match dup {
            // Pin the UUID-equals-first-registration contract on the
            // trait dispatch path (mirrors the free-fn determinism
            // contract per `register_agent_is_deterministic_for_same
            // _inputs`).
            WalletError::AgentAlreadyExists(returned_id) => {
                assert_eq!(
                    returned_id, agent_id,
                    "duplicate register must surface the original UUID"
                );
            }
            other => panic!("expected AgentAlreadyExists, got {other:?}"),
        }

        // Lookup + state read via trait dispatch.
        let looked_up = registry
            .lookup_agent(&holder_did, agent_id)
            .expect("lookup via trait");
        assert_eq!(looked_up.manifest_id, manifest.manifest_id);
        let state = registry
            .read_agent_state(&holder_did, agent_id)
            .expect("read state via trait");
        assert_eq!(state, AgentState::Registered);

        // List via trait dispatch. Note `AgentSummary.agent_id`
        // mirrors `manifest.manifest_id` (the substrate surfaces the
        // canonical manifest UUID, not the UUIDv5-derived agent_id
        // from the registry key — per RFC-0011-c §9.10 `AgentSummary`
        // field-level invariant).
        //
        // validate_reason tested in free-fn tests above (accepts_printable, rejects_esc_byte).
        let listed = registry
            .list_owned_agents(&holder_did, &AgentFilter::default())
            .expect("list via trait");
        assert!(
            listed.iter().any(|s| s.agent_id == manifest.manifest_id),
            "registered agent must appear in trait-dispatched list"
        );
    }
}
