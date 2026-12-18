//! Mission Identity (RFC-0855 §2.1).
//!
//! `MissionId` is the canonical mission identifier carried by chain-level
//! configuration types (RFC-0985 §C6's `MissionConfigError`,
//! `MissionParams::validate_against`). It lives in the identity substrate so
//! the configuration carrier below `octo-network` can name it without an
//! upward dependency.

use thiserror::Error;

use crate::retention::EpochRetentionPolicyId;

/// The descriptor settings folded into the `MissionId` preimage
/// (RFC-0855 §2.1 / §2.2, widened by RFC-0985 §C6.3).
///
/// These are the mission-descriptor fields that bind a mission's identity to
/// its declared settings, so two missions with identical genesis inputs but
/// different settings cannot share a `MissionId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionDescriptorSettings {
    /// Mission type discriminator (RFC-0855 §2.3).
    pub mission_type: u16,
    /// Governance model id (RFC-0855 §11.1).
    pub governance_model: u16,
    /// Cryptographic suite id.
    pub cryptographic_suite: u16,
    /// Participant ceiling. Zero means unlimited.
    pub max_participants: u32,
    /// Participant floor.
    pub min_participants: u32,
    /// Lifetime in epochs. Zero means permanent.
    pub ttl_epochs: u64,
    /// Descriptor flags bitmap (RFC-0855 §2.2).
    pub flags: u64,
    /// Retention policy in force (RFC-0984 §R1).
    pub retention_policy: EpochRetentionPolicyId,
}

impl MissionDescriptorSettings {
    /// Construct descriptor settings in the canonical field order.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        mission_type: u16,
        governance_model: u16,
        cryptographic_suite: u16,
        max_participants: u32,
        min_participants: u32,
        ttl_epochs: u64,
        flags: u64,
        retention_policy: EpochRetentionPolicyId,
    ) -> Self {
        Self {
            mission_type,
            governance_model,
            cryptographic_suite,
            max_participants,
            min_participants,
            ttl_epochs,
            flags,
            retention_policy,
        }
    }
}

/// Why a byte slice could not be decoded as a [`MissionId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("invalid MissionId bytes: expected {expected}, got {actual}")]
pub struct MissionIdError {
    /// The canonical encoded length (`MissionId::SIZE`).
    pub expected: usize,
    /// The length of the slice that was supplied.
    pub actual: usize,
}

/// Globally unique mission identifier.
///
/// `mission_hash = BLAKE3-256(` over the widened preimage, in this exact byte
/// order (all integers big-endian):
///
/// ```text
/// creator_peer_id (32 raw)
/// || creation_epoch (u64)
/// || genesis_nonce (32 raw)
/// || mission_type (u16)
/// || governance_model (u16)
/// || cryptographic_suite (u16)
/// || max_participants (u32)
/// || min_participants (u32)
/// || ttl_epochs (u64)
/// || flags (u64)
/// || retention_policy (u16)
/// )`
/// ```
///
/// Determinism: given identical genesis inputs and descriptor settings, all
/// nodes compute identical MissionId.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
#[repr(C)]
pub struct MissionId {
    /// Network identifier
    pub network_id: u32,
    /// BLAKE3-256 of mission genesis material
    pub mission_hash: [u8; 32],
    /// Protocol version
    pub version: u16,
}

impl MissionId {
    /// Size of serialized MissionId: 4 + 32 + 2 = 38 bytes
    pub const SIZE: usize = 38;

    /// Create a new MissionId by deriving mission_hash from genesis material
    /// and descriptor settings.
    pub fn new(
        network_id: u32,
        creator_peer_id: &[u8; 32],
        creation_epoch: u64,
        genesis_nonce: &[u8; 32],
        version: u16,
        settings: &MissionDescriptorSettings,
    ) -> Self {
        let mission_hash =
            Self::derive_hash(creator_peer_id, creation_epoch, genesis_nonce, settings);
        Self {
            network_id,
            mission_hash,
            version,
        }
    }

