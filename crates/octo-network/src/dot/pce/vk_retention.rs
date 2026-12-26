//! Superseded-manifest retention, eviction and responder selection
//! (RFC-0854p-b §7, §3).
//!
//! The store retains canonical manifest bytes for served missions only, keeps
//! the current accepted manifest plus up to 16 existing predecessors per
//! chain, and bounds total retained bytes and chain count per node with
//! deterministic eviction.

use std::collections::{BTreeMap, BTreeSet};

use crate::dot::pce::vk::{AcceptedVkManifest, MAX_VK_MANIFEST_LEN};
use crate::dot::pce::vk_fetch::VkManifestFetch;

/// Chain predecessors retained in addition to the current accepted manifest
/// (RFC-0854p-b §7).
pub const VK_MANIFEST_RETENTION_DEPTH: usize = 16;

/// Revocation propagation liveness target in logical epochs (RFC-0854p-b §7).
pub const VK_REVOCATION_PROPAGATION_SLA_EPOCHS: u64 = 2;

/// Worst-case bytes of one 17-manifest window
/// (`17 × 16_782_567 = 285_303_639`).
pub const MAX_RETAINED_WINDOW_BYTES: usize =
    (VK_MANIFEST_RETENTION_DEPTH + 1) * MAX_VK_MANIFEST_LEN;

/// A mission's identity for retention: `(network_id, mission_id)`.
pub type MissionKey = (u32, [u8; 32]);

/// One retained manifest in the accepted chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedManifest {
    pub epoch: u64,
    pub vk_root: [u8; 32],
    pub format_version: u16,
    pub canonical_bytes: Vec<u8>,
}

/// Retained chain for one served mission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedChain {
    pub accepted: AcceptedVkManifest,
    /// Ascending by epoch; the last entry is the current accepted manifest.
    pub manifests: Vec<RetainedManifest>,
}

/// Retention configuration or acceptance refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VkRetentionError {
    InvalidConfiguration(String),
    ManifestTooLarge {
        actual: usize,
        limit: usize,
    },
    MalformedManifestBytes(String),
    StaleManifest {
        accepted_epoch: u64,
        candidate_epoch: u64,
    },
    RefusedRetention(MissionKey),
}

impl std::fmt::Display for VkRetentionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfiguration(detail) => {
                write!(f, "invalid retention configuration: {detail}")
            }
            Self::ManifestTooLarge { actual, limit } => {
                write!(f, "manifest length {actual} exceeds {limit}")
            }
            Self::MalformedManifestBytes(detail) => {
                write!(f, "malformed manifest bytes: {detail}")
            }
            Self::StaleManifest {
                accepted_epoch,
                candidate_epoch,
            } => write!(
                f,
                "manifest epoch {candidate_epoch} does not advance accepted epoch {accepted_epoch}"
            ),
            Self::RefusedRetention(key) => {
                write!(f, "retention refused for mission {key:?}")
            }
        }
    }
}

impl std::error::Error for VkRetentionError {}

/// Outcome of offering an accepted manifest to the retention store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionOutcome {
    /// True when the manifest is retained (served mission and within bounds).
    pub retained: bool,
    /// Whole chains evicted to satisfy the total bounds.
    pub evicted: Vec<MissionKey>,
}

/// Per-node retention store over its served-mission set (RFC-0854p-b §7).
#[derive(Debug, Clone)]
pub struct VkRetentionStore {
    max_mission_chains: usize,
    storage_cap: usize,
    served_missions: BTreeSet<MissionKey>,
    chains: BTreeMap<MissionKey, RetainedChain>,
}

