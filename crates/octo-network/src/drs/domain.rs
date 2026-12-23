//! Route domains and scope flags (RFC-0856 §3)

use serde::{Deserialize, Serialize};

use crate::gdp::DiscoveryScope;

/// Route scope flag — u64 bitmask for route domain isolation (RFC-0856 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u64)]
pub enum RouteScopeFlag {
    Global = 0x0001,
    Regional = 0x0002,
    Mission = 0x0004,
    Private = 0x0008,
    Local = 0x0010,
    Consensus = 0x0020,
}

impl RouteScopeFlag {
    /// Convert to u64 bitmask value.
    pub fn to_u64(self) -> u64 {
        self as u64
    }

    /// Check if a bitmask contains this flag.
    pub fn is_set(self, mask: u64) -> bool {
        (mask & self as u64) != 0
    }

    /// All defined scope flags.
    pub const ALL: [RouteScopeFlag; 6] = [
        RouteScopeFlag::Global,
        RouteScopeFlag::Regional,
        RouteScopeFlag::Mission,
        RouteScopeFlag::Private,
        RouteScopeFlag::Local,
        RouteScopeFlag::Consensus,
    ];
}

/// Route domain — scopes routes to overlay domains (RFC-0856 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(C)]
pub struct RouteDomain {
    /// Network identifier
    pub network_id: u32,
    /// Mission identifier (zero for global routes)
    pub mission_id: [u8; 32],
    /// Scope flags (bitmask of RouteScopeFlag)
    pub scope_flags: u64,
}

impl RouteDomain {
    /// Create a global route domain.
    pub fn global(network_id: u32) -> Self {
        Self {
            network_id,
            mission_id: [0u8; 32],
            scope_flags: RouteScopeFlag::Global as u64,
        }
    }

    /// Create a mission-scoped route domain.
    pub fn mission(network_id: u32, mission_id: [u8; 32]) -> Self {
        Self {
            network_id,
            mission_id,
            scope_flags: RouteScopeFlag::Mission as u64,
        }
    }

    /// Encode the domain in the declared field order (RFC-0856 §3.2).
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.network_id.to_be_bytes());
        out.extend_from_slice(&self.mission_id);
        out.extend_from_slice(&self.scope_flags.to_be_bytes());
    }

    /// Compute the domain hash used to identify a domain.
    pub fn domain_hash(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"octo:drs:domain:v1");
        let mut buf = Vec::with_capacity(44);
        self.encode(&mut buf);
        hasher.update(&buf);
        *hasher.finalize().as_bytes()
    }

    /// Validate the domain (RFC-0856 §3.4).
    ///
    /// `scope_flags` MUST have exactly one defined flag bit set, and the
    /// `Mission` bit MUST be set iff `mission_id` is non-zero.
    pub fn validate(&self) -> Result<(), crate::drs::error::DrsError> {
        let known_mask = RouteScopeFlag::ALL
            .iter()
            .fold(0u64, |mask, flag| mask | flag.to_u64());
        if self.scope_flags == 0 || (self.scope_flags & !known_mask) != 0 {
            return Err(crate::drs::error::DrsError::InvalidRouteDomain { domain: *self });
        }
        let set_bits = RouteScopeFlag::ALL
            .iter()
            .filter(|flag| flag.is_set(self.scope_flags))
            .count();
        if set_bits != 1 {
            return Err(crate::drs::error::DrsError::InvalidRouteDomain { domain: *self });
        }
        let has_mission = RouteScopeFlag::Mission.is_set(self.scope_flags);
        let nonzero_mission = self.mission_id != [0u8; 32];
        if has_mission != nonzero_mission {
            return Err(crate::drs::error::DrsError::InvalidRouteDomain { domain: *self });
        }
        Ok(())
    }
}

