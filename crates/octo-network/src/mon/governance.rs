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
    proposal_id, DecisionType, EmergencyAuthority, GovernanceError, GovernanceModel,
    GovernancePolicy, GovernanceProposal, PayloadKind, ProposalIdentityInput, ProposalPayload,
    ProposalState, PROPOSAL_ID_DOMAIN,
};
// Note: substrate `voting_weight` + `tally_quorum` are NOT re-exported
// here to avoid clashing with the domain-side `voting_weight`
// function in `mon::quadratic` (stake-weighted sqrt*cosigners
// formula). Import directly via `octo_governance_core::voting_weight`
// when needed.

use octo_ident::{ChainId, GovernanceModelId};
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
    /// The proposal identity is derived per RFC-0985 §C4.1 over the supplied
    /// fields; `proposal_id` is no longer accepted as a counter.
    ///
    /// `total_eligible_weight` is the SUM of all eligible voter
    /// weights (the divisor for BPS conversion). If zero, the
    /// resulting BPS values are 0 (defensive — caller must supply a
    /// non-zero denominator).
    #[allow(clippy::too_many_arguments)]
    pub fn into_canonical(
        self,
        chain_id: ChainId,
        issuer: &str,
        decision: DecisionType,
        payload: ProposalPayload,
        governance_model: GovernanceModelId,
        quorum_bps: u32,
        approval_bps: u32,
        emergency_authority: EmergencyAuthority,
        state: ProposalState,
        voting_opens_at_millis: u64,
        voting_closes_at_millis: u64,
        total_eligible_weight: u64,
    ) -> GovernanceProposal {
        let approval_tally_bps = if total_eligible_weight > 0 {
            ((self.total_for() as u128 * 10_000) / total_eligible_weight as u128).min(10_000) as u32
        } else {
            0
        };
        let rejection_tally_bps = if total_eligible_weight > 0 {
            ((self.total_against() as u128 * 10_000) / total_eligible_weight as u128).min(10_000)
                as u32
        } else {
            0
        };
        let identity = ProposalIdentityInput {
            chain_id: &chain_id,
            issuer,
            decision,
            payload: &payload,
            governance_model,
            quorum_bps,
            approval_bps,
            voting_opens_at_millis,
            voting_closes_at_millis,
            emergency_authority,
        };
        let derived_id = proposal_id(&identity);
        GovernanceProposal {
            proposal_id: derived_id,
            chain_id,
            issuer: issuer.to_string(),
            decision,
            payload,
            governance_model,
            quorum_bps,
            approval_bps,
            emergency_authority,
            state,
            voting_opens_at_millis,
            voting_closes_at_millis,
            approval_tally_bps,
            rejection_tally_bps,
        }
    }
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
    octo_governance_core::quorum_bps_met(policy.quorum_bps, approval_bps, rejection_bps)
}

/// Adapter: BPS-based approval threshold check.
#[must_use]
pub fn is_approval_met(policy: &GovernancePolicy, approval_bps: u32) -> bool {
    octo_governance_core::approval_bps_met(approval_bps, policy.approval_bps)
}

