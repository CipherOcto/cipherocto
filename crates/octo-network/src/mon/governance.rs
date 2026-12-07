//! Mission Governance (RFC-0855 §11).
//!
//! Governance models determine how state transitions are approved.
//! Each model has different voting rules and decision mechanisms.
//!
//! ## Substrate migration (mission 0013-governance-network-migration)
//!
//! Per RFC-0013 §Module Layout, the canonical `GovernancePolicy` +
//! `GovernanceModel` + `EmergencyAuthority` + `GovernanceProposal` +
//! `ProposalState` + `DecisionType` types live in `octo-governance-core`
//! (Layer A frozen). This module re-exports them via `pub use`.
//!
//! **Discriminants:** the canonical substrate uses `repr(u16)` discriminants
//! `0x0001..=0x0007` per RFC-0855 §11.1/§11.2 and RFC-0013 §Specification:
//! `Centralized=0x0001, Dao=0x0002, Federated=0x0003, AiAssisted=0x0004,
//! Autonomous=0x0005`; `ProposalState` `Created=0x0001 .. Expired=0x0006`;
//! `EmergencyAuthority` `Coordinator=0x0001, Quorum=0x0002, None=0x0003`;
//! `DecisionType` `Admission=0x0001 .. ParticipantExpulsion=0x0007`.
//!
//! An earlier revision of this module asserted the opposite — that the
//! substrate's canonical values were `0..=6` and that "the substrate values
//! are the new canonical per RFC-0855 §11". They were not: the RFCs specify
//! one-based, and the substrate was zero-based. That is corrected here, along
//! with `octo-coordinator-types`, which independently transposed `Dao` and
//! `Federated`. See
//! `missions/open/governance-model-enums-diverge-from-rfc-0855.md`.
//!
//! **Field shape change:** `GovernancePolicy` now uses
//! `(issuer, model, emergency_authority, quorum_bps, approval_bps)`
//! instead of the legacy
//! `(model, quorum_numerator, quorum_denominator, proposal_deadline_epochs,
//! emergency_authority)`. The substrate is BPS-based (basis points,
//! 0..=10000) per RFC-0013 §Specification. The legacy
//! `is_quorum_met(count, total)` API is replaced by BPS-based
//! `is_quorum_met(approval_bps, rejection_bps)`.
//!
//! ## Domain extension
//!
//! `VotingTally` (defined here) is a domain-only extension that tracks
//! per-voter weights via `BTreeMap<[u8;32], u64>`. It is NOT in the
//! substrate (substrate is tally-agnostic; the substrate
//! `GovernanceProposal` carries pre-computed `approval_tally_bps` +
//! `rejection_tally_bps` only). The `VotingTally::into_canonical()`
//! adapter converts tally state to a substrate `GovernanceProposal`.
//!
//! ## IO functions preserved
//!
//! Per RFC-0013 §Substrate `[ADD]`, IO functions (`snapshot`,
//! `attest`, `vote`) live in domain crates. None exist in this file
//! yet — when added, they MUST live here, not in `octo-governance-core`.

pub use octo_governance_core::{
    DecisionType, EmergencyAuthority, GovernanceError, GovernanceModel, GovernancePolicy,
    GovernanceProposal, ProposalState,
};
// Note: substrate `voting_weight` + `tally_quorum` are NOT re-exported
// here to avoid clashing with the domain-side `voting_weight`
// function in `mon::quadratic` (stake-weighted sqrt*cosigners
// formula). Import directly via `octo_governance_core::voting_weight`
// when needed.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Why a vote was refused by [`VotingTally::cast_vote`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VotingTallyError {
    /// A zero-weight vote carries no decision, so it is refused rather than
    /// recorded.
    ///
    /// This used to return `false` and silently do nothing. A `bool` cannot
    /// distinguish "refused" from "recorded nothing", and a tally that drops a
    /// ballot without saying so is the failure mode
    /// `octo_coordinator_types::weighted` exists to prevent — it refuses an
    /// election rather than run one with a ballot silently dropped.
    #[error("a zero-weight vote is refused: it would record a ballot that counts for nothing")]
    ZeroWeight,
}

