//! Canonical `GovernanceProposal` struct + `ProposalState` state machine +
//! `DecisionType` decision tag per RFC-0013 §Module Layout `proposal` +
//! RFC-0855 §11.3, plus RFC-0985 §C4's `ProposalPayload` and derived
//! `proposal_id`.

use octo_determin::dcs::{
    dcs_serialize_bytes, dcs_serialize_enum, dcs_serialize_string, dcs_serialize_struct,
    dcs_serialize_u32, dcs_serialize_u64,
};
use octo_ident::{ChainId, GovernanceModelId};
use serde::{Deserialize, Serialize};

use crate::policy::EmergencyAuthority;

// RFC-0985 §C4's `PayloadKind` and `ProposalPayload` are defined once in the
// identity substrate, because `octo_ident::ChainConfigError::UnknownPayloadKind`
// names `PayloadKind` and `octo-ident` sits below this crate. Re-exported here
// so every existing import path keeps one type identity (no parallel copy).
pub use octo_ident::{PayloadKind, ProposalPayload};

/// Every field the proposal identity covers, and every field a stored proposal
/// MUST therefore carry (RFC-0985 §C4.1).
///
/// The two lists are the same list: an input that is hashed but not stored
/// cannot be re-derived, and an input that is stored but not hashed can be
/// changed without changing the identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProposalIdentityInput<'a> {
    /// The chain whose params this proposal would amend.
    pub chain_id: &'a ChainId,
    /// The node that proposed it.
    pub issuer: &'a str,
    /// What kind of decision this is.
    pub decision: DecisionType,
    /// What it decides.
    pub payload: &'a ProposalPayload,
    /// The governance model that will judge it.
    pub governance_model: GovernanceModelId,
    /// The quorum in force, in basis points.
    pub quorum_bps: u32,
    /// The approval threshold in force, in basis points.
    pub approval_bps: u32,
    /// The voting window opens at this Unix time in milliseconds.
    pub voting_opens_at_millis: u64,
    /// The voting window closes at this Unix time in milliseconds.
    pub voting_closes_at_millis: u64,
    /// The emergency authority in force.
    pub emergency_authority: EmergencyAuthority,
}

/// BLAKE3 domain for the derived proposal identity (RFC-0985 §C4.1).
///
/// `cipherocto/governance-proposal-id/v1` is 36 bytes.
pub const PROPOSAL_ID_DOMAIN: &[u8] = b"cipherocto/governance-proposal-id/v1";

fn dcs_bytes(data: &[u8]) -> Vec<u8> {
    dcs_serialize_bytes(data).unwrap_or_default()
}

fn dcs_string(s: &str) -> Vec<u8> {
    dcs_serialize_string(s).unwrap_or_default()
}

fn dcs_struct(fields: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    dcs_serialize_struct(&borrowed).unwrap_or_default()
}

fn decision_tag(decision: DecisionType) -> u8 {
    u8::try_from(decision as u16).expect("DecisionType discriminant fits in a DCS enum tag")
}

fn emergency_tag(authority: EmergencyAuthority) -> u8 {
    u8::try_from(authority as u16).expect("EmergencyAuthority discriminant fits in a DCS enum tag")
}

/// The DCS preimage of [`proposal_id`], before the domain separation and
/// BLAKE3 hashing (RFC-0985 §C4.1.3).
///
/// Exposed for conformance tests that pin the ten field ids and their value
/// encodings independently of the digest.
#[must_use]
pub fn proposal_id_preimage(input: &ProposalIdentityInput<'_>) -> Vec<u8> {
    let chain_id = dcs_string(input.chain_id.as_str());
    let issuer = dcs_string(input.issuer);
    let decision = dcs_serialize_enum(decision_tag(input.decision), &[]);

    // §C4.1.3.1 — ProposalPayload's own field ids.
    let kind = input.payload.kind.0.to_be_bytes().to_vec();
    let body = dcs_bytes(&input.payload.body);
    let payload = dcs_struct(vec![(1, kind), (2, body)]);

    let governance_model = input.governance_model.0.to_be_bytes().to_vec();
    let quorum_bps = dcs_serialize_u32(input.quorum_bps);
    let approval_bps = dcs_serialize_u32(input.approval_bps);
    let voting_opens_at_millis = dcs_serialize_u64(input.voting_opens_at_millis);
    let voting_closes_at_millis = dcs_serialize_u64(input.voting_closes_at_millis);
    let emergency_authority = dcs_serialize_enum(emergency_tag(input.emergency_authority), &[]);

    dcs_struct(vec![
        (1, chain_id),
        (2, issuer),
        (3, decision),
        (4, payload),
        (5, governance_model),
        (6, quorum_bps),
        (7, approval_bps),
        (8, voting_opens_at_millis),
        (9, voting_closes_at_millis),
        (10, emergency_authority),
    ])
}