    /// Derive mission_hash deterministically from genesis material and
    /// descriptor settings.
    ///
    /// The preimage is the widened RFC-0855 §2.1 preimage: creator peer id,
    /// creation epoch, genesis nonce, then the descriptor settings in
    /// declaration order (big-endian integers).
    pub fn derive_hash(
        creator_peer_id: &[u8; 32],
        creation_epoch: u64,
        genesis_nonce: &[u8; 32],
        settings: &MissionDescriptorSettings,
    ) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(creator_peer_id);
        hasher.update(&creation_epoch.to_be_bytes());
        hasher.update(genesis_nonce);
        hasher.update(&settings.mission_type.to_be_bytes());
        hasher.update(&settings.governance_model.to_be_bytes());
        hasher.update(&settings.cryptographic_suite.to_be_bytes());
        hasher.update(&settings.max_participants.to_be_bytes());
        hasher.update(&settings.min_participants.to_be_bytes());
        hasher.update(&settings.ttl_epochs.to_be_bytes());
        hasher.update(&settings.flags.to_be_bytes());
        hasher.update(&settings.retention_policy.0.to_be_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Serialize to canonical bytes (big-endian network_id || mission_hash || version).
    #[must_use]
    pub fn to_canonical_bytes(&self) -> [u8; Self::SIZE] {
        let mut buf = [0u8; Self::SIZE];
        buf[0..4].copy_from_slice(&self.network_id.to_be_bytes());
        buf[4..36].copy_from_slice(&self.mission_hash);
        buf[36..38].copy_from_slice(&self.version.to_be_bytes());
        buf
    }

    /// Deserialize from canonical bytes.
    ///
    /// # Errors
    /// Returns [`MissionIdError`] when the slice is not exactly
    /// [`MissionId::SIZE`] bytes long.
    pub fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, MissionIdError> {
        if bytes.len() != Self::SIZE {
            return Err(MissionIdError {
                expected: Self::SIZE,
                actual: bytes.len(),
            });
        }
        let network_id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let mut mission_hash = [0u8; 32];
        mission_hash.copy_from_slice(&bytes[4..36]);
        let version = u16::from_be_bytes([bytes[36], bytes[37]]);
        Ok(Self {
            network_id,
            mission_hash,
            version,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> MissionDescriptorSettings {
        MissionDescriptorSettings::new(
            0x0001,
            0x0002,
            0x0001,
            10,
            2,
            100,
            0x0004,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        )
    }

    #[test]
    fn test_mission_id_deterministic() {
        let peer = [1u8; 32];
        let nonce = [2u8; 32];
        let id1 = MissionId::new(1, &peer, 100, &nonce, 1, &settings());
        let id2 = MissionId::new(1, &peer, 100, &nonce, 1, &settings());
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_mission_id_different_inputs() {
        let peer1 = [1u8; 32];
        let peer2 = [2u8; 32];
        let nonce = [3u8; 32];
        let id1 = MissionId::new(1, &peer1, 100, &nonce, 1, &settings());
        let id2 = MissionId::new(1, &peer2, 100, &nonce, 1, &settings());
        assert_ne!(id1.mission_hash, id2.mission_hash);
    }

    #[test]
    fn test_mission_id_serialization_roundtrip() {
        let peer = [42u8; 32];
        let nonce = [99u8; 32];
        let id = MissionId::new(7, &peer, 500, &nonce, 2, &settings());
        let bytes = id.to_canonical_bytes();
        let recovered = MissionId::from_canonical_bytes(&bytes).unwrap();
        assert_eq!(id, recovered);
    }

    #[test]
    fn test_mission_id_hash_matches_hand_built_preimage() {
        let peer = [0x11u8; 32];
        let nonce = [0x22u8; 32];
        let s = MissionDescriptorSettings::new(
            0x0102,
            0x0203,
            0x0304,
            0x1020_3040,
            0x0506_0708,
            0x1122_3344_5566_7788,
            0x0102_0304_0506_0708,
            EpochRetentionPolicyId(0x0403),
        );
        let mut preimage = Vec::new();
        preimage.extend_from_slice(&peer);
        preimage.extend_from_slice(&100u64.to_be_bytes());
        preimage.extend_from_slice(&nonce);
        preimage.extend_from_slice(&s.mission_type.to_be_bytes());
        preimage.extend_from_slice(&s.governance_model.to_be_bytes());
        preimage.extend_from_slice(&s.cryptographic_suite.to_be_bytes());
        preimage.extend_from_slice(&s.max_participants.to_be_bytes());
        preimage.extend_from_slice(&s.min_participants.to_be_bytes());
        preimage.extend_from_slice(&s.ttl_epochs.to_be_bytes());
        preimage.extend_from_slice(&s.flags.to_be_bytes());
        preimage.extend_from_slice(&s.retention_policy.0.to_be_bytes());
        let expected = *blake3::hash(&preimage).as_bytes();
        let id = MissionId::new(1, &peer, 100, &nonce, 1, &s);
        assert_eq!(id.mission_hash, expected);
    }

    #[test]
    fn test_mission_id_retention_policy_changes_hash() {
        let peer = [1u8; 32];
        let nonce = [2u8; 32];
        let mut other = settings();
        other.retention_policy = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let id1 = MissionId::new(1, &peer, 100, &nonce, 1, &settings());
        let id2 = MissionId::new(1, &peer, 100, &nonce, 1, &other);
        assert_ne!(id1.mission_hash, id2.mission_hash);
    }

    #[test]
    fn test_mission_id_each_covered_setting_changes_hash() {
        let peer = [1u8; 32];
        let nonce = [2u8; 32];
        let base = settings();
        let base_hash = MissionId::new(1, &peer, 100, &nonce, 1, &base).mission_hash;

        let mut changed = base;
        changed.mission_type = 0x0002;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.governance_model = 0x0003;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.cryptographic_suite = 0x0002;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.max_participants = 11;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.min_participants = 3;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.ttl_epochs = 101;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );

        let mut changed = base;
        changed.flags = 0x0008;
        assert_ne!(
            MissionId::new(1, &peer, 100, &nonce, 1, &changed).mission_hash,
            base_hash
        );
    }

    #[test]
    fn test_mission_id_from_bytes_too_short() {
        let result = MissionId::from_canonical_bytes(&[0u8; 10]);
        assert_eq!(
            result.unwrap_err(),
            MissionIdError {
                expected: MissionId::SIZE,
                actual: 10,
            }
        );
    }

    #[test]
    fn test_mission_id_from_bytes_too_long() {
        let result = MissionId::from_canonical_bytes(&[0u8; 50]);
        assert_eq!(
            result.unwrap_err(),
            MissionIdError {
                expected: MissionId::SIZE,
                actual: 50,
            }
        );
    }
}