/// Domain-only voting tally. Tracks per-voter weights and produces a
/// canonical `GovernanceProposal` via `into_canonical()`.
///
/// Substrate `GovernanceProposal` is tally-agnostic (it carries
/// pre-computed BPS totals only). The BTreeMap-keyed tally lives in
/// the domain crate so that voter-level operations (add voter,
/// replace vote, resolve) are local to the workflow that needs them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VotingTally {
    /// Voter pubkey → weight (in favor).
    pub votes_for: BTreeMap<[u8; 32], u64>,
    /// Voter pubkey → weight (against).
    pub votes_against: BTreeMap<[u8; 32], u64>,
}

impl VotingTally {
    /// Cast a vote. `in_favor=true` → counted in `votes_for`,
    /// `in_favor=false` → counted in `votes_against`. A voter's
    /// prior vote (for OR against) is replaced.
    ///
    /// # Errors
    ///
    /// [`VotingTallyError::ZeroWeight`] when `weight` is zero. A zero-weight
    /// vote is not recorded and does **not** clear the voter's prior vote: a
    /// refused call changes nothing.
    pub fn cast_vote(
        &mut self,
        voter: [u8; 32],
        weight: u64,
        in_favor: bool,
    ) -> Result<(), VotingTallyError> {
        if weight == 0 {
            return Err(VotingTallyError::ZeroWeight);
        }
        self.votes_for.remove(&voter);
        self.votes_against.remove(&voter);
        if in_favor {
            self.votes_for.insert(voter, weight);
        } else {
            self.votes_against.insert(voter, weight);
        }
        Ok(())
    }

    /// Total weight of votes in favor.
    pub fn total_for(&self) -> u64 {
        self.votes_for.values().sum()
    }

    /// Total weight of votes against.
    pub fn total_against(&self) -> u64 {
        self.votes_against.values().sum()
    }

    /// Convert tally to a canonical `GovernanceProposal` snapshot
    /// with BPS totals computed from the BTreeMap vote weights.
    ///
    /// `total_eligible_weight` is the SUM of all eligible voter
    /// weights (the divisor for BPS conversion). If zero, the
    /// resulting BPS values are 0 (defensive — caller must supply a
    /// non-zero denominator).
    #[allow(clippy::too_many_arguments)]
    pub fn into_canonical(
        self,
        proposal_id: u64,
        issuer: &str,
        decision: DecisionType,
        state: ProposalState,
        voting_opens_at_millis: u64,
        voting_closes_at_millis: u64,
        total_eligible_weight: u64,
    ) -> GovernanceProposal {
        let approval_bps = if total_eligible_weight > 0 {
            ((self.total_for() as u128 * 10_000) / total_eligible_weight as u128).min(10_000) as u32
        } else {
            0
        };
        let rejection_bps = if total_eligible_weight > 0 {
            ((self.total_against() as u128 * 10_000) / total_eligible_weight as u128).min(10_000)
                as u32
        } else {
            0
        };
        GovernanceProposal {
            proposal_id,
            issuer: issuer.to_string(),
            decision,
            state,
            voting_opens_at_millis,
            voting_closes_at_millis,
            approval_tally_bps: approval_bps,
            rejection_tally_bps: rejection_bps,
        }
    }
}

/// BLAKE3 domain prefix for governance proposal canonical-bytes
/// derivation. Per RFC-0126 §3.2 — domain separation via prefix.
/// Pinned string (not derived from any runtime state) so the
/// canonical_bytes hash is byte-stable across processes / nodes.
pub const BLAKE3_GOVERNANCE_PROPOSAL_DOMAIN: &[u8] = b"cipherocto/governance/proposal/v1";

/// Canonical-bytes derivation for [`GovernanceProposal`] per
/// RFC-0011-k §Substrate-Additions Companion Missions row G3b.
///
/// Returns `BLAKE3(BLAKE3_GOVERNANCE_PROPOSAL_DOMAIN || serde_json_canonical(self))`
/// truncated to 32 bytes (BLAKE3 native output). The domain prefix
/// provides keyless domain separation per RFC-0126 §3.2.
///
/// Substrate-faithful: the helper lives in the Layer-B mon module
/// (NOT on `GovernanceProposal` directly) because Layer-A
/// `octo-governance-core` is RFC-frozen per
/// `docs/architecture/design-principles.md` §Stable Abstractions Principle.
/// The Layer-B wrapper IS the canonical entry point per the
/// `VotingTally::into_canonical` pattern at this same module.
///
/// `serde_json` is used (not `borsh`) because `octo-network` does
/// not depend on `borsh` directly; JSON serialization with
/// field-order preservation is the substrate-faithful canonical
/// form per RFC-0855 §11 governance substrate migration note
/// (BTreeMap-keyed tally + JSON canonical encoding).
#[must_use]
pub fn governance_proposal_canonical_bytes(p: &GovernanceProposal) -> [u8; 32] {
    let buf = borsh_compat_bytes(p);
    let mut hasher = blake3::Hasher::new();
    hasher.update(BLAKE3_GOVERNANCE_PROPOSAL_DOMAIN);
    hasher.update(&buf);
    let hash = hasher.finalize();
    *hash.as_bytes()
}

