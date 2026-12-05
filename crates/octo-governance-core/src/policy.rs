//! Canonical `GovernancePolicy` struct + `GovernanceModel` +
//! `EmergencyAuthority` enums per RFC-0013 §Module Layout `policy` +
//! RFC-0855 §11.1.

use serde::{Deserialize, Serialize};

/// Governance policy struct. The combination of `(issuer, model,
/// emergency_authority)` uniquely identifies a governance regime per
/// RFC-0013 §Specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GovernancePolicy {
    /// Issuer node DID (raw canonical wire form; conversion lives at
    /// domain call boundary).
    pub issuer: String,
    /// Governance model in effect.
    pub model: GovernanceModel,
    /// Emergency authority override (RFC-0855 §11.2).
    pub emergency_authority: EmergencyAuthority,
    /// Quorum threshold (basis points; e.g. 5000 = 50%).
    pub quorum_bps: u32,
    /// Approval threshold (basis points; e.g. 6000 = 60%).
    pub approval_bps: u32,
}

/// Governance model in effect. `#[non_exhaustive]` per CLAUDE.md
/// §Extension over enumeration — new models land via amendment +
/// extension-registry slot, not central enum edits.
///
/// # Discriminants
///
/// `#[repr(u16)]` for byte-identical storage per RFC-0855 §11.1, which is the
/// source of truth for these values per RFC-0013 §Dependency Validation Rules
/// rule 2 ("RFC-0855 §11 is the source-of-truth for canonical variant
/// discriminants; RFC-0013 ADDS `#[non_exhaustive]` ... does NOT alter
/// RFC-0855 §11 semantics"):
///
/// `Centralized = 0x0001`, `Dao = 0x0002`, `Federated = 0x0003`,
/// `AiAssisted = 0x0004`, `Autonomous = 0x0005`.
///
/// An earlier revision of this type was zero-based (`Centralized = 0`) while
/// its own doc comment claimed the values above, so it was not byte-identical
/// to the RFC it cited. `octo-coordinator-types` independently assigned
/// `Dao = 0x0003` and `Federated = 0x0002` — transposed. Both are corrected;
/// see `missions/open/governance-model-enums-diverge-from-rfc-0855.md`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum GovernanceModel {
    /// Single issuer has unilateral decision authority.
    Centralized = 0x0001,
    /// Token-weighted DAO vote (default CipherOcto governance model).
    Dao = 0x0002,
    /// Multi-org federation with weighted composite votes.
    Federated = 0x0003,
    /// AI-assisted proposal evaluation + human final vote.
    AiAssisted = 0x0004,
    /// Fully autonomous AI decisioning (subject to override).
    Autonomous = 0x0005,
}

/// Emergency authority override applied during crisis conditions
/// (RFC-0855 §11.2). `#[non_exhaustive]` per CLAUDE.md
/// §Extension over enumeration.
///
/// # Discriminants
///
/// RFC-0855 §11.2 canonical, and RFC-0013 restates the same triple:
/// `Coordinator = 0x0001`, `Quorum = 0x0002`, `None = 0x0003`.
///
/// An earlier revision named its variants `None = 0`, `GovernanceCouncil = 1`
/// and `DesignatedRecovery = 2` — a different variant set at different
/// discriminants, so this was not a renumbering. `Coordinator` and `Quorum`
/// were absent, and the two names that replaced them describe **different
/// authority grants**: a coordinator holding unilateral emergency authority is
/// not a designated recovery key, and a reduced-quorum emergency is not a
/// council override. `octo-network`'s `LegacyEmergency` carried the RFC triple
/// and translated it through that lossy mapping. The parallel type is now gone
/// and the mapping is the identity.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum EmergencyAuthority {
    /// Coordinator has unilateral emergency authority.
    Coordinator = 0x0001,
    /// Emergency requires reduced quorum (1/3).
    Quorum = 0x0002,
    /// No emergency authority; all decisions require full quorum.
    None = 0x0003,
}
