//! Governance model identifier — the open `u16` discriminator.
//!
//! Moved here from `octo-coordinator-types` so the chain configuration carrier
//! (RFC-0985 `ChainParams`, which names a `GovernanceModelId`) can live below
//! the coordinator crate without closing a dependency cycle. The definition,
//! constants, predicates, `Display` form and borsh behaviour are unchanged;
//! `octo-coordinator-types::governance` re-exports this type.
//!
//! The id is a newtype rather than an enum, per CLAUDE.md §Extension over
//! enumeration: the canonical ids are named constants and `0x0100..=0xFFFF` is
//! the RFC-allocated extension namespace, so a new model is an allocation
//! rather than a central edit. Old code fails closed on an unregistered id
//! rather than mis-reading it.

/// Governance model id — an open `u16` discriminator.
///
/// A newtype rather than an enum, per CLAUDE.md §Extension over enumeration:
/// the canonical ids are named constants and `0x0100..=0xFFFF` is the
/// RFC-allocated extension namespace, so a new model is an allocation rather
/// than a central edit. Old code fails closed on an unregistered id rather than
/// mis-reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GovernanceModelId(pub u16);

impl GovernanceModelId {
    /// Creator-designated genesis; replacement by 2/3 of counted weight.
    pub const CENTRALIZED: GovernanceModelId = GovernanceModelId(0x0001);
    /// One ballot per voter, weighted by the voter's stake.
    pub const DAO: GovernanceModelId = GovernanceModelId(0x0002);
    /// One ballot per voter, weighted by the voter's representative weight.
    pub const FEDERATED: GovernanceModelId = GovernanceModelId(0x0003);
    /// Reserved, unregistered: AI proposes, humans ratify.
    pub const AI_ASSISTED: GovernanceModelId = GovernanceModelId(0x0004);
    /// Reserved, unregistered: protocol-defined rotation by term ordering.
    pub const AUTONOMOUS: GovernanceModelId = GovernanceModelId(0x0005);

    /// First allocated extension slot. `0x0100..=0xFFFF` is the extension
    /// namespace; `0x0006..=0x00FF` is reserved.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// The wire value.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Whether this is one of the five canonical ids.
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0005
    }

    /// Whether this is in the extension namespace.
    #[must_use]
    pub const fn is_extension(self) -> bool {
        self.0 >= Self::FIRST_EXTENSION
    }

    /// Whether this is in the reserved range — neither canonical nor extension.
    /// The registry refuses to hold a policy at a reserved id.
    #[must_use]
    pub const fn is_reserved(self) -> bool {
        !self.is_canonical() && !self.is_extension()
    }
}

impl core::fmt::Display for GovernanceModelId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}