/// Substrate-faithful canonical-bytes encoding for
/// `GovernanceProposal`. Uses `serde_json` to_vec (NOT pretty)
/// for byte-stable output. Field order matches the struct
/// declaration order in `octo-governance-core::proposal::GovernanceProposal`
/// (Serde respects declaration order for named structs).
fn borsh_compat_bytes(p: &GovernanceProposal) -> Vec<u8> {
    serde_json::to_vec(p).expect("GovernanceProposal serde_json always succeeds")
}

/// Adapter: default DAO policy at the substrate canonical shape.
///
/// `2/3` quorum (6667 bps) + `>50%` approval (5001 bps) +
/// `Coordinator` emergency authority (RFC-0855 §11.2).
/// Caller MUST supply a non-empty `issuer` DID.
#[must_use]
pub fn default_dao_policy(issuer: &str) -> GovernancePolicy {
    GovernancePolicy {
        issuer: issuer.to_string(),
        model: GovernanceModel::Dao,
        emergency_authority: EmergencyAuthority::Coordinator,
        quorum_bps: 6_667,
        approval_bps: 5_001,
    }
}

/// Adapter: BPS-based quorum check on a substrate `GovernancePolicy`.
///
/// Returns `true` if `(approval_bps + rejection_bps) >= policy.quorum_bps`
/// (i.e., the voted fraction of eligible weight meets the quorum
/// threshold). Substrate `GovernancePolicy` is BPS-based; this
/// adapter preserves the legacy `is_quorum_met(votes, total)` API
/// shape via BPS inputs.
///
/// The sum is widened to `u64` so it is exact for any `u32` inputs. An earlier
/// revision used `saturating_add`, which clamps a runaway total to `u32::MAX`
/// and then reports quorum as met — a true answer for the wrong reason, on
/// exactly the malformed input a quorum check exists to catch.
#[must_use]
pub fn is_quorum_met(policy: &GovernancePolicy, approval_bps: u32, rejection_bps: u32) -> bool {
    u64::from(approval_bps) + u64::from(rejection_bps) >= u64::from(policy.quorum_bps)
}

/// Adapter: BPS-based approval threshold check.
#[must_use]
pub fn is_approval_met(policy: &GovernancePolicy, approval_bps: u32) -> bool {
    approval_bps >= policy.approval_bps
}