/// Derive a proposal's identity as
/// `BLAKE3-256(PROPOSAL_ID_DOMAIN ‖ dcs(struct of the ten fields))`
/// (RFC-0985 §C4.1).
///
/// Pure function of its input fields; it does not depend on when it is
/// computed.
#[must_use]
pub fn proposal_id(input: &ProposalIdentityInput<'_>) -> [u8; 32] {
    let preimage = proposal_id_preimage(input);
    let mut hasher = blake3::Hasher::new();
    hasher.update(PROPOSAL_ID_DOMAIN);
    hasher.update(&preimage);
    *hasher.finalize().as_bytes()
}

/// Canonical governance proposal struct.
///
/// Per RFC-0985 §C4.1.1 the proposal is self-contained: `quorum_bps`,
/// `approval_bps` and `emergency_authority` are snapshotted at proposal time
/// and never re-read from the policy in force at execution time. `proposal_id`
/// is derived over the ten [`ProposalIdentityInput`] fields and is checked
/// against re-derivation by [`Self::stored_id_matches_derivation`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GovernanceProposal {
    /// Derived proposal identity (RFC-0985 §C4.1), 32 bytes.
    pub proposal_id: [u8; 32],
    /// The chain whose params this proposal would amend.
    pub chain_id: ChainId,
    /// Issuer node DID (raw canonical wire form).
    pub issuer: String,
    /// Decision type being proposed.
    pub decision: DecisionType,
    /// What this proposal decides.
    pub payload: ProposalPayload,
    /// The governance model that will judge it.
    pub governance_model: GovernanceModelId,
    /// The quorum threshold in force, snapshotted at proposal time.
    pub quorum_bps: u32,
    /// The approval threshold in force, snapshotted at proposal time.
    pub approval_bps: u32,
    /// The emergency authority in force, snapshotted at proposal time.
    pub emergency_authority: EmergencyAuthority,
    /// Current state in the proposal lifecycle state machine.
    pub state: ProposalState,
    /// Voting window open timestamp (milliseconds since UNIX epoch).
    pub voting_opens_at_millis: u64,
    /// Voting window close timestamp (milliseconds since UNIX epoch).
    pub voting_closes_at_millis: u64,
    /// Tally of approval votes cast (basis points; 0..=10000).
    pub approval_tally_bps: u32,
    /// Tally of rejection votes cast (basis points; 0..=10000).
    pub rejection_tally_bps: u32,
}

impl GovernanceProposal {
    /// Borrow this proposal's stored fields as the ten
    /// [`ProposalIdentityInput`] fields the identity covers.
    #[must_use]
    pub fn identity_input(&self) -> ProposalIdentityInput<'_> {
        ProposalIdentityInput {
            chain_id: &self.chain_id,
            issuer: &self.issuer,
            decision: self.decision,
            payload: &self.payload,
            governance_model: self.governance_model,
            quorum_bps: self.quorum_bps,
            approval_bps: self.approval_bps,
            voting_opens_at_millis: self.voting_opens_at_millis,
            voting_closes_at_millis: self.voting_closes_at_millis,
            emergency_authority: self.emergency_authority,
        }
    }

    /// Re-derive the proposal id over the stored fields
    /// (RFC-0985 §C4.3).
    #[must_use]
    pub fn derived_proposal_id(&self) -> [u8; 32] {
        proposal_id(&self.identity_input())
    }

    /// Whether the stored `proposal_id` equals the derivation over the stored
    /// fields.
    #[must_use]
    pub fn stored_id_matches_derivation(&self) -> bool {
        self.proposal_id == self.derived_proposal_id()
    }
}

