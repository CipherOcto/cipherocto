//! Trust scoring (RFC-0856 §9)
//!
//! RFC-0856 does **not** define a parallel relay-trust formula. A relay's trust
//! is RFC-0860 §4's `RelayScore.composite`; this module only normalizes the
//! composite (its integer range is 0..=9_500_000) to the DRS 0..=1_000_000
//! range and defines the committed trust state.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::drs::error::DrsError;
use crate::drs::route::DeterministicRoute;

/// Maximum RFC-0860 `RelayScore.composite`: 950_000 raw × 10_000 stake
/// multiplier / 1_000 = 9_500_000 (RFC-0851 §11.4 records the same bound).
pub const RELAY_COMPOSITE_MAX: u64 = 9_500_000;

/// DRS trust score maximum.
pub const DRS_TRUST_MAX: u64 = 1_000_000;

/// Normalize an RFC-0860 `RelayScore.composite` to the DRS 0..=1_000_000 scale.
///
/// `trust_score = min(composite, 9_500_000) * 1_000_000 / 9_500_000` with
/// integer floor division.
pub fn normalize_relay_score(composite: u64) -> u64 {
    let clamped = composite.min(RELAY_COMPOSITE_MAX);
    clamped.saturating_mul(DRS_TRUST_MAX) / RELAY_COMPOSITE_MAX
}

/// Validate and normalize a relay's RFC-0860 composite score.
pub fn compute_trust_score(composite: u64) -> Result<u64, DrsError> {
    if composite > RELAY_COMPOSITE_MAX {
        return Err(DrsError::TrustScoreOutOfRange {
            composite,
            max: RELAY_COMPOSITE_MAX,
        });
    }
    Ok(normalize_relay_score(composite))
}

/// One entry of the committed trust state: a gateway's RFC-0860 composite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustEntry {
    pub gateway_id: [u8; 32],
    pub composite: u64,
}

/// A Merkle commitment to the trust entries at one epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRoot {
    pub trust_root: [u8; 32],
    pub epoch: u64,
    pub entry_count: u64,
}

fn merkle_root(leaves: &[[u8; 32]], node_label: &[u8], empty_label: &[u8]) -> [u8; 32] {
    if leaves.is_empty() {
        let mut hasher = blake3::Hasher::new();
        hasher.update(empty_label);
        return *hasher.finalize().as_bytes();
    }
    let mut level: Vec<[u8; 32]> = leaves.to_vec();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i < level.len() {
            if i + 1 == level.len() {
                next.push(level[i]);
                i += 1;
            } else {
                let mut hasher = blake3::Hasher::new();
                hasher.update(node_label);
                hasher.update(&level[i]);
                hasher.update(&level[i + 1]);
                next.push(*hasher.finalize().as_bytes());
                i += 2;
            }
        }
        level = next;
    }
    level[0]
}

/// Compute the trust root over entries sorted by `gateway_id` ascending.
///
/// A duplicate `gateway_id` is refused: the committed state has one entry per
/// gateway. The leaf preimage is
/// `"octo:drs:trust-leaf:v1" || gateway_id || u64_be(composite)` and an
/// internal node is `"octo:drs:trust-node:v1" || left || right`. An odd node is
/// promoted unchanged; the empty commitment hashes `"octo:drs:trust-empty:v1"`.
pub fn compute_trust_root(entries: &[TrustEntry], epoch: u64) -> Result<TrustRoot, DrsError> {
    let mut sorted = entries.to_vec();
    for entry in &sorted {
        compute_trust_score(entry.composite)?;
    }
    sorted.sort_by_key(|e| e.gateway_id);
    for pair in sorted.windows(2) {
        if pair[0].gateway_id == pair[1].gateway_id {
            return Err(DrsError::InvalidRoute {
                field: format!("duplicate trust entry for gateway {:?}", pair[0].gateway_id),
            });
        }
    }
    let leaves: Vec<[u8; 32]> = sorted
        .iter()
        .map(|e| {
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"octo:drs:trust-leaf:v1");
            hasher.update(&e.gateway_id);
            hasher.update(&e.composite.to_be_bytes());
            *hasher.finalize().as_bytes()
        })
        .collect();
    let trust_root = merkle_root(
        &leaves,
        b"octo:drs:trust-node:v1",
        b"octo:drs:trust-empty:v1",
    );
    Ok(TrustRoot {
        trust_root,
        epoch,
        entry_count: sorted.len() as u64,
    })
}

/// The committed trust state for one epoch (RFC-0856 §9.2).
///
/// The state is built from the epoch's RFC-0860 `RelayScore.composite` values,
/// commits to them with [`compute_trust_root`], and verifies that a route's
/// `trust_score` is the normalized committed composite of its advertising
/// gateway (`source_gateway`) at the route's `trust_epoch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustState {
    entries: BTreeMap<[u8; 32], TrustEntry>,
    root: TrustRoot,
    /// True only after the state's root has been checked against a
    /// consensus-carried `TrustRoot` (`from_entries_with_root` or
    /// `verify_commitment`). An unverified state never accepts routes.
    verified: bool,
}