/// Execute an `Approved` proposal through the RFC-0985 §C5 executor
/// (`Approved → Executed`).
///
/// The executor re-derives the proposal identity over the stored fields and
/// `payload`, checks the preconditions against the proposal's own snapshot,
/// calls the registered applier while the proposal is still `Approved`, and
/// transitions it to `Executed` only after the applier returns `Ok`. This
/// adapter forwards to the executor and introduces no authority of its own.
///
/// # Errors
/// The executor's [`octo_ident::ChainConfigError`] refusal, unchanged.
pub fn execute_approved_proposal(
    executor: &dyn octo_governance::ProposalExecutor,
    proposal: &GovernanceProposal,
    payload: &ProposalPayload,
    epoch: u64,
) -> Result<octo_governance::AppliedAmendment, octo_ident::ChainConfigError> {
    executor.execute(proposal, payload, epoch)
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

    fn sample_chain() -> ChainId {
        ChainId::new("cipherocto-mainnet").unwrap()
    }

    fn sample_payload() -> ProposalPayload {
        ProposalPayload {
            kind: PayloadKind::CHAIN_PARAMS,
            body: Vec::new(),
        }
    }

    #[test]
    fn voting_tally_into_canonical_computes_bps() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 70, true).expect("non-zero weight");
        t.cast_vote([0x02; 32], 30, false).expect("non-zero weight");
        // total eligible = 100; 70/100 = 70%; 30/100 = 30%.
        let p = t.into_canonical(
            sample_chain(),
            &sample_did(3),
            DecisionType::Admission,
            sample_payload(),
            GovernanceModelId::DAO,
            6_667,
            5_001,
            EmergencyAuthority::Coordinator,
            ProposalState::Voting,
            0,
            0,
            100,
        );
        assert_eq!(p.proposal_id, p.derived_proposal_id());
        assert!(p.stored_id_matches_derivation());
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
            sample_chain(),
            &sample_did(4),
            DecisionType::Admission,
            sample_payload(),
            GovernanceModelId::DAO,
            6_667,
            5_001,
            EmergencyAuthority::None,
            ProposalState::Voting,
            0,
            0,
            0,
        );
        assert_eq!(p.approval_tally_bps, 0);
        assert_eq!(p.rejection_tally_bps, 0);
    }

    // -- derived proposal identity is deterministic --

    #[test]
    fn derived_proposal_id_is_deterministic_and_content_bound() {
        let build = || {
            let mut t = VotingTally::default();
            t.cast_vote([0x01; 32], 70, true).expect("non-zero weight");
            t.into_canonical(
                sample_chain(),
                &sample_did(5),
                DecisionType::PolicyModification,
                sample_payload(),
                GovernanceModelId::DAO,
                6_667,
                5_001,
                EmergencyAuthority::Coordinator,
                ProposalState::Voting,
                1_000,
                2_000,
                100,
            )
        };
        let p1 = build();
        let p2 = build();
        assert_eq!(p1.proposal_id, p2.proposal_id);

        let mut different_payload = p1.clone();
        different_payload.payload.body = vec![0x01];
        assert_ne!(
            p1.derived_proposal_id(),
            different_payload.derived_proposal_id()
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

    // -- RFC-0985 §C5 Approved -> Executed caller ---------------------------

    struct FixedExecutor {
        result: Result<octo_governance::AppliedAmendment, octo_ident::ChainConfigError>,
        seen_epoch: std::sync::Mutex<Option<u64>>,
    }

    impl octo_governance::ProposalExecutor for FixedExecutor {
        fn execute(
            &self,
            proposal: &GovernanceProposal,
            payload: &ProposalPayload,
            epoch: u64,
        ) -> Result<octo_governance::AppliedAmendment, octo_ident::ChainConfigError> {
            assert_eq!(payload.kind, proposal.payload.kind);
            *self.seen_epoch.lock().unwrap() = Some(epoch);
            self.result.clone()
        }
    }

    #[test]
    fn execute_approved_proposal_forwards_to_executor() {
        let mut t = VotingTally::default();
        t.cast_vote([0x01; 32], 70, true).expect("non-zero weight");
        let proposal = t.into_canonical(
            sample_chain(),
            &sample_did(6),
            DecisionType::PolicyModification,
            sample_payload(),
            GovernanceModelId::DAO,
            6_667,
            5_001,
            EmergencyAuthority::Coordinator,
            ProposalState::Approved,
            1_000,
            2_000,
            100,
        );
        let expected = octo_governance::AppliedAmendment {
            proposal_id: proposal.proposal_id,
            applies_at_epoch: 13,
            kind: PayloadKind::CHAIN_PARAMS,
        };
        let executor = FixedExecutor {
            result: Ok(expected.clone()),
            seen_epoch: std::sync::Mutex::new(None),
        };
        let applied =
            execute_approved_proposal(&executor, &proposal, &proposal.payload, 10).unwrap();
        assert_eq!(applied, expected);
        assert_eq!(*executor.seen_epoch.lock().unwrap(), Some(10));

        let refusing = FixedExecutor {
            result: Err(octo_ident::ChainConfigError::NoApprovedProposal),
            seen_epoch: std::sync::Mutex::new(None),
        };
        assert_eq!(
            execute_approved_proposal(&refusing, &proposal, &proposal.payload, 10).unwrap_err(),
            octo_ident::ChainConfigError::NoApprovedProposal
        );
    }
}