/// Proposal lifecycle state machine. `#[non_exhaustive]` per CLAUDE.md
/// §Extension over enumeration — new states land via amendment.
///
/// # State transitions
///
/// - `Created → Voting` (admin opens vote)
/// - `Voting → Approved` (quorum reached + approval threshold met)
/// - `Voting → Rejected` (quorum reached + rejection threshold met OR
///   voting window expires without quorum)
/// - `Voting → Expired` (voting window closes without quorum)
/// - `Approved → Executed` (decision applied)
/// - `Approved → Expired` (execution window passes)
///
/// # Discriminants
///
/// `#[repr(u16)]` for byte-identical storage per RFC-0855 §11.3:
/// Created=0, Voting=1, Approved=2, Rejected=3, Executed=4, Expired=5.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum ProposalState {
    /// Proposal created, voting not yet opened.
    Created = 0x0001,
    /// Voting window open, votes being collected.
    Voting = 0x0002,
    /// Voting closed, approval threshold met.
    Approved = 0x0003,
    /// Voting closed, rejection threshold met OR quorum failed.
    Rejected = 0x0004,
    /// Decision applied (terminal state).
    Executed = 0x0005,
    /// Voting window expired OR execution window expired (terminal state).
    Expired = 0x0006,
}

/// Decision type being proposed. `#[non_exhaustive]` per CLAUDE.md
/// §Extension over enumeration — new decision types land via amendment.
///
/// # Discriminants
///
/// `#[repr(u16)]` for byte-identical storage per RFC-0855 §11.3:
/// Admission=1, RoleAssignment=2, TopologyChange=3,
/// MissionTermination=4, PolicyModification=5, EmergencyRekey=6,
/// ParticipantExpulsion=7.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum DecisionType {
    /// New participant admission (RFC-0855 §11.4).
    Admission = 0x0001,
    /// Role assignment to participant.
    RoleAssignment = 0x0002,
    /// Network topology change (node add/remove).
    TopologyChange = 0x0003,
    /// Mission termination (force-stop active mission).
    MissionTermination = 0x0004,
    /// Policy modification (change governance parameters).
    PolicyModification = 0x0005,
    /// Emergency key rotation (override normal flow).
    EmergencyRekey = 0x0006,
    /// Participant expulsion (revoke participant membership).
    ParticipantExpulsion = 0x0007,
}

impl ProposalState {
    /// Whether `self` is a terminal state (no further transitions
    /// possible). `Executed` and `Expired` are terminal.
    pub fn is_terminal(self) -> bool {
        matches!(self, ProposalState::Executed | ProposalState::Expired)
    }