impl VkRetentionStore {
    /// Create a store with a finite maximum mission count `M` (at least 1) and
    /// a storage cap of at least `M × 285_303_639` bytes.
    pub fn new(max_mission_chains: usize, storage_cap: usize) -> Result<Self, VkRetentionError> {
        if max_mission_chains == 0 {
            return Err(VkRetentionError::InvalidConfiguration(
                "maximum served mission chain count must be at least 1".into(),
            ));
        }
        let minimum_cap = max_mission_chains
            .checked_mul(MAX_RETAINED_WINDOW_BYTES)
            .ok_or_else(|| VkRetentionError::InvalidConfiguration("storage cap overflow".into()))?;
        if storage_cap < minimum_cap {
            return Err(VkRetentionError::InvalidConfiguration(format!(
                "storage cap {storage_cap} is below M × 285_303_639 = {minimum_cap}"
            )));
        }
        Ok(Self {
            max_mission_chains,
            storage_cap,
            served_missions: BTreeSet::new(),
            chains: BTreeMap::new(),
        })
    }

    /// Admit a mission into the node's served-mission set.
    pub fn admit_mission(&mut self, network_id: u32, mission_id: [u8; 32]) {
        self.served_missions.insert((network_id, mission_id));
    }

    /// Whether a mission is in the served-mission set.
    pub fn is_served(&self, network_id: u32, mission_id: &[u8; 32]) -> bool {
        self.served_missions.contains(&(network_id, *mission_id))
    }

    /// Remove a mission from the served-mission set, ending retention for it
    /// (§7 case (e)).
    pub fn remove_served_mission(&mut self, network_id: u32, mission_id: [u8; 32]) {
        let key = (network_id, mission_id);
        self.served_missions.remove(&key);
        self.chains.remove(&key);
    }

    /// Total retained manifest bytes over all chains.
    pub fn total_retained_bytes(&self) -> usize {
        self.chains
            .values()
            .flat_map(|chain| chain.manifests.iter())
            .map(|manifest| manifest.canonical_bytes.len())
            .sum()
    }

    /// Number of retained mission chains.
    pub fn retained_chain_count(&self) -> usize {
        self.chains.len()
    }

    /// Retained manifests for one mission.
    pub fn retained_chain(&self, network_id: u32, mission_id: &[u8; 32]) -> Option<&RetainedChain> {
        self.chains.get(&(network_id, *mission_id))
    }

    /// Offer a successfully resolved manifest to retention.
    ///
    /// Only served missions retain bytes; a non-served mission returns
    /// `retained = false` and changes nothing. On a served mission the chain
    /// keeps at most `17` manifests (current + up to 16 existing predecessors)
    /// and evicts other chains in lowest `last_accepted.epoch` order (ties
    /// broken by the lexicographically lowest `(network_id, mission_id)` pair)
    /// until both bounds hold. The chain being accepted is never an eviction
    /// candidate.
    pub fn accept_manifest(
        &mut self,
        network_id: u32,
        mission_id: [u8; 32],
        accepted: AcceptedVkManifest,
        canonical_bytes: Vec<u8>,
    ) -> Result<RetentionOutcome, VkRetentionError> {
        let key = (network_id, mission_id);
        if canonical_bytes.len() > MAX_VK_MANIFEST_LEN {
            return Err(VkRetentionError::ManifestTooLarge {
                actual: canonical_bytes.len(),
                limit: MAX_VK_MANIFEST_LEN,
            });
        }
        let format_version = manifest_format_version(&canonical_bytes)?;
        if !self.served_missions.contains(&key) {
            return Ok(RetentionOutcome {
                retained: false,
                evicted: Vec::new(),
            });
        }
        if let Some(chain) = self.chains.get(&key) {
            if accepted.epoch <= chain.accepted.epoch {
                let current_matches = chain.manifests.last().is_some_and(|current| {
                    current.epoch == accepted.epoch
                        && current.vk_root == accepted.vk_root
                        && current.canonical_bytes == canonical_bytes
                });
                if current_matches {
                    return Ok(RetentionOutcome {
                        retained: true,
                        evicted: Vec::new(),
                    });
                }
                return Err(VkRetentionError::StaleManifest {
                    accepted_epoch: chain.accepted.epoch,
                    candidate_epoch: accepted.epoch,
                });
            }
        }
        let entry = RetainedManifest {
            epoch: accepted.epoch,
            vk_root: accepted.vk_root,
            format_version,
            canonical_bytes,
        };
        match self.chains.get_mut(&key) {
            Some(chain) => {
                chain.manifests.push(entry);
                chain.accepted = accepted;
                let excess = chain
                    .manifests
                    .len()
                    .saturating_sub(VK_MANIFEST_RETENTION_DEPTH + 1);
                if excess > 0 {
                    chain.manifests.drain(0..excess);
                }
            }
            None => {
                self.chains.insert(
                    key,
                    RetainedChain {
                        accepted,
                        manifests: vec![entry],
                    },
                );
            }
        }

        let mut evicted = Vec::new();
        while self.chains.len() > self.max_mission_chains
            || self.total_retained_bytes() > self.storage_cap
        {
            let victim = self
                .chains
                .iter()
                .filter(|(candidate, _)| **candidate != key)
                .min_by_key(|(candidate, chain)| (chain.accepted.epoch, **candidate))
                .map(|(candidate, _)| *candidate);
            match victim {
                Some(victim) => {
                    self.chains.remove(&victim);
                    evicted.push(victim);
                }
                None => {
                    // The chain being accepted alone exceeds the configured
                    // bounds; refuse retention for it (local service drop)
                    // and restore the store to its prior state.
                    self.chains.remove(&key);
                    return Err(VkRetentionError::RefusedRetention(key));
                }
            }
        }
        Ok(RetentionOutcome {
            retained: true,
            evicted,
        })
    }