/// Convert GDP DiscoveryScope to DRS RouteScopeFlag (RFC-0851 §2 C-GDP-5).
pub fn route_scope_from_discovery(scope: DiscoveryScope) -> RouteScopeFlag {
    match scope {
        DiscoveryScope::Local => RouteScopeFlag::Local,
        DiscoveryScope::Regional => RouteScopeFlag::Regional,
        DiscoveryScope::Mission => RouteScopeFlag::Mission,
        DiscoveryScope::Global => RouteScopeFlag::Global,
        DiscoveryScope::Private => RouteScopeFlag::Private,
        DiscoveryScope::Consensus => RouteScopeFlag::Consensus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_route_scope_flag_values() {
        assert_eq!(RouteScopeFlag::Global as u64, 0x0001);
        assert_eq!(RouteScopeFlag::Regional as u64, 0x0002);
        assert_eq!(RouteScopeFlag::Mission as u64, 0x0004);
        assert_eq!(RouteScopeFlag::Private as u64, 0x0008);
        assert_eq!(RouteScopeFlag::Local as u64, 0x0010);
        assert_eq!(RouteScopeFlag::Consensus as u64, 0x0020);
    }

    #[test]
    fn test_route_scope_is_set() {
        let mask = RouteScopeFlag::Global as u64 | RouteScopeFlag::Regional as u64;
        assert!(RouteScopeFlag::Global.is_set(mask));
        assert!(RouteScopeFlag::Regional.is_set(mask));
        assert!(!RouteScopeFlag::Mission.is_set(mask));
    }

    #[test]
    fn test_route_domain_global() {
        let domain = RouteDomain::global(1);
        assert_eq!(domain.network_id, 1);
        assert_eq!(domain.mission_id, [0u8; 32]);
        assert_eq!(domain.scope_flags, RouteScopeFlag::Global as u64);
    }

    #[test]
    fn test_route_domain_mission() {
        let mission_id = [0xAA; 32];
        let domain = RouteDomain::mission(1, mission_id);
        assert_eq!(domain.mission_id, mission_id);
        assert_eq!(domain.scope_flags, RouteScopeFlag::Mission as u64);
    }

    #[test]
    fn test_route_domain_hash_deterministic() {
        let d1 = RouteDomain::global(1);
        let d2 = RouteDomain::global(1);
        assert_eq!(d1.domain_hash(), d2.domain_hash());
    }

    #[test]
    fn test_route_domain_hash_different() {
        let d1 = RouteDomain::global(1);
        let d2 = RouteDomain::global(2);
        assert_ne!(d1.domain_hash(), d2.domain_hash());
    }

    #[test]
    fn test_route_domain_validate() {
        assert!(RouteDomain::global(1).validate().is_ok());
        assert!(RouteDomain::mission(1, [0xAA; 32]).validate().is_ok());

        let zero_flags = RouteDomain {
            network_id: 1,
            mission_id: [0; 32],
            scope_flags: 0,
        };
        assert!(zero_flags.validate().is_err());

        let two_flags = RouteDomain {
            network_id: 1,
            mission_id: [0; 32],
            scope_flags: RouteScopeFlag::Global.to_u64() | RouteScopeFlag::Mission.to_u64(),
        };
        assert!(two_flags.validate().is_err());

        let missing_mission_id = RouteDomain {
            network_id: 1,
            mission_id: [0; 32],
            scope_flags: RouteScopeFlag::Mission.to_u64(),
        };
        assert!(missing_mission_id.validate().is_err());

        let mission_id_without_flag = RouteDomain {
            network_id: 1,
            mission_id: [0xAA; 32],
            scope_flags: RouteScopeFlag::Global.to_u64(),
        };
        assert!(mission_id_without_flag.validate().is_err());
    }

    #[test]
    fn test_route_domain_encode_big_endian_field_order() {
        let domain = RouteDomain::mission(0x01020304, [0xAB; 32]);
        let mut encoded = Vec::new();
        domain.encode(&mut encoded);
        assert_eq!(&encoded[..4], &[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(&encoded[4..36], &[0xAB; 32]);
        assert_eq!(
            &encoded[36..],
            &RouteScopeFlag::Mission.to_u64().to_be_bytes()
        );
        assert_eq!(encoded.len(), 44);
    }

    #[test]
    fn test_route_scope_from_discovery_mapping() {
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Local),
            RouteScopeFlag::Local
        );
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Regional),
            RouteScopeFlag::Regional
        );
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Mission),
            RouteScopeFlag::Mission
        );
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Global),
            RouteScopeFlag::Global
        );
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Private),
            RouteScopeFlag::Private
        );
        assert_eq!(
            route_scope_from_discovery(DiscoveryScope::Consensus),
            RouteScopeFlag::Consensus
        );
    }
}
