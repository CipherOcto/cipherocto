//! Mission Identity (RFC-0855 §2.1)
//!
//! `MissionId` now lives in the identity substrate (`octo_ident::MissionId`)
//! so the chain configuration carrier (RFC-0985 §C6) can name it from below
//! `octo-network`. It is re-exported here unchanged; `MissionType` remains a
//! MON-local type.

pub use octo_ident::MissionId;

use serde::{Deserialize, Serialize};

/// Mission type identifier (RFC-0855 §2.3)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum MissionType {
    /// AI swarm mission.
    AiSwarm = 0x0001,
    /// Compute cluster mission.
    ComputeCluster = 0x0002,
    /// Enterprise mission.
    Enterprise = 0x0003,
    /// Governance mission.
    Governance = 0x0004,
    /// Tactical mission.
    Tactical = 0x0005,
    /// Research mission.
    Research = 0x0006,
    /// Proof swarm mission.
    ProofSwarm = 0x0007,
    /// Data federation mission.
    DataFederation = 0x0008,
    /// Custom mission type.
    Custom = 0xFFFF,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mission_type_repr() {
        assert_eq!(MissionType::AiSwarm as u16, 0x0001);
        assert_eq!(MissionType::Custom as u16, 0xFFFF);
    }
}