    /// Select the reply bytes for a fetch request, following RFC-0854p-b §3.
    ///
    /// `wanted_vk_root = None` returns the current accepted manifest.
    /// `Some(r)` selects among retained manifests for the mission with
    /// `vk_root == r`, narrowed to `required_format` only when the responder
    /// holds that required format among the same-root manifests, then lowest
    /// `epoch`, breaking an equal-epoch tie by lexicographically lowest
    /// canonical bytes.
    pub fn answer_fetch(
        &self,
        network_id: u32,
        mission_id: &[u8; 32],
        wanted_vk_root: Option<[u8; 32]>,
        required_format: Option<u16>,
    ) -> Option<Vec<u8>> {
        let chain = self.chains.get(&(network_id, *mission_id))?;
        match wanted_vk_root {
            None => chain
                .manifests
                .iter()
                .rev()
                .find(|manifest| {
                    manifest.epoch == chain.accepted.epoch
                        && manifest.vk_root == chain.accepted.vk_root
                })
                .or_else(|| chain.manifests.last())
                .map(|manifest| manifest.canonical_bytes.clone()),
            Some(root) => {
                let candidates: Vec<&RetainedManifest> = chain
                    .manifests
                    .iter()
                    .filter(|manifest| manifest.vk_root == root)
                    .collect();
                if candidates.is_empty() {
                    return None;
                }
                let mut narrowed = candidates.clone();
                if let Some(format) = required_format {
                    let matching: Vec<&RetainedManifest> = candidates
                        .iter()
                        .copied()
                        .filter(|manifest| manifest.format_version == format)
                        .collect();
                    if !matching.is_empty() {
                        narrowed = matching;
                    }
                }
                narrowed
                    .into_iter()
                    .min_by(|a, b| {
                        a.epoch
                            .cmp(&b.epoch)
                            .then_with(|| a.canonical_bytes.cmp(&b.canonical_bytes))
                    })
                    .map(|manifest| manifest.canonical_bytes.clone())
            }
        }
    }

    /// Serve a decoded fetch request, using `required_format` as the served
    /// mission's provisioned authority format.
    pub fn serve_request(
        &self,
        request: &VkManifestFetch,
        required_format: Option<u16>,
    ) -> Option<Vec<u8>> {
        self.answer_fetch(
            request.network_id,
            &request.mission_id,
            request.wanted_vk_root,
            required_format,
        )
    }
}