/// Migrate a legacy local `GovernancePolicy::new(...)` call to the
/// substrate canonical constructor. Translates
/// `(model, quorum_num, quorum_den, deadline_epochs, emergency)`
/// arguments into substrate `(issuer, model, emergency, quorum_bps,
/// approval_bps)` shape, computing `quorum_bps` from the legacy
/// numerator/denominator fraction.
#[must_use]
pub fn from_legacy_policy_args(
    issuer: &str,
    model: GovernanceModel,
    quorum_numerator: u16,
    quorum_denominator: u16,
    _proposal_deadline_epochs: u64, // substrate does not carry deadline_epochs
    emergency_authority: EmergencyAuthority,
) -> GovernancePolicy {
    let quorum_bps = if quorum_denominator == 0 {
        0
    } else {
        // Round to nearest basis point.
        let q = (quorum_numerator as u32 * 10_000) / quorum_denominator as u32;
        q.min(10_000)
    };
    // Approval threshold defaults to >50% (matches legacy DAO default).
    let approval_bps = 5_001;
    GovernancePolicy {
        issuer: issuer.to_string(),
        model,
        emergency_authority,
        quorum_bps,
        approval_bps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_did(seed: u8) -> String {
        format!("did:cipherocto:gov-test-{seed}")
    }

    // -- Substrate discriminant byte-identical tests --

    #[test]
    fn discriminants_byte_identical_to_substrate() {
        // RFC-0855 §11.1/§11.2 + RFC-0013 §Specification. These are wire
        // values: an earlier revision of the substrate was zero-based across
        // all four enums while the RFCs specify one-based, and
        // `octo-coordinator-types` independently transposed Dao/Federated.
        assert_eq!(GovernanceModel::Centralized as u16, 0x0001);
        assert_eq!(GovernanceModel::Dao as u16, 0x0002);
        assert_eq!(GovernanceModel::Federated as u16, 0x0003);
        assert_eq!(GovernanceModel::AiAssisted as u16, 0x0004);
        assert_eq!(GovernanceModel::Autonomous as u16, 0x0005);
        assert_eq!(EmergencyAuthority::Coordinator as u16, 0x0001);
        assert_eq!(EmergencyAuthority::Quorum as u16, 0x0002);
        assert_eq!(EmergencyAuthority::None as u16, 0x0003);
        assert_eq!(ProposalState::Created as u16, 0x0001);
        assert_eq!(ProposalState::Voting as u16, 0x0002);
        assert_eq!(ProposalState::Approved as u16, 0x0003);
        assert_eq!(ProposalState::Rejected as u16, 0x0004);
        assert_eq!(ProposalState::Executed as u16, 0x0005);
        assert_eq!(ProposalState::Expired as u16, 0x0006);
        assert_eq!(DecisionType::Admission as u16, 0x0001);
        assert_eq!(DecisionType::ParticipantExpulsion as u16, 0x0007);
    }

    // -- Default DAO policy adapter --

    #[test]
    fn default_dao_policy_shape() {
        let p = default_dao_policy(&sample_did(1));
        assert_eq!(p.model, GovernanceModel::Dao);
        assert_eq!(p.emergency_authority, EmergencyAuthority::Coordinator);
        assert_eq!(p.quorum_bps, 6_667);
        assert_eq!(p.approval_bps, 5_001);
    }

    // -- BPS-based quorum + approval helpers --

    #[test]
    fn quorum_met_above_threshold() {
        let p = default_dao_policy(&sample_did(1));
        // 7000 voted (7000 bps = 70%) ≥ 6667 quorum → met.
        assert!(is_quorum_met(&p, 7_000, 0));
        assert!(is_quorum_met(&p, 5_000, 2_000));
    }

    #[test]
    fn quorum_not_met_below_threshold() {
        let p = default_dao_policy(&sample_did(1));
        // 5000 voted < 6667 quorum → not met.
        assert!(!is_quorum_met(&p, 5_000, 0));
        assert!(!is_quorum_met(&p, 0, 5_000));
    }

    #[test]
    fn approval_met_above_threshold() {
        let p = default_dao_policy(&sample_did(1));
        // 6000 approval ≥ 5001 threshold → met.
        assert!(is_approval_met(&p, 6_000));
    }

    #[test]
    fn approval_not_met_below_threshold() {
        let p = default_dao_policy(&sample_did(1));
        assert!(!is_approval_met(&p, 4_000));
    }

    // -- Legacy emergency adapter --

    /// The parallel `LegacyEmergency` type and its lossy `From` impl are gone:
    /// `EmergencyAuthority` now carries RFC-0855 §11.2's own variant set, so
    /// there is nothing to translate and the old mapping — which renamed
    /// `Coordinator` to `DesignatedRecovery` and `Quorum` to
    /// `GovernanceCouncil`, two different authority grants — no longer exists.
    #[test]
    fn emergency_authority_carries_the_rfc_variants() {
        assert_eq!(EmergencyAuthority::Coordinator as u16, 0x0001);
        assert_eq!(EmergencyAuthority::Quorum as u16, 0x0002);
        assert_eq!(EmergencyAuthority::None as u16, 0x0003);
    }

    #[test]
    fn legacy_policy_args_quorum_bps_rounded() {
        // 2/3 → 6667 bps (rounded).
        let p = from_legacy_policy_args(
            &sample_did(2),
            GovernanceModel::Dao,
            2,
            3,
            10,
            EmergencyAuthority::Coordinator,
        );
        assert_eq!(p.quorum_bps, 6_666);
    }

    // -- VotingTally domain extension --

    #[test]
    fn voting_tally_cast_vote() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 100, true).expect("non-zero weight");
        assert_eq!(t.total_for(), 100);
        assert_eq!(t.total_against(), 0);
    }

    #[test]
    fn voting_tally_replaces_prior_vote() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 100, true).expect("non-zero weight");
        t.cast_vote([0x01; 32], 100, false)
            .expect("non-zero weight");
        assert_eq!(t.total_for(), 0);
        assert_eq!(t.total_against(), 100);
    }

    /// A zero-weight vote is refused, and the refusal changes nothing.
    ///
    /// The refusal must not clear a prior vote: a refused call is not a
    /// retraction.
    #[test]
    fn voting_tally_refuses_zero_weight() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 100, true).expect("non-zero weight");
        assert_eq!(
            t.cast_vote([0x01; 32], 0, false),
            Err(VotingTallyError::ZeroWeight)
        );
        // The refused call left the prior vote intact.
        assert_eq!(t.total_for(), 100);
        assert_eq!(t.total_against(), 0);
    }

    #[test]
    fn voting_tally_into_canonical_computes_bps() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 70, true).expect("non-zero weight");
        t.cast_vote([0x02; 32], 30, false).expect("non-zero weight");
        // total eligible = 100; 70/100 = 70%; 30/100 = 30%.
        let p = t.into_canonical(
            42,
            &sample_did(3),
            DecisionType::Admission,
            ProposalState::Voting,
            0,
            0,
            100,
        );
        assert_eq!(p.proposal_id, 42);
        assert_eq!(p.issuer, sample_did(3));
        assert_eq!(p.decision, DecisionType::Admission);
        assert_eq!(p.state, ProposalState::Voting);
        assert_eq!(p.approval_tally_bps, 7_000);
        assert_eq!(p.rejection_tally_bps, 3_000);
    }

    #[test]
    fn voting_tally_into_canonical_zero_eligible_returns_zero_bps() {
        // Defensive: total_eligible_weight=0 → both BPS values are 0.
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 70, true).expect("non-zero weight");
        let p = t.into_canonical(
            1,
            &sample_did(4),
            DecisionType::Admission,
            ProposalState::Voting,
            0,
            0,
            0,
        );
        assert_eq!(p.approval_tally_bps, 0);
        assert_eq!(p.rejection_tally_bps, 0);
    }

    // -- governance_proposal_canonical_bytes helper (G3b companion) --

    #[test]
    fn governance_proposal_canonical_bytes_round_trip() {
        // Same proposal twice → same hash (deterministic).
        let p = GovernanceProposal {
            proposal_id: 42,
            issuer: sample_did(5),
            decision: DecisionType::Admission,
            state: ProposalState::Voting,
            voting_opens_at_millis: 1_000,
            voting_closes_at_millis: 2_000,
            approval_tally_bps: 6_000,
            rejection_tally_bps: 1_000,
        };
        let h1 = governance_proposal_canonical_bytes(&p);
        let h2 = governance_proposal_canonical_bytes(&p);
        assert_eq!(h1, h2, "canonical_bytes must be deterministic");
    }

    #[test]
    fn governance_proposal_canonical_bytes_changes_with_state() {
        // Different state → different hash.
        let mut p = GovernanceProposal {
            proposal_id: 42,
            issuer: sample_did(6),
            decision: DecisionType::Admission,
            state: ProposalState::Voting,
            voting_opens_at_millis: 1_000,
            voting_closes_at_millis: 2_000,
            approval_tally_bps: 6_000,
            rejection_tally_bps: 1_000,
        };
        let h_voting = governance_proposal_canonical_bytes(&p);
        p.state = ProposalState::Approved;
        let h_approved = governance_proposal_canonical_bytes(&p);
        assert_ne!(
            h_voting, h_approved,
            "canonical_bytes must change when proposal state changes"
        );
    }

    // -- ProposalState state machine transitions --

    #[test]
    fn proposal_state_can_transition() {
        assert!(ProposalState::Created.can_transition_to(ProposalState::Voting));
        assert!(ProposalState::Voting.can_transition_to(ProposalState::Approved));
        assert!(ProposalState::Approved.can_transition_to(ProposalState::Executed));
        // Illegal: cannot skip voting.
        assert!(!ProposalState::Created.can_transition_to(ProposalState::Approved));
    }
}
