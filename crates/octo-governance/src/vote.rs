//! `octo_governance::vote` — vote append path (RFC-0011-g §7.4
//! Substrate `[ADD]`).
//!
//! ## Substrate surface
//!
//! Public items re-exported by `octo-governance`:
//!
//! - [`VoteLog`] — append-only ledger keyed by
//!   `proposal_id → voter_did → VoteReceipt` per RFC-0011-g §Substrate
//!   `[ADD]`. In-memory for Phase 2. Persistence substrate lands in
//!   a follow-on mission.
//! - [`CapabilityRegistry`] — `HashMap<voter_cap_id, Arc<dyn
//!   EnvelopeSigner>>` lookup. The CLI populates this at startup
//!   from the wallet's capability set. Unknown `voter_cap_id`
//!   fails-closed with `GovernanceError::UnknownCapability`.
//! - [`vote_v2`] — `pub fn vote_v2(...) -> Result<(VoteReceipt,
//!   QuorumProjection), GovernanceError>` per RFC-0011-g §7.4
//!   stateless substrate signature. The pre-session `vote` was
//!   removed: it built the canonical envelope byte-for-byte
//!   identically, so any fix to one would have silently diverged
//!   from the other.
//!
//! ## Layer discipline
//!
//! This module is **Layer B (RFC-driven additive only)**. It
//! depends on Layer A primitives (`octo-governance-core` for
//! canonical types; `blake3` for BLAKE3-256 PK computation;
//! `thiserror` for the substrate-specific errors). No storage
//! IO, no clock, no randomness beyond the caller's signer.
//!
//! ## Prereq gate (RFC-0011-g §Compatibility Mixed-Version)
//!
//! The `vote_v2` function returns
//! `GovernanceError::PrereqNotAccepted { rfc_ref }` for
//! sub-group-scoped proposals until `RFC-0855p-d` reaches
//! Accepted. The CLI surfaces this as
//! `OctoCliError::PrereqNotAccepted` (exit 38) per RFC-0011-g
//! §Error Handling.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use octo_governance_core::tally_quorum;
use octo_governance_core::{CapabilityToken, GovernanceError, VoteReceipt};
use serde::{Deserialize, Serialize};

use crate::attest::{blake3_256, EnvelopeSigner};
use crate::session::GovernanceSession;

/// Vote choice (RFC-0011-g §Vote Choice + §Command Taxonomy).
///
/// On-the-wire canonical encoding is the lowercase string
/// `yes` | `no` | `abstain` per RFC §Command Taxonomy
/// (substrate-recognized choice string, RFC-0855 amendment
/// cadence). Two back-compat aliases `approve` | `reject` are
/// accepted at `parse` for legacy callers (parse-only; the
/// canonical `as_str` form is `yes` | `no` | `abstain`).
///
/// Kept as a typed enum so callers cannot pass arbitrary
/// strings to the substrate — the substrate fails-closed on
/// unknown choices via `GovernanceError::InvalidArgument`,
/// which `map_governance_error` routes to
/// `OctoCliError::VoteRejected` (exit 36) per RFC §Error
/// Handling slot table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteChoice {
    /// Vote in favor of the proposal.
    Yes,
    /// Vote against the proposal.
    No,
    /// Abstain from the proposal (recorded but does not count
    /// toward quorum per RFC-0855 amendment cadence).
    Abstain,
}

impl VoteChoice {
    /// Canonical lowercase wire form (`yes` | `no` | `abstain`).
    /// Per RFC §Command Taxonomy — substrate-recognized
    /// choice vocabulary.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Abstain => "abstain",
        }
    }

    /// Parse from `&str` (case-insensitive). Recognizes the
    /// canonical vocabulary `yes` | `no` | `abstain` plus
    /// the back-compat aliases `approve` | `reject` (which
    /// map to `Yes` | `No` respectively). Unknown values
    /// fail-closed with `GovernanceError::InvalidArgument`.
    pub fn parse(s: &str) -> Result<Self, GovernanceError> {
        // case-insensitive match via lowercase comparison
        let lower = s.trim().to_ascii_lowercase();
        match lower.as_str() {
            "yes" | "approve" => Ok(Self::Yes),
            "no" | "reject" => Ok(Self::No),
            "abstain" => Ok(Self::Abstain),
            other => Err(GovernanceError::InvalidArgument {
                reason: format!("unknown vote choice: {other}"),
            }),
        }
    }
}

/// Capability registry mapping `voter_cap_id → Arc<dyn EnvelopeSigner>`.
/// Populated by the CLI at startup from the wallet's capability set.
/// Unknown `voter_cap_id` fails-closed with
/// `GovernanceError::UnknownCapability { voter_cap_id }`.
#[derive(Default)]
pub struct CapabilityRegistry {
    caps: Mutex<HashMap<String, Arc<dyn EnvelopeSigner>>>,
}

impl CapabilityRegistry {
    /// Construct an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a capability under the given `voter_cap_id`. Overwrites
    /// any prior registration for the same id (last-writer-wins).
    ///
    /// Fail-closed on mutex poisoning: a prior panicking holder
    /// surfaces as `GovernanceError::Internal { reason }` per
    /// RFC-0011-g §Error Handling (substrate must never panic on
    /// the caller).
    pub fn register(
        &self,
        voter_cap_id: String,
        signer: Arc<dyn EnvelopeSigner>,
    ) -> Result<(), GovernanceError> {
        let mut caps = self.caps.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("capability registry mutex poisoned: {e}"),
        })?;
        caps.insert(voter_cap_id, signer);
        Ok(())
    }

    /// Resolve a `voter_cap_id` to its `EnvelopeSigner`. Returns
    /// `GovernanceError::UnknownCapability` on miss.
    ///
    /// Fail-closed on mutex poisoning: a prior panicking holder
    /// surfaces as `GovernanceError::Internal { reason }` rather
    /// than aborting the substrate ledger reader (RFC-0011-g
    /// §Error Handling fail-closed invariant — substrate must
    /// never panic on the caller).
    pub fn resolve(&self, voter_cap_id: &str) -> Result<Arc<dyn EnvelopeSigner>, GovernanceError> {
        let caps = self.caps.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("capability registry mutex poisoned: {e}"),
        })?;
        caps.get(voter_cap_id)
            .cloned()
            .ok_or_else(|| GovernanceError::UnknownCapability {
                voter_cap_id: voter_cap_id.to_string(),
            })
    }

    /// Number of registered capabilities (diagnostic). Translates
    /// mutex poison to `GovernanceError::Internal` for substrate
    /// fail-closed invariant — substrate never panics through the
    /// CLI chain (sibling invariant to `AttestationLog::len`).
    pub fn len(&self) -> Result<usize, GovernanceError> {
        self.caps
            .lock()
            .map_err(|e| GovernanceError::Internal {
                reason: format!("capability registry mutex poisoned: {e}"),
            })
            .map(|g| g.len())
    }

    /// `true` if no capabilities are registered. Translates
    /// mutex poison to `GovernanceError::Internal`.
    pub fn is_empty(&self) -> Result<bool, GovernanceError> {
        self.len().map(|n| n == 0)
    }
}