impl TrustState {
    /// Build an epoch trust state locally. Duplicate gateways and
    /// out-of-range composites are refused.
    ///
    /// This constructor commits to the entries it was given; a verifier that
    /// receives entries from the network MUST use [`Self::from_entries_with_root`]
    /// (or call [`Self::verify_commitment`]) against the consensus-carried
    /// `TrustRoot` (RFC-0856 §9.2).
    pub fn from_entries(entries: Vec<TrustEntry>, epoch: u64) -> Result<Self, DrsError> {
        let root = compute_trust_root(&entries, epoch)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            map.insert(entry.gateway_id, entry);
        }
        Ok(Self {
            entries: map,
            root,
            verified: false,
        })
    }

    /// Build an epoch trust state and verify its root against the
    /// consensus-carried commitment (RFC-0856 §9.2).
    ///
    /// A root, epoch or entry-count disagreement is refused with the
    /// matching `TrustRoot*` error variant.
    pub fn from_entries_with_root(
        entries: Vec<TrustEntry>,
        epoch: u64,
        expected_root: &TrustRoot,
    ) -> Result<Self, DrsError> {
        let mut state = Self::from_entries(entries, epoch)?;
        state.verify_commitment(expected_root)?;
        Ok(state)
    }

    /// Verify this state's root against an expected commitment and mark it
    /// verified (RFC-0856 §9.2).
    ///
    /// The commitment is checked field by field: `trust_root`, then `epoch`,
    /// then `entry_count`. Only a successful check marks the state verified,
    /// and only a verified state accepts routes.
    pub fn verify_commitment(&mut self, expected_root: &TrustRoot) -> Result<(), DrsError> {
        if expected_root.trust_root != self.root.trust_root {
            return Err(DrsError::TrustRootMismatch {
                expected: expected_root.trust_root,
                actual: self.root.trust_root,
            });
        }
        if expected_root.epoch != self.root.epoch {
            return Err(DrsError::TrustRootEpochMismatch {
                expected: expected_root.epoch,
                actual: self.root.epoch,
            });
        }
        if expected_root.entry_count != self.root.entry_count {
            return Err(DrsError::TrustRootEntryCountMismatch {
                expected: expected_root.entry_count,
                actual: self.root.entry_count,
            });
        }
        self.verified = true;
        Ok(())
    }

    /// Whether this state has been verified against a consensus `TrustRoot`.
    pub fn is_verified(&self) -> bool {
        self.verified
    }

    /// The Merkle commitment for this state.
    pub fn root(&self) -> TrustRoot {
        self.root
    }

    /// Return a gateway's committed composite, if present.
    pub fn composite(&self, gateway_id: &[u8; 32]) -> Option<u64> {
        self.entries.get(gateway_id).map(|entry| entry.composite)
    }

    /// Verify a route's `trust_score` against this committed state
    /// (RFC-0856 §9.2). The route's `trust_epoch` MUST equal the state's
    /// epoch, the advertising gateway MUST have an entry, and `trust_score`
    /// MUST equal the normalized composite.
    pub fn verify_route_trust(&self, route: &DeterministicRoute) -> Result<(), DrsError> {
        if !self.verified {
            return Err(DrsError::TrustRootUnverified {
                epoch: self.root.epoch,
            });
        }
        if route.trust_epoch != self.root.epoch {
            return Err(DrsError::TrustRootUnavailable {
                epoch: route.trust_epoch,
            });
        }
        let Some(composite) = self.composite(&route.source_gateway) else {
            return Err(DrsError::TrustEntryMissing {
                gateway_id: route.source_gateway,
                epoch: route.trust_epoch,
            });
        };
        let expected = compute_trust_score(composite)?;
        if expected != route.trust_score {
            return Err(DrsError::TrustScoreMismatch {
                expected,
                actual: route.trust_score,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::domain::RouteDomain;
    use crate::drs::route::{compute_transport_vector_root, RouteHop, TransportVector};

    #[test]
    fn test_trust_state_commitment_requires_expected_root() {
        let entries = vec![TrustEntry {
            gateway_id: [0x11; 32],
            composite: 4_750_000,
        }];
        let mut state = TrustState::from_entries(entries.clone(), 7).unwrap();
        assert!(!state.is_verified());
        let root = state.root();
        assert!(state.verify_commitment(&root).is_ok());
        assert!(state.is_verified());
        assert!(TrustState::from_entries_with_root(entries.clone(), 7, &root).is_ok());

        let mut forged_root = root;
        forged_root.trust_root[0] ^= 1;
        assert!(matches!(
            TrustState::from_entries_with_root(entries.clone(), 7, &forged_root),
            Err(DrsError::TrustRootMismatch { .. })
        ));
        let mut wrong_epoch = root;
        wrong_epoch.epoch = 8;
        assert!(matches!(
            TrustState::from_entries_with_root(entries.clone(), 7, &wrong_epoch),
            Err(DrsError::TrustRootEpochMismatch {
                expected: 8,
                actual: 7
            })
        ));
        let mut wrong_count = root;
        wrong_count.entry_count = 99;
        assert!(matches!(
            TrustState::from_entries_with_root(entries, 7, &wrong_count),
            Err(DrsError::TrustRootEntryCountMismatch {
                expected: 99,
                actual: 1
            })
        ));
    }

    #[test]
    fn test_trust_score_bounds() {
        assert_eq!(normalize_relay_score(0), 0);
        assert_eq!(normalize_relay_score(RELAY_COMPOSITE_MAX), DRS_TRUST_MAX);
        assert_eq!(normalize_relay_score(4_750_000), 500_000);
        assert_eq!(normalize_relay_score(u64::MAX), DRS_TRUST_MAX);
    }

    #[test]
    fn test_trust_score_floor_division() {
        // 9_500_000 / 2 = 4_750_000 -> exactly 500_000
        assert_eq!(normalize_relay_score(4_750_000), 500_000);
        // 9_500_001 clamps to max before the division
        assert_eq!(normalize_relay_score(9_500_001), 1_000_000);
    }

    #[test]
    fn test_compute_trust_score_rejects_over_max() {
        assert_eq!(compute_trust_score(0).unwrap(), 0);
        assert_eq!(compute_trust_score(9_500_000).unwrap(), 1_000_000);
        assert!(matches!(
            compute_trust_score(9_500_001),
            Err(DrsError::TrustScoreOutOfRange {
                composite: 9_500_001,
                max: 9_500_000
            })
        ));
    }

    #[test]
    fn test_trust_root_is_order_independent() {
        let a = TrustEntry {
            gateway_id: [0x01; 32],
            composite: 100,
        };
        let b = TrustEntry {
            gateway_id: [0x02; 32],
            composite: 200,
        };
        assert_eq!(
            compute_trust_root(&[a, b], 7).unwrap(),
            compute_trust_root(&[b, a], 7).unwrap()
        );
        assert_eq!(compute_trust_root(&[], 7).unwrap().entry_count, 0);
        assert_ne!(
            compute_trust_root(&[], 7).unwrap().trust_root,
            compute_trust_root(&[a], 7).unwrap().trust_root
        );
    }

    #[test]
    fn test_trust_root_rejects_duplicate_gateway() {
        let a = TrustEntry {
            gateway_id: [0x01; 32],
            composite: 100,
        };
        assert!(matches!(
            compute_trust_root(&[a, a], 7),
            Err(DrsError::InvalidRoute { .. })
        ));
    }

    #[test]
    fn test_trust_state_verifies_route() {
        let hop = RouteHop {
            hop_index: 0,
            gateway_id: [0x02; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 1,
                censorship_score: 1,
                cost_class: 1,
            },
        };
        let hops = vec![hop];
        let mut state = TrustState::from_entries(
            vec![TrustEntry {
                gateway_id: [0x01; 32],
                composite: 4_750_000,
            }],
            7,
        )
        .unwrap();
        let root = state.root();
        state.verify_commitment(&root).unwrap();
        let mut route = DeterministicRoute {
            route_id: [0u8; 32],
            domain: RouteDomain::global(1),
            source_gateway: [0x01; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 500_000,
            trust_epoch: 7,
            bandwidth_class: 0,
            latency_class: 0,
            censorship_resistance_class: 0,
            route_cost: 0,
            route_epoch: 1,
            valid_until_epoch: 0,
            signing_algorithm: [0u8; 16],
            signature: vec![],
        };
        route.transport_vector_root = compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        assert!(state.verify_route_trust(&route).is_ok());

        let mut forged = route.clone();
        forged.trust_score = 1_000_000;
        forged.route_id = forged.compute_route_id();
        assert!(matches!(
            state.verify_route_trust(&forged),
            Err(DrsError::TrustScoreMismatch { .. })
        ));

        let mut wrong_epoch = route.clone();
        wrong_epoch.trust_epoch = 8;
        assert!(matches!(
            state.verify_route_trust(&wrong_epoch),
            Err(DrsError::TrustRootUnavailable { epoch: 8 })
        ));

        let mut missing = route.clone();
        missing.source_gateway = [0x09; 32];
        assert!(matches!(
            state.verify_route_trust(&missing),
            Err(DrsError::TrustEntryMissing { .. })
        ));
    }
}