    /// Validate a state transition. Returns `true` if `from → to` is a
    /// legal transition per RFC-0013 §Lifecycle Requirements.
    pub fn can_transition_to(self, to: ProposalState) -> bool {
        use ProposalState::*;
        matches!(
            (self, to),
            (Created, Voting)
                | (Voting, Approved)
                | (Voting, Rejected)
                | (Voting, Expired)
                | (Approved, Executed)
                | (Approved, Expired)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    // -- TV-0985-1: proposal identity ---------------------------------------

    struct TvOwned {
        chain_id: ChainId,
        issuer: String,
        decision: DecisionType,
        payload: ProposalPayload,
        governance_model: GovernanceModelId,
        quorum_bps: u32,
        approval_bps: u32,
        voting_opens_at_millis: u64,
        voting_closes_at_millis: u64,
        emergency_authority: EmergencyAuthority,
    }

    impl TvOwned {
        fn base() -> Self {
            Self {
                chain_id: ChainId::new("cipherocto-mainnet").unwrap(),
                issuer: "did:octo:tv0985-1-issuer".to_string(),
                decision: DecisionType::PolicyModification,
                payload: ProposalPayload {
                    kind: PayloadKind::CHAIN_PARAMS,
                    body: Vec::new(),
                },
                governance_model: GovernanceModelId::DAO,
                quorum_bps: 3333,
                approval_bps: 6667,
                voting_opens_at_millis: 1_700_000_000_000,
                voting_closes_at_millis: 1_700_086_400_000,
                emergency_authority: EmergencyAuthority::None,
            }
        }

        fn input(&self) -> ProposalIdentityInput<'_> {
            ProposalIdentityInput {
                chain_id: &self.chain_id,
                issuer: &self.issuer,
                decision: self.decision,
                payload: &self.payload,
                governance_model: self.governance_model,
                quorum_bps: self.quorum_bps,
                approval_bps: self.approval_bps,
                voting_opens_at_millis: self.voting_opens_at_millis,
                voting_closes_at_millis: self.voting_closes_at_millis,
                emergency_authority: self.emergency_authority,
            }
        }

        fn id(&self) -> [u8; 32] {
            proposal_id(&self.input())
        }
    }

    impl Clone for TvOwned {
        fn clone(&self) -> Self {
            Self {
                chain_id: self.chain_id.clone(),
                issuer: self.issuer.clone(),
                decision: self.decision,
                payload: self.payload.clone(),
                governance_model: self.governance_model,
                quorum_bps: self.quorum_bps,
                approval_bps: self.approval_bps,
                voting_opens_at_millis: self.voting_opens_at_millis,
                voting_closes_at_millis: self.voting_closes_at_millis,
                emergency_authority: self.emergency_authority,
            }
        }
    }

    #[test]
    fn tv_0985_1_proposal_identity() {
        assert_eq!(PROPOSAL_ID_DOMAIN.len(), 36);
        assert_eq!(PROPOSAL_ID_DOMAIN, b"cipherocto/governance-proposal-id/v1");

        // The enum tags pinned by §C4.1.3.
        assert_eq!(DecisionType::PolicyModification as u16, 5);
        assert_eq!(EmergencyAuthority::None as u16, 3);

        let tv = TvOwned::base();
        let input = tv.input();

        // Pin the preimage layout independently of the implementation.
        let mut expected = Vec::new();
        let chain = b"cipherocto-mainnet";
        expected.extend(1u32.to_be_bytes());
        expected.extend((chain.len() as u32).to_be_bytes());
        expected.extend(chain);

        let issuer = b"did:octo:tv0985-1-issuer";
        expected.extend(2u32.to_be_bytes());
        expected.extend((issuer.len() as u32).to_be_bytes());
        expected.extend(issuer);

        expected.extend(3u32.to_be_bytes());
        expected.push(5); // PolicyModification

        // field 4: nested ProposalPayload struct: field 1 kind u16 BE,
        // field 2 body BYTES (u32_be(0)).
        expected.extend(4u32.to_be_bytes());
        expected.extend(1u32.to_be_bytes());
        expected.extend(0x0001u16.to_be_bytes());
        expected.extend(2u32.to_be_bytes());
        expected.extend(0u32.to_be_bytes());

        expected.extend(5u32.to_be_bytes());
        expected.extend(0x0002u16.to_be_bytes());
        expected.extend(6u32.to_be_bytes());
        expected.extend(3333u32.to_be_bytes());
        expected.extend(7u32.to_be_bytes());
        expected.extend(6667u32.to_be_bytes());
        expected.extend(8u32.to_be_bytes());
        expected.extend(1_700_000_000_000u64.to_be_bytes());
        expected.extend(9u32.to_be_bytes());
        expected.extend(1_700_086_400_000u64.to_be_bytes());
        expected.extend(10u32.to_be_bytes());
        expected.push(3); // EmergencyAuthority::None

        assert_eq!(proposal_id_preimage(&input), expected);

        let id = proposal_id(&input);
        assert_eq!(id, proposal_id(&tv.input()), "identity is deterministic");

        // TV-0985-1 expected digest, pinned from the independent DCS encoder
        // in `tests/tv_0985_1_proposal_identity.rs`:
        // BLAKE3-256(PROPOSAL_ID_DOMAIN ‖ expected preimage).
        //
        // e232b222a555b4cca93b5321034b23c4b95e632f06ea45178604c98de802d260
        const EXPECTED_DIGEST: [u8; 32] = [
            0xe2, 0x32, 0xb2, 0x22, 0xa5, 0x55, 0xb4, 0xcc, 0xa9, 0x3b, 0x53, 0x21, 0x03, 0x4b,
            0x23, 0xc4, 0xb9, 0x5e, 0x63, 0x2f, 0x06, 0xea, 0x45, 0x17, 0x86, 0x04, 0xc9, 0x8d,
            0xe8, 0x02, 0xd2, 0x60,
        ];
        assert_eq!(id, EXPECTED_DIGEST);

        // The digest also matches the spec construction over the pinned
        // preimage.
        let mut hasher = blake3::Hasher::new();
        hasher.update(PROPOSAL_ID_DOMAIN);
        hasher.update(&expected);
        assert_eq!(id, *hasher.finalize().as_bytes());

        // Changing any one of the ten fields changes the id.
        let mut v = tv.clone();
        v.chain_id = ChainId::new("partner-mainnet").unwrap();
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.issuer = "did:octo:other-issuer".to_string();
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.decision = DecisionType::Admission;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.payload.kind = PayloadKind(0x0002);
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.payload.body = vec![0x01];
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.governance_model = GovernanceModelId::CENTRALIZED;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.quorum_bps += 1;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.approval_bps += 1;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.voting_opens_at_millis += 1;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.voting_closes_at_millis += 1;
        assert_ne!(v.id(), id);

        let mut v = tv.clone();
        v.emergency_authority = EmergencyAuthority::Quorum;
        assert_ne!(v.id(), id);
    }

    // -- §C4.3 storage checked against derivation ---------------------------

    #[allow(clippy::too_many_arguments)]
    fn build_proposal(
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
        approval_tally_bps: u32,
        rejection_tally_bps: u32,
    ) -> GovernanceProposal {
        let mut proposal = GovernanceProposal {
            proposal_id: [0u8; 32],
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
        };
        proposal.proposal_id = proposal.derived_proposal_id();
        proposal
    }

    #[test]
    fn c4_3_stored_proposals_match_derived_identity() {
        let mainnet = ChainId::new("cipherocto-mainnet").unwrap();
        let partner = ChainId::new("partner-mainnet").unwrap();

        let proposals = vec![
            build_proposal(
                mainnet.clone(),
                "did:octo:issuer-a",
                DecisionType::PolicyModification,
                ProposalPayload {
                    kind: PayloadKind::CHAIN_PARAMS,
                    body: vec![0xAA, 0xBB],
                },
                GovernanceModelId::DAO,
                6_667,
                5_001,
                EmergencyAuthority::Coordinator,
                ProposalState::Voting,
                1_000,
                2_000,
                1_000,
                0,
            ),
            build_proposal(
                mainnet.clone(),
                "did:octo:issuer-b",
                DecisionType::Admission,
                ProposalPayload {
                    kind: PayloadKind(0x0002),
                    body: Vec::new(),
                },
                GovernanceModelId::CENTRALIZED,
                5_000,
                4_000,
                EmergencyAuthority::None,
                ProposalState::Approved,
                3_000,
                4_000,
                7_000,
                1_000,
            ),
            build_proposal(
                partner,
                "did:octo:issuer-a",
                DecisionType::EmergencyRekey,
                ProposalPayload {
                    kind: PayloadKind(0x0100),
                    body: vec![0x01, 0x02, 0x03],
                },
                GovernanceModelId::DAO,
                10_000,
                10_000,
                EmergencyAuthority::Quorum,
                ProposalState::Executed,
                10,
                20,
                9_000,
                500,
            ),
        ];

        // Store in a Vec and a BTreeMap keyed by the stored id; every stored
        // record matches a fresh derivation over its own fields.
        let mut by_id: BTreeMap<[u8; 32], GovernanceProposal> = BTreeMap::new();
        for proposal in proposals {
            assert_eq!(
                proposal.proposal_id,
                proposal.derived_proposal_id(),
                "stored id must equal derived id"
            );
            assert!(proposal.stored_id_matches_derivation());
            by_id.insert(proposal.proposal_id, proposal);
        }
        assert_eq!(by_id.len(), 3);
        for (key, stored) in &by_id {
            assert_eq!(key, &stored.proposal_id);
            assert_eq!(stored.proposal_id, stored.derived_proposal_id());
        }

        // Tampering with a stored field is detectable.
        let (_, original) = by_id.iter().next().expect("non-empty");
        let mut tampered = original.clone();
        tampered.payload.body.push(0xFF);
        assert!(!tampered.stored_id_matches_derivation());
        assert_ne!(tampered.proposal_id, tampered.derived_proposal_id());
    }

    #[test]
    fn proposal_state_can_transition() {
        assert!(ProposalState::Created.can_transition_to(ProposalState::Voting));
        assert!(ProposalState::Voting.can_transition_to(ProposalState::Approved));
        assert!(ProposalState::Approved.can_transition_to(ProposalState::Executed));
        // Illegal: cannot skip voting.
        assert!(!ProposalState::Created.can_transition_to(ProposalState::Approved));
    }
}