fn manifest_format_version(bytes: &[u8]) -> Result<u16, VkRetentionError> {
    if bytes.len() < 6 {
        return Err(VkRetentionError::MalformedManifestBytes(
            "manifest shorter than field 1".into(),
        ));
    }
    let field_id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if field_id != 1 {
        return Err(VkRetentionError::MalformedManifestBytes(format!(
            "DCS field {field_id} where 1 was expected"
        )));
    }
    let version = u16::from_be_bytes([bytes[4], bytes[5]]);
    if version != 0x0001 && version != 0x0002 {
        return Err(VkRetentionError::MalformedManifestBytes(format!(
            "manifest version {version:#06x} is not 0x0001 or 0x0002"
        )));
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_bytes(epoch: u64, format: u16, padding: usize) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&format.to_be_bytes());
        out.extend_from_slice(&epoch.to_be_bytes());
        out.resize(6 + 8 + padding, 0);
        out
    }

    fn accepted(epoch: u64, root_byte: u8) -> AcceptedVkManifest {
        AcceptedVkManifest {
            vk_root: [root_byte; 32],
            epoch,
        }
    }

    #[test]
    fn configuration_bounds() {
        assert!(matches!(
            VkRetentionStore::new(0, MAX_RETAINED_WINDOW_BYTES),
            Err(VkRetentionError::InvalidConfiguration(_))
        ));
        assert!(matches!(
            VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES - 1),
            Err(VkRetentionError::InvalidConfiguration(_))
        ));
        let store = VkRetentionStore::new(2, 2 * MAX_RETAINED_WINDOW_BYTES).unwrap();
        assert_eq!(store.retained_chain_count(), 0);
        assert_eq!(MAX_RETAINED_WINDOW_BYTES, 285_303_639);
    }

    #[test]
    fn retention_window_keeps_current_plus_16_predecessors() {
        let mut store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        store.admit_mission(1, [0x11; 32]);
        for epoch in 0..=20u64 {
            let bytes = manifest_bytes(epoch, 1, 10);
            let outcome = store
                .accept_manifest(1, [0x11; 32], accepted(epoch, 1), bytes)
                .unwrap();
            assert!(outcome.retained);
        }
        let chain = store.retained_chain(1, &[0x11; 32]).unwrap();
        assert_eq!(chain.manifests.len(), 17);
        assert_eq!(chain.manifests[0].epoch, 4);
        assert_eq!(chain.manifests.last().unwrap().epoch, 20);
        assert_eq!(store.total_retained_bytes(), 17 * 24);
        // The current accepted manifest is returned for a None request.
        assert_eq!(
            store.answer_fetch(1, &[0x11; 32], None, None).unwrap(),
            manifest_bytes(20, 1, 10)
        );
    }

    #[test]
    fn non_served_mission_is_not_retained() {
        let mut store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        let outcome = store
            .accept_manifest(1, [0x22; 32], accepted(1, 2), manifest_bytes(1, 1, 0))
            .unwrap();
        assert!(!outcome.retained);
        assert_eq!(store.retained_chain_count(), 0);
        assert_eq!(store.total_retained_bytes(), 0);

        // Removing a served mission ends retention (case (e)).
        store.admit_mission(1, [0x11; 32]);
        store
            .accept_manifest(1, [0x11; 32], accepted(1, 1), manifest_bytes(1, 1, 0))
            .unwrap();
        assert_eq!(store.retained_chain_count(), 1);
        store.remove_served_mission(1, [0x11; 32]);
        assert_eq!(store.retained_chain_count(), 0);
        assert!(!store.is_served(1, &[0x11; 32]));
    }

    #[test]
    fn eviction_order_lowest_epoch_then_key() {
        let mut store = VkRetentionStore::new(2, 2 * MAX_RETAINED_WINDOW_BYTES).unwrap();
        for mission in [[0x01; 32], [0x02; 32], [0x03; 32]] {
            store.admit_mission(1, mission);
        }
        // Two chains: A epoch 10, B epoch 5.
        store
            .accept_manifest(1, [0x01; 32], accepted(10, 1), manifest_bytes(10, 1, 0))
            .unwrap();
        store
            .accept_manifest(1, [0x02; 32], accepted(5, 2), manifest_bytes(5, 1, 0))
            .unwrap();
        // Accepting C (epoch 7) makes three chains; B (lowest epoch) evicts.
        let outcome = store
            .accept_manifest(1, [0x03; 32], accepted(7, 3), manifest_bytes(7, 1, 0))
            .unwrap();
        assert_eq!(outcome.evicted, vec![(1, [0x02; 32])]);
        assert_eq!(store.retained_chain_count(), 2);

        // Equal-epoch tie breaks by lowest (network_id, mission_id).
        let mut tie2 = VkRetentionStore::new(2, 2 * MAX_RETAINED_WINDOW_BYTES).unwrap();
        for mission in [[0x02; 32], [0x01; 32], [0x03; 32]] {
            tie2.admit_mission(1, mission);
        }
        tie2.accept_manifest(1, [0x02; 32], accepted(8, 2), manifest_bytes(8, 1, 0))
            .unwrap();
        tie2.accept_manifest(1, [0x01; 32], accepted(8, 1), manifest_bytes(8, 1, 0))
            .unwrap();
        let outcome = tie2
            .accept_manifest(1, [0x03; 32], accepted(8, 3), manifest_bytes(8, 1, 0))
            .unwrap();
        assert_eq!(outcome.evicted, vec![(1, [0x01; 32])]);
        assert!(tie2.retained_chain(1, &[0x02; 32]).is_some());
        assert!(tie2.retained_chain(1, &[0x03; 32]).is_some());
    }

    #[test]
    fn duplicate_root_selection_narrows_format_then_epoch() {
        let mut store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        store.admit_mission(1, [0x11; 32]);
        // Two accepted manifests sharing vk_root [0xAA; 32]: epoch 5 in
        // format 1 and epoch 8 in format 2.
        store
            .accept_manifest(1, [0x11; 32], accepted(5, 0xAA), manifest_bytes(5, 1, 0))
            .unwrap();
        store
            .accept_manifest(1, [0x11; 32], accepted(8, 0xAA), manifest_bytes(8, 2, 0))
            .unwrap();
        // Required format 2 narrows to the epoch-8 manifest.
        assert_eq!(
            store
                .answer_fetch(1, &[0x11; 32], Some([0xAA; 32]), Some(2))
                .unwrap(),
            manifest_bytes(8, 2, 0)
        );
        // Required format 1 narrows to the epoch-5 manifest.
        assert_eq!(
            store
                .answer_fetch(1, &[0x11; 32], Some([0xAA; 32]), Some(1))
                .unwrap(),
            manifest_bytes(5, 1, 0)
        );
        // No required format (or one no same-root manifest is in): lowest
        // epoch wins.
        assert_eq!(
            store
                .answer_fetch(1, &[0x11; 32], Some([0xAA; 32]), None)
                .unwrap(),
            manifest_bytes(5, 1, 0)
        );
        assert_eq!(
            store
                .answer_fetch(1, &[0x11; 32], Some([0xAA; 32]), Some(9))
                .unwrap(),
            manifest_bytes(5, 1, 0)
        );
        // Unknown root yields no reply.
        assert!(store
            .answer_fetch(1, &[0x11; 32], Some([0xBB; 32]), None)
            .is_none());
        // None request names the current accepted manifest (epoch 8).
        assert_eq!(
            store.answer_fetch(1, &[0x11; 32], None, None).unwrap(),
            manifest_bytes(8, 2, 0)
        );
    }

    #[test]
    fn stale_manifest_and_size_refusals() {
        let mut store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        store.admit_mission(1, [0x11; 32]);
        store
            .accept_manifest(1, [0x11; 32], accepted(5, 1), manifest_bytes(5, 1, 0))
            .unwrap();
        assert!(matches!(
            store.accept_manifest(1, [0x11; 32], accepted(5, 2), manifest_bytes(5, 1, 0)),
            Err(VkRetentionError::StaleManifest { .. })
        ));
        assert!(matches!(
            store.accept_manifest(
                1,
                [0x11; 32],
                accepted(6, 1),
                vec![0u8; MAX_VK_MANIFEST_LEN + 1]
            ),
            Err(VkRetentionError::ManifestTooLarge { .. })
        ));
        assert!(matches!(
            store.accept_manifest(1, [0x11; 32], accepted(6, 1), vec![0u8; 3]),
            Err(VkRetentionError::MalformedManifestBytes(_))
        ));
    }
}