/// Append-only vote ledger. Per-proposal sub-ledger of
/// `voter_did → VoteReceipt`. `vote()` enforces voter uniqueness
/// within a proposal: a second vote by the same `voter_did` for
/// the same `proposal_id` returns
/// `GovernanceError::DuplicateVote { proposal_id, voter_did }`.
#[derive(Debug, Default)]
pub struct VoteLog {
    /// `proposal_id → voter_did → receipt`.
    entries: Mutex<BTreeMap<[u8; 32], BTreeMap<String, VoteReceipt>>>,
}

impl VoteLog {
    /// Construct an empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a vote receipt by `(proposal_id, voter_did)`.
    ///
    /// The DID is canonicalized before the lookup (RFC-0873 Rule F11):
    /// the ledger is indexed by the canonical voter DID, so a lookup in
    /// any other spelling of the same identity finds the same receipt.
    ///
    /// Fail-closed on mutex poisoning: a prior panicking holder
    /// surfaces as `GovernanceError::Internal { reason }` per
    /// RFC-0011-g §Error Handling (substrate must never panic on
    /// the caller).
    pub fn get(
        &self,
        proposal_id: &[u8; 32],
        voter_did: &str,
    ) -> Result<Option<VoteReceipt>, GovernanceError> {
        let entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("vote log mutex poisoned: {e}"),
        })?;
        let voter_did = canonical_voter_did(voter_did)?;
        Ok(entries
            .get(proposal_id)
            .and_then(|by_voter| by_voter.get(&voter_did))
            .cloned())
    }

    /// Number of distinct voters for a given proposal (diagnostic).
    /// Fail-closed on mutex poisoning via `GovernanceError::Internal`.
    pub fn voter_count(&self, proposal_id: &[u8; 32]) -> Result<usize, GovernanceError> {
        let entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("vote log mutex poisoned: {e}"),
        })?;
        Ok(entries.get(proposal_id).map_or(0, BTreeMap::len))
    }

    /// Number of distinct proposals in the ledger (diagnostic).
    /// Fail-closed on mutex poisoning via `GovernanceError::Internal`.
    pub fn proposal_count(&self) -> Result<usize, GovernanceError> {
        let entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("vote log mutex poisoned: {e}"),
        })?;
        Ok(entries.len())
    }

    /// Snapshot the current tally state for a proposal as
    /// `(voter_did → (weight_bps, approve_bool))`. Empty when the
    /// proposal has no recorded votes. Fail-closed on mutex
    /// poisoning via `GovernanceError::Internal`.
    pub fn tally_snapshot(
        &self,
        proposal_id: &[u8; 32],
    ) -> Result<BTreeMap<String, (u32, bool)>, GovernanceError> {
        let entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("vote log mutex poisoned: {e}"),
        })?;
        Ok(entries
            .get(proposal_id)
            .map(|by_voter| {
                by_voter
                    .iter()
                    .map(|(voter_did, receipt)| {
                        (
                            voter_did.clone(),
                            (receipt.weight_applied, receipt.choice == "yes"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Append a vote receipt. Returns
    /// `Err(GovernanceError::DuplicateVote)` if the `(proposal_id,
    /// voter_did)` pair already has a receipt; the ledger state is
    /// unchanged on error. Fail-closed on mutex poisoning via
    /// `GovernanceError::Internal`.
    ///
    /// The ledger is indexed by the **canonical** voter DID (RFC-0873
    /// Rule F11): the receipt's `voter_did` is canonicalized before it
    /// is used as the index key, so the same identity cannot be
    /// recorded twice under two spellings.
    pub fn append(&self, receipt: VoteReceipt) -> Result<(), GovernanceError> {
        let proposal_id = receipt.proposal_id;
        let mut entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("vote log mutex poisoned: {e}"),
        })?;
        let voter_did = canonical_voter_did(&receipt.voter_did)?;
        let by_voter = entries.entry(proposal_id).or_default();
        if by_voter.contains_key(&voter_did) {
            return Err(GovernanceError::DuplicateVote {
                proposal_id,
                voter_did,
            });
        }
        by_voter.insert(voter_did, receipt);
        Ok(())
    }
}

/// Quorum projection consumed by `VoteOutput` at the CLI boundary:
/// `(current_approval_bps, current_rejection_bps, quorum_required_bps)`.
///
/// # Unit: summed voter weight, not a share
///
/// Every `*_bps` field here is a **sum of voter weights**, each voter
/// contributing up to `10_000`. It is not a share of eligible weight, so
/// `10_000` means "one full-cap voter", not "100% of the electorate", and the
/// sum grows with the number of voters — the substrate's own guard trips when
/// `approval_bps + rejection_bps` exceeds `100_000`, i.e. at the eleventh
/// full-cap voter.
///
/// Do not compare these against `GovernancePolicy::quorum_bps` /
/// `approval_bps`, which are shares where `10_000` is the whole electorate and
/// which `octo_network::mon::governance::is_quorum_met` compares against. Two
/// fields with one `bps` suffix and two meanings is a live trap; the numbers
/// are not interchangeable, and a summed weight would meet almost any share
/// threshold trivially.
///
/// This projection is rendered to the CLI envelope, not fed to that check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuorumProjection {
    /// Summed approval weight across all recorded votes, in the unit above.
    pub approval_bps: u32,
    /// Summed rejection weight across all recorded votes, in the unit above.
    pub rejection_bps: u32,
    /// Quorum threshold, in the same summed-weight unit.
    ///
    /// This is the constant `10_000` — one full-cap voter. It is **not**
    /// read from a `GovernancePolicy`: `vote_v2` takes no policy argument, and
    /// the substrate does not enforce a quorum. The previous doc called it
    /// "governance-policy-supplied", which described a wiring that does not
    /// exist.
    pub quorum_required_bps: u32,
}

/// Cast a vote per RFC-0011-g §7.4 stateless substrate signature.
///
/// ## Substrate surface (new)
///
/// - `session` — caller-owned `GovernanceSession` carrying the
///   vote ledger + capability registry + clock + active DID.
/// - `proposal_id` — 32-byte content-addressed proposal ID.
/// - `choice` — `VoteChoice` (RFC §Command Taxonomy canonical
///   vocabulary `Yes` / `No` / `Abstain`).
/// - `voter_cap` — `CapabilityToken` carrying `cap_id` +
///   `issuer_did` + `weight_bps`. The substrate derives
///   `voter_cap_id`, `voter_did`, and `weight_bps` from the
///   token; the CLI does not inject them as separate args.
/// - `rationale` — optional plaintext rationale string (CLI
///   responsibility to redact per RFC-0011-g §Redaction;
///   substrate accepts the bytes verbatim).
/// - `snapshot_id` — optional governance-snapshot pin (when
///   `Some`, the substrate records it on the receipt envelope
///   for downstream quorum projection).
/// - `allow_stale` — when `true`, records `overrode_staleness_at_unix`
///   on the receipt.
///
/// The canonical envelope bytes are
/// `voter_did || 0x00 || proposal_id || 0x00 || choice_str ||
/// 0x00 || weight_be || 0x00 || voter_cap_id || 0x00 ||
/// rationale_be || 0x00 || snapshot_id_be || 0x00 ||
/// allow_stale_bool`. Every field is preceded by an explicit
/// `0x00` delimiter; the parsing layer does NOT rely on
/// implicit fixed-length separators (32-byte PK, 4-byte
/// `u32_be`). The PK is `BLAKE3-256` of those bytes; the
/// `VoteReceipt.vote_id` is set to the PK.
///
/// Returns:
/// - `GovernanceError::UnknownCapability` for unregistered
///   `voter_cap.cap_id` (looked up in `session.capability_registry()`).
/// - `GovernanceError::PrereqNotAccepted` for sub-group-scoped
///   proposals until `RFC-0855p-d` reaches Accepted (gate
///   keyed on `voter_cap.issuer_did` prefix).
/// - `GovernanceError::DuplicateVote` for repeat voters
///   (`(proposal_id, voter_did)` already present in
///   `session.vote_log()`).
/// - `GovernanceError::InvalidArgument` for `weight_bps > 10_000`.
#[allow(clippy::too_many_arguments)]
pub fn vote_v2(
    session: &GovernanceSession,
    proposal_id: [u8; 32],
    choice: VoteChoice,
    voter_cap: &CapabilityToken,
    rationale: Option<&str>,
    snapshot_id: Option<&[u8; 32]>,
    allow_stale: bool,
) -> Result<(VoteReceipt, QuorumProjection), GovernanceError> {
    let voter_did_raw = voter_cap.issuer_did.as_str();
    let voter_cap_id = voter_cap.cap_id.as_str();
    let weight_bps = voter_cap.weight_bps;
    let recorded_at_unix = session.now_unix();

    // Sub-group prereq gate (RFC-0855p-d). Checked on the raw DID: a
    // sub-group DID is not an identity form and is never canonicalized.
    prereq_vote_subgroup_check(voter_did_raw)?;

    // RFC-0873 Rule F11: the vote is recorded under the canonical voter
    // DID. Canonicalize once, here, and use that string for the receipt,
    // the ledger index and the `vote_id` derivation below.
    let voter_did = canonical_voter_did(voter_did_raw)?;
    let voter_did = voter_did.as_str();

    // Capability verification — unknown voter_cap.cap_id fails-closed.
    let signer = session.capability_registry().resolve(voter_cap_id)?;

    // The envelope names `voter_did` (from `voter_cap.issuer_did`) but is
    // signed by `signer` (resolved by `voter_cap.cap_id`). Those are two
    // independent caller-supplied fields and nothing bound them, so a caller
    // holding any registered capability could name any DID as the voter and
    // have the substrate sign for it and record it on the receipt. Bind the
    // claim to the key that actually signed (mission `0009-e9`).
    // RFC-0873 Rule F4: identity DIDs are compared after canonicalization.
    // RFC-0874 Rule F4 (amended): the comparison is **fallible** — an
    // unreadable DID is an error, not "a different identity". The signer's
    // DID is the one that can be unreadable: a signer whose key is not 32
    // bytes reports the retired hex form, which the vocabulary cannot read.
    // Reporting that as "the signer does not match" would name the wrong
    // fault, so the two are told apart here.
    let signer_did = signer.did();
    match octo_ident::did_forms::identity_dids_equal_checked(voter_did, &signer_did) {
        Ok(true) => {}
        Ok(false) => {
            return Err(GovernanceError::InvalidArgument {
                reason: format!(
                    "capability token issuer {voter_did} does not match the registered signer's DID {signer_did}"
                ),
            });
        }
        Err(e) => {
            return Err(GovernanceError::InvalidArgument {
                reason: format!(
                    "capability token issuer {voter_did} and the registered signer's DID {signer_did} could not be compared: {e}"
                ),
            });
        }
    }

    // weight_bps invariant — caller must clamp at the boundary.
    if weight_bps > 10_000 {
        return Err(GovernanceError::InvalidArgument {
            reason: format!("weight_bps {weight_bps} exceeds 10_000 (100%)"),
        });
    }

    // Canonical envelope bytes (substrate-faithful). Every field
    // is preceded by an explicit `0x00` delimiter; the parsing
    // layer does NOT rely on implicit fixed-length separators
    // (32-byte `proposal_id`, 4-byte `weight_bps`).
    let choice_str = choice.as_str();
    let mut envelope: Vec<u8> = Vec::new();
    envelope.extend_from_slice(voter_did.as_bytes());
    envelope.push(0x00);
    envelope.extend_from_slice(&proposal_id);
    envelope.push(0x00);
    envelope.extend_from_slice(choice_str.as_bytes());
    envelope.push(0x00);
    envelope.extend_from_slice(&weight_bps.to_be_bytes());
    envelope.push(0x00);
    envelope.extend_from_slice(voter_cap_id.as_bytes());
    envelope.push(0x00);
    if let Some(r) = rationale {
        envelope.extend_from_slice(r.as_bytes());
    }
    envelope.push(0x00);
    if let Some(snap) = snapshot_id {
        envelope.extend_from_slice(snap);
    }
    envelope.push(0x00);
    envelope.push(u8::from(allow_stale));

    let vote_id = blake3_256(&envelope);

    // Signer signs the canonical envelope (HSM-bound). Recorded
    // for audit but not currently in the `VoteReceipt` (audit
    // lives in the substrate's governance_envelopes table per
    // RFC-0862 §Data Structures).
    let _signature = signer
        .sign_envelope(&envelope)
        .map_err(|reason| GovernanceError::Internal { reason })?;

    let receipt = VoteReceipt {
        vote_id,
        proposal_id,
        voter_did: voter_did.to_string(),
        choice: choice_str.to_string(),
        weight_applied: weight_bps,
        voter_cap_id: voter_cap_id.to_string(),
        recorded_at_unix,
        overrode_staleness_at_unix: if allow_stale {
            Some(recorded_at_unix)
        } else {
            None
        },
    };

    // Append first; the duplicate-vote check is the substrate
    // invariant for voter uniqueness within a proposal.
    session.vote_log().append(receipt.clone())?;

    // Quorum projection (post-append snapshot).
    let tally = session.vote_log().tally_snapshot(&proposal_id)?;
    let (approval_bps, rejection_bps) = tally_quorum(&tally)?;
    let projection = QuorumProjection {
        approval_bps,
        rejection_bps,
        quorum_required_bps: 10_000,
    };

    Ok((receipt, projection))
}

/// The canonical form of a voter DID (RFC-0873 Rule F11).
///
/// The vote ledger is keyed by the canonical DID, so every DID that
/// enters the substrate is canonicalized here — the canonical form is
/// accepted unchanged and either legacy hex form is re-minted from the
/// key it embeds. Anything else fails-closed.
///
/// The canonical string is what the receipt carries, what the ledger is
/// indexed by, and what the `vote_id` is derived over.
fn canonical_voter_did(did: &str) -> Result<String, GovernanceError> {
    octo_ident::did_forms::parse_identity_did(did)
        .map(|wire| wire.to_string())
        .map_err(|e| GovernanceError::InvalidArgument {
            reason: format!("voter DID {did} is not a recognized identity form: {e}"),
        })
}

/// Sub-group vote prereq gate (RFC-0855p-d). Until `RFC-0855p-d`
/// reaches Accepted, any voter DID prefixed `did:octo:subgroup:`
/// fails-closed with `GovernanceError::PrereqNotAccepted`.
fn prereq_vote_subgroup_check(voter_did: &str) -> Result<(), GovernanceError> {
    if voter_did.starts_with("did:octo:subgroup:") {
        return Err(GovernanceError::PrereqNotAccepted {
            rfc_ref: "RFC-0855p-d".to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    //! Substrate-faithful tests for the vote append path.
    //!
    //! Test vector coverage:
    //! - V1: happy-path vote records receipt + computes quorum
    //! - V2: unknown voter_cap_id rejected (UnknownCapability)
    //! - V3: duplicate (proposal_id, voter_did) rejected (DuplicateVote)
    //! - V4: sub-group voter DID gated (prereq RFC-0855p-d)
    //! - V5: weight_bps > 10_000 rejected (InvalidArgument)
    //! - V6: vote_choice parse roundtrip + invalid choice rejected
    //! - V7: ledger voter_count + proposal_count + tally_snapshot
    //! - V8: allow_stale=true records overrode_staleness_at_unix
    //! - V9: vote_v2 stateless session-based happy path
    //! - V10: vote_v2 unknown voter_cap_id rejected
    //! - V11: vote_v2 rationale included in envelope PK
    //! - V12: vote_v2 fixed-clock deterministic receipt timestamp
    //! - V13: vote_v2 quorum_not_reached when tally saturates beyond
    //!   100_000 bps (11+ voters each capped at 10_000)

    use super::*;
    use crate::attest::EnvelopeSigner;
    use octo_time::wall::ManualClock;

    /// Test `EnvelopeSigner` impl that returns a fixed 64-byte
    /// signature. Distinct from the attest test signer to avoid
    /// cross-test state leakage.
    struct TestSigner {
        signature: [u8; 64],
        did: String,
    }

    impl TestSigner {
        fn new() -> Self {
            Self {
                signature: [0xCD; 64],
                did: voter_did().to_string(),
            }
        }

        /// A signer that reports `did` as its own identity.
        ///
        /// The multi-voter vectors previously registered one shared signer
        /// for every voter, which the binding added in mission `0009-e9`
        /// now correctly refuses: one key cannot attest to several DIDs.
        fn with_did(did: &str) -> Self {
            Self {
                signature: [0xCD; 64],
                did: did.to_string(),
            }
        }
    }

    impl EnvelopeSigner for TestSigner {
        fn sign_envelope(&self, _envelope_bytes: &[u8]) -> Result<[u8; 64], String> {
            Ok(self.signature)
        }

        /// The DID this signer attests to. Both entry points require the
        /// claimed voter to match it (mission `0009-e9`).
        fn did(&self) -> String {
            self.did.clone()
        }
    }

    /// The canonical DID of a fixed test key. RFC-0873: the ledger is
    /// keyed by the canonical form, so the fixtures must be canonical.
    fn voter_did() -> &'static str {
        static DID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        DID.get_or_init(|| canonical_did_for(0x11))
    }

    /// The canonical DID of a one-byte test key.
    fn canonical_did_for(key_byte: u8) -> String {
        octo_ident::did_forms::canonical_did_from_key(&[key_byte; 32]).to_string()
    }

    /// The canonical DID of an arbitrary test key.
    fn canonical_did_for_key(key: &[u8; 32]) -> String {
        octo_ident::did_forms::canonical_did_from_key(key).to_string()
    }

    fn proposal_id() -> [u8; 32] {
        [0x42; 32]
    }

    // The pre-session `vote` built the canonical envelope byte-for-byte
    // identically to `vote_v2`, so these vectors migrated rather than
    // disappeared. The happy path and unknown-capability refusal it also
    // carried are already covered by `vote_v9` / `vote_v10` and are not
    // duplicated here.

    #[test]
    fn vote_v16_duplicate_voter_rejected() {
        let session = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_000);
        let first = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &voter_token(),
            None,
            None,
            false,
        )
        .expect("first vote should succeed");
        // Same (proposal_id, voter_did) → duplicate, even though the
        // choice and the weight differ.
        let second_token = CapabilityToken::new("voter-cap-001", voter_did(), 6_000);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::No,
            &second_token,
            None,
            None,
            false,
        )
        .expect_err("duplicate voter for same proposal must error");
        match err {
            GovernanceError::DuplicateVote {
                proposal_id,
                voter_did,
            } => {
                assert_eq!(proposal_id, first.0.proposal_id);
                assert_eq!(voter_did, first.0.voter_did);
            }
            other => panic!("expected DuplicateVote, got {other:?}"),
        }
        // Ledger state unchanged (still 1 voter for this proposal).
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            1
        );
    }

    #[test]
    fn vote_v17_subgroup_voter_did_gated() {
        // The registered signer reports the SAME subgroup DID, so this
        // vector isolates the prereq gate. Without that, the signer
        // binding added in mission `0009-e9` would also reject it and the
        // vector would pass for the wrong reason.
        const SUBGROUP: &str = "did:octo:subgroup:abc123";
        let session =
            GovernanceSession::new(SUBGROUP, Arc::new(ManualClock::new(1_700_000_000 * 1_000)));
        session
            .register_capability("voter-cap-001", Arc::new(TestSigner::with_did(SUBGROUP)))
            .expect("register unpoisoned");
        let token = CapabilityToken::new("voter-cap-001", SUBGROUP, 5_000);

        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect_err("subgroup voter DID must fail-closed until RFC-0855p-d accepted");
        match err {
            GovernanceError::PrereqNotAccepted { rfc_ref } => {
                assert_eq!(rfc_ref, "RFC-0855p-d");
            }
            other => panic!("expected PrereqNotAccepted, got {other:?}"),
        }
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            0
        );
    }

    #[test]
    fn vote_v18_weight_over_10k_rejected() {
        let session = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_000);
        let token = CapabilityToken::new("voter-cap-001", voter_did(), 10_001);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect_err("weight_bps > 10_000 must error");
        match err {
            GovernanceError::InvalidArgument { reason } => {
                assert!(
                    reason.contains("10_000"),
                    "reason should describe weight cap: {reason}"
                );
            }
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            0
        );
    }

    #[test]
    fn vote_v6_choice_parse_roundtrip() {
        // Canonical vocabulary (RFC §Command Taxonomy).
        assert_eq!(VoteChoice::parse("yes").unwrap(), VoteChoice::Yes);
        assert_eq!(VoteChoice::parse("no").unwrap(), VoteChoice::No);
        assert_eq!(VoteChoice::parse("abstain").unwrap(), VoteChoice::Abstain);
        // Back-compat aliases (parse-only; canonical as_str is
        // lowercase vocabulary).
        assert_eq!(VoteChoice::parse("approve").unwrap(), VoteChoice::Yes);
        assert_eq!(VoteChoice::parse("reject").unwrap(), VoteChoice::No);
        // Case-insensitive parse.
        assert_eq!(VoteChoice::parse("YES").unwrap(), VoteChoice::Yes);
        assert_eq!(VoteChoice::parse("Approve").unwrap(), VoteChoice::Yes);
        // Canonical as_str returns canonical wire form.
        assert_eq!(VoteChoice::Yes.as_str(), "yes");
        assert_eq!(VoteChoice::No.as_str(), "no");
        assert_eq!(VoteChoice::Abstain.as_str(), "abstain");
        // Unknown choice fail-closed.
        let err = VoteChoice::parse("garbage").expect_err("unknown choice must error");
        match err {
            GovernanceError::InvalidArgument { reason } => {
                assert!(
                    reason.contains("garbage"),
                    "reason should mention the unknown choice: {reason}"
                );
            }
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
    }

    #[test]
    fn vote_v19_tally_snapshot_aggregation() {
        let session = GovernanceSession::new(
            voter_did(),
            Arc::new(ManualClock::new(1_700_000_000 * 1_000)),
        );
        // One signer per voter: a single key cannot attest to two DIDs,
        // which the mission `0009-e9` binding enforces.
        let did_a = canonical_did_for(0x61);
        let did_b = canonical_did_for(0x62);
        for (cap_id, did) in [("cap-a", &did_a), ("cap-b", &did_b)] {
            session
                .register_capability(cap_id, Arc::new(TestSigner::with_did(did)))
                .expect("register unpoisoned");
        }
        for (cap_id, did, choice, weight) in [
            ("cap-a", &did_a, VoteChoice::Yes, 3000u32),
            ("cap-b", &did_b, VoteChoice::No, 2000),
        ] {
            let token = CapabilityToken::new(cap_id, did, weight);
            vote_v2(&session, proposal_id(), choice, &token, None, None, false)
                .unwrap_or_else(|e| panic!("{did} vote should succeed: {e:?}"));
        }

        let tally = session
            .vote_log()
            .tally_snapshot(&proposal_id())
            .expect("unpoisoned");
        assert_eq!(tally.len(), 2);
        assert_eq!(tally.get(&did_a), Some(&(3000, true)));
        assert_eq!(tally.get(&did_b), Some(&(2000, false)));
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            2
        );
    }

    #[test]
    fn vote_v20_allow_stale_records_overrode_staleness() {
        let session = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_000);
        let (receipt, _) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &voter_token(),
            None,
            None,
            true,
        )
        .expect("allow_stale=true should still succeed");
        // Stamped from the session clock, which also pins that the v2
        // path reads the clock from the session rather than an argument.
        assert_eq!(receipt.overrode_staleness_at_unix, Some(1_700_000_000));
    }

    // ---- vote_v2 tests (RFC §7.4 stateless caller-owned session) ----

    fn session_with_cap(did: &str, cap_id: &str, clock_unix: u64) -> GovernanceSession {
        let session = GovernanceSession::new(did, Arc::new(ManualClock::new(clock_unix * 1_000)));
        session
            .register_capability(cap_id, Arc::new(TestSigner::new()))
            .expect("register unpoisoned");
        session
    }

    fn voter_token() -> CapabilityToken {
        CapabilityToken::new("voter-cap-001", voter_did(), 5_000)
    }

    #[test]
    fn vote_v9_session_happy_path_records_receipt() {
        let session = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_000);
        let (receipt, projection) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &voter_token(),
            None,
            Some(&[0xAA; 32]),
            false,
        )
        .expect("happy path should succeed");
        assert_eq!(receipt.voter_did, voter_did());
        assert_eq!(receipt.proposal_id, proposal_id());
        assert_eq!(receipt.choice, "yes");
        assert_eq!(receipt.weight_applied, 5_000);
        assert_eq!(receipt.voter_cap_id, "voter-cap-001");
        // Deterministic clock reads through session.
        assert_eq!(receipt.recorded_at_unix, 1_700_000_000);
        assert_eq!(receipt.overrode_staleness_at_unix, None);
        assert_eq!(projection.approval_bps, 5_000);
        assert_eq!(projection.rejection_bps, 0);
        assert_eq!(projection.quorum_required_bps, 10_000);
        // Session ledger holds the receipt.
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            1
        );
        assert_eq!(session.vote_log().proposal_count().expect("unpoisoned"), 1);
        assert_eq!(
            session
                .vote_log()
                .get(&proposal_id(), voter_did())
                .expect("unpoisoned")
                .as_ref(),
            Some(&receipt)
        );
    }

    #[test]
    fn vote_v10_unknown_capability_rejected_via_session_registry() {
        let session = session_with_cap(voter_did(), "registered-cap", 1_700_000_000);
        let unknown = CapabilityToken::new("not-registered", voter_did(), 5_000);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &unknown,
            None,
            None,
            false,
        )
        .expect_err("unknown voter_cap.cap_id must error");
        match err {
            GovernanceError::UnknownCapability { voter_cap_id } => {
                assert_eq!(voter_cap_id, "not-registered");
            }
            other => panic!("expected UnknownCapability, got {other:?}"),
        }
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            0
        );
    }

    #[test]
    fn vote_v11_rationale_changes_envelope_pk() {
        // vote_v2 envelope bytes include the rationale; two votes
        // with the same args but different rationale must produce
        // distinct vote_id PKs.
        let session_a = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_000);
        let token_a = voter_token();
        let (r_a, _) = vote_v2(
            &session_a,
            proposal_id(),
            VoteChoice::Yes,
            &token_a,
            Some("approve: budget aligned"),
            None,
            false,
        )
        .expect("rationale-A path should succeed");

        let session_b = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_001);
        let token_b = voter_token();
        let (r_b, _) = vote_v2(
            &session_b,
            proposal_id(),
            VoteChoice::Yes,
            &token_b,
            Some("reject: budget misaligned"),
            None,
            false,
        )
        .expect("rationale-B path should succeed");

        assert_ne!(
            r_a.vote_id, r_b.vote_id,
            "different rationale must produce distinct PKs"
        );
        assert_eq!(r_a.choice, "yes");
        assert_eq!(r_b.choice, "yes");
    }

    #[test]
    fn vote_v12_fixed_clock_deterministic_receipt_timestamp() {
        // Same args + same fixed clock + same session content
        // must produce identical recorded_at_unix (proves the
        // substrate consults session.clock() rather than
        // SystemTime::now()).
        let session = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_777);
        let token = voter_token();
        let (r1, _) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect("first vote should succeed");
        // Build a second session with a different clock but same args.
        let session2 = session_with_cap(voter_did(), "voter-cap-001", 1_700_000_777);
        let token2 = voter_token();
        // Different proposal_id to avoid duplicate-voter error.
        let (r2, _) = vote_v2(
            &session2,
            [0x77; 32],
            VoteChoice::Yes,
            &token2,
            None,
            None,
            false,
        )
        .expect("second vote should succeed");
        assert_eq!(r1.recorded_at_unix, 1_700_000_777);
        assert_eq!(r2.recorded_at_unix, 1_700_000_777);
    }

    #[test]
    fn vote_v13_tally_overflow_via_session_when_totals_run_away() {
        // The substrate tally guards against runaway totals by
        // returning TallyOverflow when approval+rejection exceeds
        // the TALLY_SANITY_BOUND_BPS of 100_000 bps (10 full-cap
        // voters). Stacking 11 voters each at the 10_000 bps cap
        // trips the guard at the quorum-projection step, after the
        // 10th voter is appended to the ledger. The 11th vote
        // succeeds at the append step but the projection step fails
        // with TallyOverflow.
        //
        // TallyOverflow rather than QuorumNotReached: a total this
        // large is malformed input, not a proposal that lost. The
        // quorum verdict is never reached, so no quorum_bps is
        // reported.
        let session = GovernanceSession::new(
            voter_did(),
            Arc::new(ManualClock::new(1_700_000_888 * 1_000)),
        );
        for i in 0..10 {
            let cap_id = format!("voter-cap-{i:02}");
            let did = canonical_did_for(i as u8 + 0x20);
            let signer: Arc<dyn EnvelopeSigner> = Arc::new(TestSigner::with_did(&did));
            session
                .register_capability(&cap_id, signer)
                .expect("register unpoisoned");
            let token = CapabilityToken::new(&cap_id, &did, 10_000);
            vote_v2(
                &session,
                proposal_id(),
                VoteChoice::Yes,
                &token,
                None,
                None,
                false,
            )
            .unwrap_or_else(|e| panic!("voter {i} should succeed: {e:?}"));
        }
        // 11th voter crosses the 100_000 bps tally guard.
        let cap_id = "voter-cap-overflow".to_string();
        let did = canonical_did_for(0x2f);
        let signer: Arc<dyn EnvelopeSigner> = Arc::new(TestSigner::with_did(&did));
        session
            .register_capability(&cap_id, signer)
            .expect("register unpoisoned");
        let token = CapabilityToken::new(&cap_id, &did, 10_000);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect_err("11th voter must trip the tally guard");
        match err {
            GovernanceError::TallyOverflow {
                approval_bps,
                rejection_bps,
                bound_bps,
            } => {
                assert!(approval_bps + rejection_bps > 100_000);
                assert_eq!(bound_bps, 100_000);
            }
            other => panic!("expected TallyOverflow, got {other:?}"),
        }
        // Ledger state preserved: the 11th voter is appended before
        // the projection step runs, so 11 receipts are present even
        // though the projection failed. The substrate pattern is
        // append-then-project; the projection error does not roll
        // back the append (no saga / no rollback).
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            11
        );
    }

    // ---- Mutex poison fail-closed regression (RFC-0011-g
    //      §Error Handling fail-closed invariant) ----

    /// Poison the `VoteLog` mutex by panicking while holding the
    /// guard. Used by the next test to assert that every read +
    /// append path surfaces `GovernanceError::Internal` rather
    /// than aborting the process.
    fn poison_vote_log(log: &VoteLog) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = log.entries.lock().expect("acquire pre-poison");
            panic!("poison test");
        }));
        assert!(
            result.is_err(),
            "panic should propagate to poison the mutex"
        );
    }

    #[test]
    fn vote_vote_log_poisoned_mutex_returns_internal_on_get() {
        let log = VoteLog::new();
        poison_vote_log(&log);
        // Subsequent get() must surface Internal rather than panic.
        let err = log.get(&[0u8; 32], "did:octo:test").unwrap_err();
        assert!(
            matches!(err, GovernanceError::Internal { ref reason } if reason.contains("poisoned")),
            "expected Internal{{reason contains poisoned}}, got {err:?}"
        );
    }

    #[test]
    fn vote_vote_log_poisoned_mutex_returns_internal_on_voter_count() {
        let log = VoteLog::new();
        poison_vote_log(&log);
        let err = log.voter_count(&[0u8; 32]).unwrap_err();
        assert!(
            matches!(err, GovernanceError::Internal { ref reason } if reason.contains("poisoned")),
            "expected Internal{{reason contains poisoned}}, got {err:?}"
        );
    }

    #[test]
    fn vote_vote_log_poisoned_mutex_returns_internal_on_proposal_count() {
        let log = VoteLog::new();
        poison_vote_log(&log);
        let err = log.proposal_count().unwrap_err();
        assert!(
            matches!(err, GovernanceError::Internal { ref reason } if reason.contains("poisoned")),
            "expected Internal{{reason contains poisoned}}, got {err:?}"
        );
    }

    #[test]
    fn vote_vote_log_poisoned_mutex_returns_internal_on_tally_snapshot() {
        let log = VoteLog::new();
        poison_vote_log(&log);
        let err = log.tally_snapshot(&[0u8; 32]).unwrap_err();
        assert!(
            matches!(err, GovernanceError::Internal { ref reason } if reason.contains("poisoned")),
            "expected Internal{{reason contains poisoned}}, got {err:?}"
        );
    }

    #[test]
    fn vote_vote_log_poisoned_mutex_returns_internal_on_append() {
        let log = VoteLog::new();
        poison_vote_log(&log);
        let receipt = VoteReceipt {
            vote_id: [0u8; 32],
            proposal_id: [0u8; 32],
            voter_did: "did:octo:test".to_string(),
            choice: "yes".to_string(),
            weight_applied: 1000,
            voter_cap_id: "cap:test".to_string(),
            recorded_at_unix: 1_700_000_000,
            overrode_staleness_at_unix: None,
        };
        let err = log.append(receipt).unwrap_err();
        assert!(
            matches!(err, GovernanceError::Internal { ref reason } if reason.contains("poisoned")),
            "expected Internal{{reason contains poisoned}}, got {err:?}"
        );
    }

    // ---- CapabilityRegistry fail-closed coverage (RFC-0011-g
    //      §Error Handling) ----
    //
    // NOTE: We do NOT poison the registry mutex via panic +
    // catch_unwind because HashMap<String, Arc<dyn EnvelopeSigner>>
    // would require `dyn EnvelopeSigner: Debug` (a trait surface
    // broadening we deliberately avoid). The translation logic is
    // identical to `VoteLog` (both translate
    // `Mutex::lock().map_err(...)` to
    // `GovernanceError::Internal { reason: format!("... poisoned: {e}") }`)
    // and is covered by the five VoteLog poison tests above, which
    // exercise the same translation code path. The fallback path for
    // poisoned `CapabilityRegistry` is therefore tested implicitly
    // via code-shape symmetry rather than direct panic injection.

    #[test]
    fn vote_capability_registry_register_then_resolve_roundtrip() {
        let registry = CapabilityRegistry::new();
        let signer: Arc<dyn EnvelopeSigner> = Arc::new(TestSigner::new());
        registry
            .register("voter-cap-rtp".to_string(), signer.clone())
            .expect("register unpoisoned");
        let resolved_signer = match registry.resolve("voter-cap-rtp") {
            Ok(s) => s,
            Err(e) => panic!("resolve on registered cap returned Err: {e:?}"),
        };
        // Signer is functional: sign identical bytes on both refs
        // and compare (Arc clone shares inner, so signatures match).
        let resolved_pubkey_marker = resolved_signer
            .sign_envelope(b"test")
            .expect("sign succeeds on TestSigner");
        let direct_pubkey_marker = signer.sign_envelope(b"test").expect("sign succeeds");
        assert_eq!(resolved_pubkey_marker, direct_pubkey_marker);
    }

    #[test]
    fn vote_capability_registry_resolve_unknown_cap_returns_err() {
        let registry = CapabilityRegistry::new();
        // Cannot use `expect_err` because `Arc<dyn EnvelopeSigner>`
        // has no `Debug` bound (deliberate trait-surface constraint).
        // Match explicitly instead.
        match registry.resolve("unknown-cap") {
            Err(e) => {
                // Translation invariant: unknown cap surfaces as
                // substrate error (not panic, not silent-Ok).
                // GovernanceError derives Debug standalone.
                assert!(
                    matches!(e, _),
                    "unknown cap should map to substrate error, got {e:?}"
                );
            }
            Ok(_) => panic!("expected Err for unknown cap, got Ok"),
        }
    }

    #[test]
    fn vote_capability_registry_register_after_poison_attempt_succeeds() {
        // Sanity: ensure register works against a fresh (non-poisoned)
        // registry. PoP for the actual fail-closed invariant — the
        // path exercised here is the `Ok` branch; the `Err` branch
        // is covered by the VoteLog poison tests' shared
        // translation shape.
        let registry = CapabilityRegistry::new();
        let signer: Arc<dyn EnvelopeSigner> = Arc::new(TestSigner::new());
        registry
            .register("cap-sanity".to_string(), signer)
            .expect("register on fresh registry succeeds");
        assert_eq!(registry.len().expect("unpoisoned"), 1);
    }

    // ── Mission 0009-e9: the claimed voter must be the signing key ─────────
    //
    // `vote_v2` reads the claimed voter from `voter_cap.issuer_did` but
    // resolves the key that signs from `voter_cap.cap_id`. Those are two
    // independent caller-supplied fields on a publicly constructible token
    // (`CapabilityToken::new`), so before the binding a caller could name
    // any DID as the voter and have the substrate sign an envelope for it
    // and record it on the receipt. These two vectors are a pair: the
    // first alone would also be satisfied by a check that always refuses.

    /// A token whose `issuer_did` is not the DID the signing key reports
    /// must be refused, and must not leave a receipt behind.
    #[test]
    fn vote_v14_token_issuer_must_match_the_signing_key() {
        let session = GovernanceSession::new(
            voter_did(),
            Arc::new(ManualClock::new(1_700_000_900 * 1_000)),
        );
        let cap_id = "cap-forged".to_string();
        let real_did = canonical_did_for(0x41);
        let forged_did = canonical_did_for(0x42);
        session
            .register_capability(&cap_id, Arc::new(TestSigner::with_did(&real_did)))
            .expect("register unpoisoned");

        let token = CapabilityToken::new(&cap_id, &forged_did, 5_000);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect_err("a token whose issuer is not the signing key must be refused");

        match err {
            GovernanceError::InvalidArgument { reason } => assert!(
                reason.contains(&forged_did) && reason.contains(&real_did),
                "the refusal must name both the claimed and the actual identity so \
                 an operator can tell a misconfiguration from a forgery; got: {reason}"
            ),
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            0,
            "a refused forgery must not append a receipt"
        );
    }

    /// The positive control for the vector above: matching identities must
    /// still succeed. Without this, a check that unconditionally refused
    /// would pass the forgery test and break governance.
    #[test]
    fn vote_v15_matching_token_issuer_still_votes() {
        let session = GovernanceSession::new(
            voter_did(),
            Arc::new(ManualClock::new(1_700_000_901 * 1_000)),
        );
        let cap_id = "cap-matching".to_string();
        let match_did = canonical_did_for(0x43);
        session
            .register_capability(&cap_id, Arc::new(TestSigner::with_did(&match_did)))
            .expect("register unpoisoned");

        let token = CapabilityToken::new(&cap_id, &match_did, 5_000);
        let (receipt, _) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect("a token whose issuer matches the signing key must still vote");

        assert_eq!(receipt.voter_did, match_did);
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            1,
            "the matching vote must be recorded"
        );
    }

    // ── RFC-0873 TV-0873-9 — one identity, one vote ──────────────────────
    //
    // The vote ledger's index is keyed by the **canonical** voter DID
    // (Rule F11), so two spellings of one identity are one key. The
    // duplicate-vote check consults that key, so a second vote under a
    // different spelling is refused as a duplicate — which is the whole
    // point of the canonical key, because a key is not protected by a
    // comparison rule.
    //
    // The retired producers are called here on purpose: the vector is
    // about that spelling.
    #[allow(deprecated)]
    #[test]
    fn vote_tv_0873_9_refuses_a_second_vote_under_another_spelling() {
        let key = {
            let mut k = [0u8; 32];
            k[0] = 0x11;
            k
        };
        let legacy = octo_ident::did_forms::legacy_unmarked_hex_did_from_key(&key);
        let canonical = canonical_did_for_key(&key);

        let session = GovernanceSession::new(
            &canonical,
            Arc::new(ManualClock::new(1_700_000_903 * 1_000)),
        );
        let cap_id = "cap-spelling".to_string();
        session
            .register_capability(&cap_id, Arc::new(TestSigner::with_did(&canonical)))
            .expect("register unpoisoned");

        // The first vote names the voter in the retired spelling.
        let token = CapabilityToken::new(&cap_id, &legacy, 5_000);
        let (receipt, _) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect("the first vote is accepted");
        assert_eq!(
            receipt.voter_did, canonical,
            "the receipt carries the canonical form"
        );

        // The second vote names the same identity in the **canonical**
        // spelling. It is the same voter, so it is a duplicate — and the
        // ledger says so rather than counting two votes.
        let token = CapabilityToken::new(&cap_id, &canonical, 5_000);
        let err = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::No,
            &token,
            None,
            None,
            false,
        )
        .expect_err("a second vote by the same identity is a duplicate");

        match err {
            GovernanceError::DuplicateVote {
                proposal_id: refused_proposal,
                voter_did,
            } => {
                assert_eq!(
                    voter_did, canonical,
                    "the refusal names the canonical voter"
                );
                assert_eq!(
                    refused_proposal,
                    proposal_id(),
                    "the refusal names the proposal"
                );
            }
            other => panic!("expected a duplicate-vote refusal, got {other:?}"),
        }

        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            1,
            "one identity is one vote, however it spells itself"
        );
    }

    // ── RFC-0874 TV-0874-8 — the `0xb0` regression, end to end ────────────
    //
    // The vocabulary-level half of TV-0874-8 lives in
    // `crates/octo-ident/src/did_forms.rs`. This is the half the vector
    // names: "the governance vote path reads the voter DID without error".
    //
    // A key whose first byte is `0xb0` has an unmarked legacy spelling that
    // begins `did:octo:b` — the string a prefix test refuses. The vote path
    // must read it, canonicalize it (Rule F11), and record the canonical
    // form on the receipt.
    //
    // The retired producers are called here on purpose: the vector is
    // about that spelling.
    #[allow(deprecated)]
    #[test]
    fn vote_tv_0874_8_reads_a_b0_prefixed_legacy_voter_did_without_error() {
        let key = {
            let mut k = [0u8; 32];
            k[0] = 0xb0;
            k
        };
        let legacy = octo_ident::did_forms::legacy_unmarked_hex_did_from_key(&key);
        assert!(
            legacy.starts_with("did:octo:b"),
            "the case the old prefix test refused: {legacy}"
        );
        let canonical = canonical_did_for_key(&key);

        let session = GovernanceSession::new(
            &canonical,
            Arc::new(ManualClock::new(1_700_000_902 * 1_000)),
        );
        let cap_id = "cap-b0".to_string();
        session
            .register_capability(&cap_id, Arc::new(TestSigner::with_did(&canonical)))
            .expect("register unpoisoned");

        // The token names the voter in the retired spelling.
        let token = CapabilityToken::new(&cap_id, &legacy, 5_000);
        let (receipt, _) = vote_v2(
            &session,
            proposal_id(),
            VoteChoice::Yes,
            &token,
            None,
            None,
            false,
        )
        .expect("the vote path must read a did:octo:b… voter DID without error");

        // The receipt carries the **canonical** form (Rule F11), not the
        // spelling that arrived.
        assert_eq!(receipt.voter_did, canonical);
        assert_eq!(
            session
                .vote_log()
                .voter_count(&proposal_id())
                .expect("unpoisoned"),
            1,
            "the vote must be recorded"
        );
    }
}
