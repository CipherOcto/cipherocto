//! Verification-Key Lifecycle (RFC-0854p-a)
//!
//! `VkRecord` and `VkManifest` canonical DCS codecs (§2–§3), the domain-tagged
//! RFC 6962 `vk_root` commitment and inclusion proof (§4), the HKDF-BLAKE3 VK
//! signing key and manifest signing preimage (§5), the non-overlapping epoch
//! rotation invariants (§6), signed revocation (§7), and the ordered
//! resolution procedure (§8).

use std::collections::BTreeMap;

use crate::dot::pce::proof_type::ProofSystemId;
use crate::dot::pce::registry::{VerifierEntry, VerifierRegistry};
use crate::dot::pce::vk_context::{ProvisionedVkAuthority, MAX_VK_SIGNERS};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// Maximum verification-key length in bytes (RFC-0854p-a §2).
pub const MAX_VERIFICATION_KEY_SIZE: usize = 262_144;

/// Maximum records in one manifest (RFC-0854p-a §3).
pub const MAX_VK_RECORDS: usize = 64;

/// Maximum canonical manifest length over both formats (RFC-0854p-b §5).
pub const MAX_VK_MANIFEST_LEN: usize = 16_782_567;

/// Maximum canonical format-`0x0001` manifest length (RFC-0854p-a §3).
pub const MAX_VK_FORMAT_V1_MANIFEST_LEN: usize = 16_781_587;

/// Maximum canonical format-`0x0002` manifest length (RFC-0854p-b §5).
pub const MAX_VK_THRESHOLD_MANIFEST_LEN: usize = 16_782_567;

/// Multi-key threshold manifest format version (RFC-0854p-b §5).
pub const VK_THRESHOLD_MANIFEST_VERSION: u16 = 0x0002;

/// Largest STWO program-word count within the 262_144-byte key bound
/// (20 + 32 * 8191 = 262_132; RFC-0854p-b §6).
pub const MAX_STWO_PROGRAM_WORDS: usize = 8191;

/// Domain-separation label for the VK signing key salt (RFC-0854p-a §5).
pub const VK_SIGNING_SALT: &[u8] = b"cipherocto/dps/vk/sign/v1";

/// Domain-separation label prefix for the manifest signing preimage
/// (RFC-0854p-a §5, 25 bytes).
pub const VK_MANIFEST_SIGNING_DOMAIN: &[u8] = b"cipherocto/vk/manifest/v1";

/// Domain-separation label prefix for the format-`0x0002` signing preimage
/// (RFC-0854p-b §5, 25 bytes).
pub const VK_MANIFEST_V2_SIGNING_DOMAIN: &[u8] = b"cipherocto/vk/manifest/v2";

/// Domain-separation label for `vk_root` leaves (RFC-0854p-a §4).
pub const VK_LEAF_DOMAIN: &[u8] = b"cipherocto/vk/leaf/v1";

/// VK lifecycle refusal (RFC-0854p-a §12).
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum VkError {
    #[error("Malformed VK record or manifest: {0}")]
    Malformed(String),

    #[error("Too many VK records: {actual} (limit: {limit})")]
    TooManyRecords { actual: usize, limit: usize },

    #[error("Verification key too large: {actual} bytes (limit: {limit})")]
    VerificationKeyTooLarge { actual: usize, limit: usize },

    #[error("Duplicate VK record for proof system {proof_system_id:#06x} version {vk_version}")]
    DuplicateRecord {
        proof_system_id: u16,
        vk_version: u32,
    },

    #[error("Overlapping VK validity intervals for proof system {proof_system_id:#06x}")]
    EntryOverlap { proof_system_id: u16 },

    #[error("Invalid validity range for proof system {proof_system_id:#06x} version {vk_version}")]
    InvalidValidityRange {
        proof_system_id: u16,
        vk_version: u32,
    },

    #[error("vk_root mismatch: expected {expected:?}, got {actual:?}")]
    CommitmentMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("VK manifest signature verification failed")]
    InvalidSignature,

    #[error("Unknown proof system {0:#06x} in VK record")]
    UnknownProofSystem(u16),

    #[error("previous_vk_root mismatch: expected {expected:?}, got {actual:?}")]
    PreviousRootMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("Non-monotonic manifest epoch: expected > {expected_greater_than}, got {actual}")]
    NonMonotonicEpoch {
        expected_greater_than: u64,
        actual: u64,
    },

    #[error("Manifest format version {manifest_version:#06x} does not match the provisioned authority kind")]
    VersionContextMismatch { manifest_version: u16 },

    #[error("Signature slot count mismatch: expected {expected}, got {actual}")]
    SignerCountMismatch { expected: usize, actual: usize },

    #[error("Insufficient valid signatures: {valid} valid, threshold {threshold}")]
    InsufficientSignatures { valid: usize, threshold: usize },

    #[error("Invalid STWO verification key in record vk_version {vk_version}")]
    InvalidStwoVerificationKey { vk_version: u32 },

    #[error("Chain fetch limit reached: {limit}")]
    ChainFetchLimit { limit: usize },
}

/// A single verification-key record (RFC-0854p-a §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkRecord {
    /// Proof system this key verifies (RFC-0859 §3.1)
    pub proof_system_id: u16,
    /// Per-manifest key version; non-zero and unique per proof_system_id
    pub vk_version: u32,
    /// Opaque per-system key bytes; STWO uses RFC-0859 §5.6.1
    pub verification_key: Vec<u8>,
    /// 0x00 = Active, 0x01 = Revoked
    pub status: u8,
    /// First epoch at which this record is active (inclusive)
    pub valid_from_epoch: u64,
    /// First epoch at which this record is no longer active (exclusive), or None
    pub valid_until_epoch: Option<u64>,
    /// First epoch at which revocations take effect; Some iff status = 0x01
    pub revoked_at_epoch: Option<u64>,
}

impl VkRecord {
    /// Validate the record's §2 bounds and §7 revocation bound.
    ///
    /// Order: allocated proof system, non-zero `vk_version`, non-empty and
    /// bounded `verification_key`, known `status` (`0x00`/`0x01`),
    /// `valid_until_epoch > valid_from_epoch` when present, `status` /
    /// `revoked_at_epoch` agreement, and `valid_until_epoch <= revoked_at_epoch`
    /// when both are present (§7).
    pub fn validate(&self) -> Result<(), VkError> {
        if ProofSystemId::from_u16(self.proof_system_id).is_none() {
            return Err(VkError::UnknownProofSystem(self.proof_system_id));
        }
        if self.vk_version == 0 {
            return Err(VkError::Malformed("vk_version must be non-zero".into()));
        }
        if self.verification_key.is_empty() {
            return Err(VkError::Malformed("empty verification_key".into()));
        }
        if self.verification_key.len() > MAX_VERIFICATION_KEY_SIZE {
            return Err(VkError::VerificationKeyTooLarge {
                actual: self.verification_key.len(),
                limit: MAX_VERIFICATION_KEY_SIZE,
            });
        }
        if self.status != 0x00 && self.status != 0x01 {
            return Err(VkError::Malformed(format!(
                "invalid status {:#04x}",
                self.status
            )));
        }
        if let Some(until) = self.valid_until_epoch {
            if until <= self.valid_from_epoch {
                return Err(VkError::InvalidValidityRange {
                    proof_system_id: self.proof_system_id,
                    vk_version: self.vk_version,
                });
            }
        }
        if self.status == 0x00 && self.revoked_at_epoch.is_some() {
            return Err(VkError::Malformed(
                "status 0x00 requires revoked_at_epoch = None".into(),
            ));
        }
        if self.status == 0x01 && self.revoked_at_epoch.is_none() {
            return Err(VkError::Malformed(
                "status 0x01 requires revoked_at_epoch = Some".into(),
            ));
        }
        if let (Some(until), Some(revoked)) = (self.valid_until_epoch, self.revoked_at_epoch) {
            if until > revoked {
                return Err(VkError::Malformed(
                    "valid_until_epoch is later than revoked_at_epoch".into(),
                ));
            }
        }
        Ok(())
    }

    /// Canonical DCS encoding of the record (RFC-0854p-a §2), field ids 1–7 in
    /// declared order.
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, VkError> {
        self.validate()?;
        let mut out = Vec::new();
        write_field(&mut out, 1, &self.proof_system_id.to_be_bytes());
        write_field(&mut out, 2, &self.vk_version.to_be_bytes());
        let mut key = Vec::with_capacity(4 + self.verification_key.len());
        key.extend_from_slice(&(self.verification_key.len() as u32).to_be_bytes());
        key.extend_from_slice(&self.verification_key);
        write_field(&mut out, 3, &key);
        write_field(&mut out, 4, &[self.status]);
        write_field(&mut out, 5, &self.valid_from_epoch.to_be_bytes());
        let mut until = Vec::with_capacity(9);
        write_option_u64(&mut until, self.valid_until_epoch);
        write_field(&mut out, 6, &until);
        let mut revoked = Vec::with_capacity(9);
        write_option_u64(&mut revoked, self.revoked_at_epoch);
        write_field(&mut out, 7, &revoked);
        Ok(out)
    }

    /// Decode a canonical record (RFC-0854p-a §2) from a manifest cursor.
    fn decode_from(cursor: &mut VkCursor<'_>) -> Result<Self, VkError> {
        cursor.field_id(1)?;
        let proof_system_id = cursor.u16()?;
        cursor.field_id(2)?;
        let vk_version = cursor.u32()?;
        cursor.field_id(3)?;
        let key_len = cursor.u32()? as usize;
        if key_len == 0 {
            return Err(VkError::Malformed("empty verification_key".into()));
        }
        if key_len > MAX_VERIFICATION_KEY_SIZE {
            return Err(VkError::VerificationKeyTooLarge {
                actual: key_len,
                limit: MAX_VERIFICATION_KEY_SIZE,
            });
        }
        let verification_key = cursor.take(key_len)?.to_vec();
        cursor.field_id(4)?;
        let status = cursor.u8()?;
        cursor.field_id(5)?;
        let valid_from_epoch = cursor.u64()?;
        cursor.field_id(6)?;
        let valid_until_epoch = cursor.option_u64()?;
        cursor.field_id(7)?;
        let revoked_at_epoch = cursor.option_u64()?;
        let record = Self {
            proof_system_id,
            vk_version,
            verification_key,
            status,
            valid_from_epoch,
            valid_until_epoch,
            revoked_at_epoch,
        };
        record.validate()?;
        Ok(record)
    }

    /// Decode a standalone canonical record (RFC-0854p-a §2).
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, VkError> {
        let mut cursor = VkCursor::new(bytes);
        let record = Self::decode_from(&mut cursor)?;
        cursor.finish()?;
        Ok(record)
    }

    /// Classify the record at `current_epoch` in the §9 precedence order:
    /// Revoked → NotYetActive → Expired → Active.
    ///
    /// Requires a record that passed §2 validation (`status = 0x01` implies
    /// `revoked_at_epoch` is `Some`). An unvalidated record still returns a
    /// classification without panicking.
    pub fn state_at(&self, current_epoch: u64) -> VkRecordState {
        if self.status == 0x01 && self.revoked_at_epoch.is_some_and(|t| current_epoch >= t) {
            VkRecordState::Revoked
        } else if current_epoch < self.valid_from_epoch {
            VkRecordState::NotYetActive
        } else if self.valid_until_epoch.is_some_and(|t| current_epoch >= t) {
            VkRecordState::Expired
        } else {
            VkRecordState::Active
        }
    }
}

/// Point-in-time record state at `current_epoch` (RFC-0854p-a §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VkRecordState {
    /// `current_epoch < valid_from_epoch`
    NotYetActive,
    /// `valid_from_epoch <= current_epoch` and not yet revoked/expired
    Active,
    /// `valid_until_epoch` is `Some(t)` and `current_epoch >= t`
    Expired,
    /// `status == 0x01` and `current_epoch >= revoked_at_epoch`
    Revoked,
}

/// A signed set of verification-key records (RFC-0854p-a §3).
///
/// Format `version` `0x0001` is the single-key format with a single 64-byte
/// `signature`; `0x0002` is the multi-key threshold format
/// ([`VkThresholdManifest`], RFC-0854p-b §5), selected by the provisioned
/// authority kind. The version is a format discriminator, not a sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkManifest {
    /// Manifest format version; `0x0001` for this single-key layout
    pub version: u16,
    /// Network the manifest is valid for
    pub network_id: u32,
    /// Mission whose keys this manifest binds
    pub mission_id: [u8; 32],
    /// Logical epoch at which the manifest was published
    pub epoch: u64,
    /// Records sorted by (proof_system_id, vk_version) ascending
    pub records: Vec<VkRecord>,
    /// Merkle root over the canonical record bytes (§4)
    pub vk_root: [u8; 32],
    /// vk_root of the manifest this one supersedes; None for the first
    pub previous_vk_root: Option<[u8; 32]>,
    /// Ed25519 signature by the mission VK signing key (§5)
    pub signature: [u8; 64],
}

impl VkManifest {
    /// Canonical DCS encoding of fields 1–7 (the unsigned manifest, and the
    /// signed manifest body).
    fn encode_unsigned(&self) -> Result<Vec<u8>, VkError> {
        let mut out = Vec::new();
        write_field(&mut out, 1, &self.version.to_be_bytes());
        write_field(&mut out, 2, &self.network_id.to_be_bytes());
        write_field(&mut out, 3, &self.mission_id);
        write_field(&mut out, 4, &self.epoch.to_be_bytes());
        let mut records = Vec::new();
        records.extend_from_slice(&(self.records.len() as u32).to_be_bytes());
        for record in &self.records {
            records.extend_from_slice(&record.to_canonical_dcs_bytes()?);
        }
        write_field(&mut out, 5, &records);
        write_field(&mut out, 6, &self.vk_root);
        let mut previous = Vec::with_capacity(33);
        match &self.previous_vk_root {
            Some(root) => {
                previous.push(0x01);
                previous.extend_from_slice(root);
            }
            None => previous.push(0x00),
        }
        write_field(&mut out, 7, &previous);
        Ok(out)
    }

    /// Canonical DCS encoding of the signed manifest (fields 1–8, §3).
    ///
    /// Refuses a manifest that is not in canonical record order or carries a
    /// duplicate `(proof_system_id, vk_version)` pair.
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, VkError> {
        if self.version != 0x0001 {
            return Err(VkError::Malformed(format!(
                "manifest version {:#06x} != 0x0001",
                self.version
            )));
        }
        if self.records.is_empty() {
            return Err(VkError::Malformed("manifest has no records".into()));
        }
        if self.records.len() > MAX_VK_RECORDS {
            return Err(VkError::TooManyRecords {
                actual: self.records.len(),
                limit: MAX_VK_RECORDS,
            });
        }
        self.validate_canonical_order()?;
        let mut out = self.encode_unsigned()?;
        write_field(&mut out, 8, &self.signature);
        if out.len() > MAX_VK_FORMAT_V1_MANIFEST_LEN {
            return Err(VkError::Malformed(format!(
                "format-0x0001 manifest length {} exceeds {}",
                out.len(),
                MAX_VK_FORMAT_V1_MANIFEST_LEN
            )));
        }
        Ok(out)
    }

    /// Decode the manifest DCS layout (fields 1–8 in order, version `0x0001`,
    /// no trailing bytes, `1 <= records <= MAX_VK_RECORDS`, every record valid
    /// per §2).
    ///
    /// Ordering/duplicate checks are the resolution step 5 check
    /// ([`Self::validate_canonical_order`]) and are not run here, so a
    /// resolution reports signature and root failures ahead of them in the §8
    /// order.
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, VkError> {
        if bytes.len() > MAX_VK_FORMAT_V1_MANIFEST_LEN {
            return Err(VkError::Malformed(format!(
                "format-0x0001 manifest length {} exceeds {}",
                bytes.len(),
                MAX_VK_FORMAT_V1_MANIFEST_LEN
            )));
        }
        let mut cursor = VkCursor::new(bytes);
        cursor.field_id(1)?;
        let version = cursor.u16()?;
        if version != 0x0001 {
            return Err(VkError::Malformed(format!(
                "manifest version {version:#06x} != 0x0001"
            )));
        }
        cursor.field_id(2)?;
        let network_id = cursor.u32()?;
        cursor.field_id(3)?;
        let mission_id = cursor.array32()?;
        cursor.field_id(4)?;
        let epoch = cursor.u64()?;
        cursor.field_id(5)?;
        let count = cursor.u32()? as usize;
        if count == 0 {
            return Err(VkError::Malformed("manifest has no records".into()));
        }
        if count > MAX_VK_RECORDS {
            return Err(VkError::TooManyRecords {
                actual: count,
                limit: MAX_VK_RECORDS,
            });
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            records.push(VkRecord::decode_from(&mut cursor)?);
        }
        cursor.field_id(6)?;
        let vk_root = cursor.array32()?;
        cursor.field_id(7)?;
        let previous_vk_root = match cursor.u8()? {
            0x00 => None,
            0x01 => Some(cursor.array32()?),
            other => {
                return Err(VkError::Malformed(format!(
                    "invalid previous_vk_root option tag {other:#04x}"
                )));
            }
        };
        cursor.field_id(8)?;
        let signature = cursor.array64()?;
        cursor.finish()?;
        Ok(Self {
            version,
            network_id,
            mission_id,
            epoch,
            records,
            vk_root,
            previous_vk_root,
            signature,
        })
    }

    /// Require records sorted ascending by `(proof_system_id, vk_version)` with
    /// no duplicate pair (RFC-0854p-a §3, §8 step 5).
    ///
    /// An unsorted list is `Malformed` (never re-sorted silently); a duplicate
    /// pair is `DuplicateRecord`.
    pub fn validate_canonical_order(&self) -> Result<(), VkError> {
        for pair in self.records.windows(2) {
            let a = (pair[0].proof_system_id, pair[0].vk_version);
            let b = (pair[1].proof_system_id, pair[1].vk_version);
            if a == b {
                return Err(VkError::DuplicateRecord {
                    proof_system_id: a.0,
                    vk_version: a.1,
                });
            }
            if a > b {
                return Err(VkError::Malformed(format!(
                    "records not sorted: ({:#06x}, {}) before ({:#06x}, {})",
                    a.0, a.1, b.0, b.1
                )));
            }
        }
        Ok(())
    }

    /// Require the §6 non-overlap invariant: for one `proof_system_id`, the
    /// validity intervals `[valid_from_epoch, valid_until_epoch)` (with `None`
    /// unbounded) are disjoint.
    pub fn validate_non_overlap(&self) -> Result<(), VkError> {
        let mut by_system: BTreeMap<u16, Vec<&VkRecord>> = BTreeMap::new();
        for record in &self.records {
            by_system
                .entry(record.proof_system_id)
                .or_default()
                .push(record);
        }
        for (proof_system_id, records) in by_system {
            for i in 0..records.len() {
                for j in (i + 1)..records.len() {
                    if intervals_overlap(records[i], records[j]) {
                        return Err(VkError::EntryOverlap { proof_system_id });
                    }
                }
            }
        }
        Ok(())
    }

    /// Recompute `vk_root` from the canonical record bytes (§4).
    pub fn compute_vk_root(&self) -> Result<[u8; 32], VkError> {
        let mut leaves = Vec::with_capacity(self.records.len());
        for record in &self.records {
            leaves.push(record.to_canonical_dcs_bytes()?);
        }
        Ok(compute_vk_root(&leaves))
    }

    /// The domain-separated signing preimage: `"cipherocto/vk/manifest/v1" ||
    /// dcs_struct(fields 1 through 7)` (§5).
    pub fn signing_preimage(&self) -> Result<Vec<u8>, VkError> {
        let unsigned = self.encode_unsigned()?;
        let mut preimage = Vec::with_capacity(VK_MANIFEST_SIGNING_DOMAIN.len() + unsigned.len());
        preimage.extend_from_slice(VK_MANIFEST_SIGNING_DOMAIN);
        preimage.extend_from_slice(&unsigned);
        Ok(preimage)
    }

    /// Sign the manifest in place with `vk_signing_seed` (§5, Class B).
    pub fn sign_with_seed(&mut self, vk_signing_seed: &[u8; 32]) -> Result<(), VkError> {
        let preimage = self.signing_preimage()?;
        let signing_key = SigningKey::from_bytes(vk_signing_seed);
        self.signature = signing_key.sign(&preimage).to_bytes();
        Ok(())
    }

    /// Verify `signature` against the preimage under
    /// `vk_signing_public_key` (§5). Failure is `InvalidSignature`.
    pub fn verify_signature(&self, vk_signing_public_key: &[u8; 32]) -> Result<(), VkError> {
        let verifying_key = VerifyingKey::from_bytes(vk_signing_public_key)
            .map_err(|_| VkError::InvalidSignature)?;
        let preimage = self.signing_preimage()?;
        let signature = Signature::from_bytes(&self.signature);
        verifying_key
            .verify_strict(&preimage, &signature)
            .map_err(|_| VkError::InvalidSignature)
    }
}

/// Threshold manifest, format version `0x0002` (RFC-0854p-b §5).
///
/// Fields 1–7 match RFC-0854p-a §3; field 8 is a fixed-slot signature list
/// with one slot per authority key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkThresholdManifest {
    pub version: u16,
    pub network_id: u32,
    pub mission_id: [u8; 32],
    pub epoch: u64,
    pub records: Vec<VkRecord>,
    pub vk_root: [u8; 32],
    pub previous_vk_root: Option<[u8; 32]>,
    /// One slot per authority key, in signing_keys order
    pub signatures: Vec<Option<[u8; 64]>>,
}

impl VkThresholdManifest {
    fn encode_unsigned(&self) -> Result<Vec<u8>, VkError> {
        let mut out = Vec::new();
        write_field(&mut out, 1, &self.version.to_be_bytes());
        write_field(&mut out, 2, &self.network_id.to_be_bytes());
        write_field(&mut out, 3, &self.mission_id);
        write_field(&mut out, 4, &self.epoch.to_be_bytes());
        let mut records = Vec::new();
        records.extend_from_slice(&(self.records.len() as u32).to_be_bytes());
        for record in &self.records {
            records.extend_from_slice(&record.to_canonical_dcs_bytes()?);
        }
        write_field(&mut out, 5, &records);
        write_field(&mut out, 6, &self.vk_root);
        let mut previous = Vec::with_capacity(33);
        match &self.previous_vk_root {
            Some(root) => {
                previous.push(0x01);
                previous.extend_from_slice(root);
            }
            None => previous.push(0x00),
        }
        write_field(&mut out, 7, &previous);
        Ok(out)
    }

    /// Canonical DCS encoding of the signed format-`0x0002` manifest
    /// (fields 1–8).
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, VkError> {
        if self.version != VK_THRESHOLD_MANIFEST_VERSION {
            return Err(VkError::Malformed(format!(
                "threshold manifest version {:#06x} != 0x0002",
                self.version
            )));
        }
        if self.records.is_empty() {
            return Err(VkError::Malformed("manifest has no records".into()));
        }
        if self.records.len() > MAX_VK_RECORDS {
            return Err(VkError::TooManyRecords {
                actual: self.records.len(),
                limit: MAX_VK_RECORDS,
            });
        }
        self.validate_canonical_order()?;
        if self.signatures.is_empty() || self.signatures.len() > MAX_VK_SIGNERS {
            return Err(VkError::Malformed(format!(
                "threshold manifest signature count {} is outside 1..={}",
                self.signatures.len(),
                MAX_VK_SIGNERS
            )));
        }
        let mut out = self.encode_unsigned()?;
        let mut slots = Vec::new();
        slots.extend_from_slice(&(self.signatures.len() as u32).to_be_bytes());
        for slot in &self.signatures {
            match slot {
                Some(sig) => {
                    slots.push(0x01);
                    slots.extend_from_slice(sig);
                }
                None => slots.push(0x00),
            }
        }
        write_field(&mut out, 8, &slots);
        if out.len() > MAX_VK_THRESHOLD_MANIFEST_LEN {
            return Err(VkError::Malformed(format!(
                "format-0x0002 manifest length {} exceeds {}",
                out.len(),
                MAX_VK_THRESHOLD_MANIFEST_LEN
            )));
        }
        Ok(out)
    }

    /// Decode a format-`0x0002` manifest DCS layout (fields 1–8 in order, no
    /// trailing bytes, `1 <= records <= MAX_VK_RECORDS`,
    /// `1 <= signatures <= MAX_VK_SIGNERS`, every record valid per §2).
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, VkError> {
        if bytes.len() > MAX_VK_THRESHOLD_MANIFEST_LEN {
            return Err(VkError::Malformed(format!(
                "format-0x0002 manifest length {} exceeds {}",
                bytes.len(),
                MAX_VK_THRESHOLD_MANIFEST_LEN
            )));
        }
        let mut cursor = VkCursor::new(bytes);
        cursor.field_id(1)?;
        let version = cursor.u16()?;
        if version != VK_THRESHOLD_MANIFEST_VERSION {
            return Err(VkError::Malformed(format!(
                "threshold manifest version {version:#06x} != 0x0002"
            )));
        }
        cursor.field_id(2)?;
        let network_id = cursor.u32()?;
        cursor.field_id(3)?;
        let mission_id = cursor.array32()?;
        cursor.field_id(4)?;
        let epoch = cursor.u64()?;
        cursor.field_id(5)?;
        let count = cursor.u32()? as usize;
        if count == 0 {
            return Err(VkError::Malformed("manifest has no records".into()));
        }
        if count > MAX_VK_RECORDS {
            return Err(VkError::TooManyRecords {
                actual: count,
                limit: MAX_VK_RECORDS,
            });
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            records.push(VkRecord::decode_from(&mut cursor)?);
        }
        cursor.field_id(6)?;
        let vk_root = cursor.array32()?;
        cursor.field_id(7)?;
        let previous_vk_root = match cursor.u8()? {
            0x00 => None,
            0x01 => Some(cursor.array32()?),
            other => {
                return Err(VkError::Malformed(format!(
                    "invalid previous_vk_root option tag {other:#04x}"
                )));
            }
        };
        cursor.field_id(8)?;
        let sig_count = cursor.u32()? as usize;
        if sig_count == 0 || sig_count > MAX_VK_SIGNERS {
            return Err(VkError::Malformed(format!(
                "threshold manifest signature count {sig_count} is outside 1..={MAX_VK_SIGNERS}"
            )));
        }
        let mut signatures = Vec::with_capacity(sig_count);
        for _ in 0..sig_count {
            signatures.push(match cursor.u8()? {
                0x00 => None,
                0x01 => Some(cursor.array64()?),
                other => {
                    return Err(VkError::Malformed(format!(
                        "invalid signature slot option tag {other:#04x}"
                    )));
                }
            });
        }
        cursor.finish()?;
        Ok(Self {
            version,
            network_id,
            mission_id,
            epoch,
            records,
            vk_root,
            previous_vk_root,
            signatures,
        })
    }

    /// The format-`0x0002` signing preimage:
    /// `VK_MANIFEST_V2_SIGNING_DOMAIN || dcs_struct(fields 1 through 7)`.
    pub fn signing_preimage(&self) -> Result<Vec<u8>, VkError> {
        let unsigned = self.encode_unsigned()?;
        let mut preimage = Vec::with_capacity(VK_MANIFEST_V2_SIGNING_DOMAIN.len() + unsigned.len());
        preimage.extend_from_slice(VK_MANIFEST_V2_SIGNING_DOMAIN);
        preimage.extend_from_slice(&unsigned);
        Ok(preimage)
    }

    /// Recompute `vk_root` from the canonical record bytes (§4).
    pub fn compute_vk_root(&self) -> Result<[u8; 32], VkError> {
        let mut leaves = Vec::with_capacity(self.records.len());
        for record in &self.records {
            leaves.push(record.to_canonical_dcs_bytes()?);
        }
        Ok(compute_vk_root(&leaves))
    }

    /// Require records sorted ascending by `(proof_system_id, vk_version)`.
    pub fn validate_canonical_order(&self) -> Result<(), VkError> {
        validate_records_order(&self.records)
    }

    /// Require the §6 non-overlap invariant over the records.
    pub fn validate_non_overlap(&self) -> Result<(), VkError> {
        validate_records_non_overlap(&self.records)
    }

    /// Fill `slot` with a signature over the v2 preimage (Class B).
    pub fn sign_slot_with_seed(&mut self, slot: usize, seed: &[u8; 32]) -> Result<(), VkError> {
        if slot >= self.signatures.len() {
            return Err(VkError::Malformed(format!(
                "signature slot {slot} out of range for {} slots",
                self.signatures.len()
            )));
        }
        let preimage = self.signing_preimage()?;
        let signing_key = SigningKey::from_bytes(seed);
        self.signatures[slot] = Some(signing_key.sign(&preimage).to_bytes());
        Ok(())
    }
}

/// Validate RFC-0859 §5.6.1's STWO verification-key struct (RFC-0854p-b §6).
///
/// Fields 1–3 in order with no trailing bytes: `version == 0x0001`,
/// `trace_variant` in `{0, 1, 2}`, and a `DVEC` program count in
/// `1..=MAX_STWO_PROGRAM_WORDS` with total length `20 + 32 * count` bytes.
pub fn is_valid_stwo_verification_key(bytes: &[u8]) -> bool {
    let read_u32 = |offset: usize| -> Option<u32> {
        let slice = bytes.get(offset..offset + 4)?;
        Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    };
    let read_u16 = |offset: usize| -> Option<u16> {
        let slice = bytes.get(offset..offset + 2)?;
        Some(u16::from_be_bytes([slice[0], slice[1]]))
    };
    // Field 1: id 1, version u16 == 0x0001.
    if read_u32(0) != Some(1) || read_u16(4) != Some(0x0001) {
        return false;
    }
    // Field 2: id 2, trace_variant u16 in {0, 1, 2}.
    if read_u32(6) != Some(2) || !matches!(read_u16(10), Some(0..=2)) {
        return false;
    }
    // Field 3: id 3, program DVEC count u32 in 1..=MAX_STWO_PROGRAM_WORDS.
    if read_u32(12) != Some(3) {
        return false;
    }
    let Some(count) = read_u32(16).map(|c| c as usize) else {
        return false;
    };
    if count == 0 || count > MAX_STWO_PROGRAM_WORDS {
        return false;
    }
    let expected_len = 20usize.saturating_add(32usize.saturating_mul(count));
    bytes.len() == expected_len
}

fn validate_records_order(records: &[VkRecord]) -> Result<(), VkError> {
    for pair in records.windows(2) {
        let a = (pair[0].proof_system_id, pair[0].vk_version);
        let b = (pair[1].proof_system_id, pair[1].vk_version);
        if a == b {
            return Err(VkError::DuplicateRecord {
                proof_system_id: a.0,
                vk_version: a.1,
            });
        }
        if a > b {
            return Err(VkError::Malformed(format!(
                "records not sorted: ({:#06x}, {}) before ({:#06x}, {})",
                a.0, a.1, b.0, b.1
            )));
        }
    }
    Ok(())
}

fn validate_records_non_overlap(records: &[VkRecord]) -> Result<(), VkError> {
    let mut by_system: BTreeMap<u16, Vec<&VkRecord>> = BTreeMap::new();
    for record in records {
        by_system
            .entry(record.proof_system_id)
            .or_default()
            .push(record);
    }
    for (proof_system_id, system_records) in by_system {
        for i in 0..system_records.len() {
            for j in (i + 1)..system_records.len() {
                if intervals_overlap(system_records[i], system_records[j]) {
                    return Err(VkError::EntryOverlap { proof_system_id });
                }
            }
        }
    }
    Ok(())
}

/// A decoded manifest of either supported format (RFC-0854p-b §5).
enum ParsedManifest {
    V1(VkManifest),
    V2(VkThresholdManifest),
}

impl ParsedManifest {
    fn parse(manifest_bytes: &[u8]) -> Result<Self, VkError> {
        if manifest_bytes.len() > MAX_VK_MANIFEST_LEN {
            return Err(VkError::Malformed(format!(
                "manifest length {} exceeds {}",
                manifest_bytes.len(),
                MAX_VK_MANIFEST_LEN
            )));
        }
        // Peek field 1's version before dispatching to the format decoder.
        if manifest_bytes.len() < 6 {
            return Err(VkError::Malformed("truncated manifest".into()));
        }
        let field_id = u32::from_be_bytes([
            manifest_bytes[0],
            manifest_bytes[1],
            manifest_bytes[2],
            manifest_bytes[3],
        ]);
        if field_id != 1 {
            return Err(VkError::Malformed(format!(
                "DCS field {field_id} where 1 was expected"
            )));
        }
        let version = u16::from_be_bytes([manifest_bytes[4], manifest_bytes[5]]);
        match version {
            0x0001 => Ok(Self::V1(VkManifest::from_canonical_dcs_bytes(
                manifest_bytes,
            )?)),
            VK_THRESHOLD_MANIFEST_VERSION => Ok(Self::V2(
                VkThresholdManifest::from_canonical_dcs_bytes(manifest_bytes)?,
            )),
            other => Err(VkError::Malformed(format!(
                "manifest version {other:#06x} is not 0x0001 or 0x0002"
            ))),
        }
    }

    fn version(&self) -> u16 {
        match self {
            Self::V1(m) => m.version,
            Self::V2(m) => m.version,
        }
    }

    fn network_id(&self) -> u32 {
        match self {
            Self::V1(m) => m.network_id,
            Self::V2(m) => m.network_id,
        }
    }

    fn mission_id(&self) -> [u8; 32] {
        match self {
            Self::V1(m) => m.mission_id,
            Self::V2(m) => m.mission_id,
        }
    }

    fn epoch(&self) -> u64 {
        match self {
            Self::V1(m) => m.epoch,
            Self::V2(m) => m.epoch,
        }
    }

    fn records(&self) -> &[VkRecord] {
        match self {
            Self::V1(m) => &m.records,
            Self::V2(m) => &m.records,
        }
    }

    fn vk_root(&self) -> [u8; 32] {
        match self {
            Self::V1(m) => m.vk_root,
            Self::V2(m) => m.vk_root,
        }
    }

    fn previous_vk_root(&self) -> Option<[u8; 32]> {
        match self {
            Self::V1(m) => m.previous_vk_root,
            Self::V2(m) => m.previous_vk_root,
        }
    }

    fn compute_vk_root(&self) -> Result<[u8; 32], VkError> {
        match self {
            Self::V1(m) => m.compute_vk_root(),
            Self::V2(m) => m.compute_vk_root(),
        }
    }

    fn validate_canonical_order(&self) -> Result<(), VkError> {
        validate_records_order(self.records())
    }

    fn validate_non_overlap(&self) -> Result<(), VkError> {
        validate_records_non_overlap(self.records())
    }
}

/// Derive the VK signing seed from the mission root key (RFC-0854p-a §5).
///
/// `HKDF-BLAKE3(salt = "cipherocto/dps/vk/sign/v1", ikm = mission_root_key,
/// info = mission_id, length = 32)` in RFC-0853 §1.1's named-argument order.
pub fn vk_signing_seed(mission_root_key: &[u8], mission_id: &[u8; 32]) -> [u8; 32] {
    let mut seed = [0u8; 32];
    cipherocto_hkdf_blake3::hkdf_blake3(VK_SIGNING_SALT, mission_root_key, mission_id, &mut seed)
        .expect("a 32-byte HKDF-BLAKE3 output is within MAX_OUTPUT_LEN");
    seed
}

/// Derive the Ed25519 public key for a VK signing seed (RFC-0854p-a §5).
pub fn vk_signing_public_key(vk_signing_seed: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(vk_signing_seed)
        .verifying_key()
        .to_bytes()
}

/// Domain-separated RFC 6962 Merkle root over canonical record bytes (§4).
///
/// An empty leaf list yields 32 zero bytes; a manifest requires at least one
/// record, so a manifest `vk_root` is never zero.
pub fn compute_vk_root(record_bytes: &[Vec<u8>]) -> [u8; 32] {
    if record_bytes.is_empty() {
        return [0u8; 32];
    }
    mth(record_bytes)
}

fn mth(leaves: &[Vec<u8>]) -> [u8; 32] {
    if leaves.len() == 1 {
        return leaf_hash(&leaves[0]);
    }
    let k = largest_pow2_less_than(leaves.len());
    let left = mth(&leaves[..k]);
    let right = mth(&leaves[k..]);
    internal_hash(&left, &right)
}

fn leaf_hash(record_bytes: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x00]);
    hasher.update(VK_LEAF_DOMAIN);
    hasher.update(record_bytes);
    *hasher.finalize().as_bytes()
}

fn internal_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x01]);
    hasher.update(left);
    hasher.update(right);
    *hasher.finalize().as_bytes()
}

/// Largest power of two strictly less than `n` (`n >= 2`).
fn largest_pow2_less_than(n: usize) -> usize {
    n.next_power_of_two() / 2
}

/// Merkle inclusion proof for one `VkRecord` (RFC-0854p-a §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkInclusionProof {
    /// Index of the record in the manifest's canonical order
    pub record_index: u32,
    /// Sibling hashes from the leaf's parent up to the root; at most 32
    pub siblings: Vec<[u8; 32]>,
}

impl VkInclusionProof {
    /// Verify the proof for `record_bytes` against `vk_root` with
    /// `record_count` records (RFC-0854p-a §4).
    ///
    /// The descent path is computed top-down from `(record_index,
    /// record_count)` and the bottom-up sibling list is folded in the reverse
    /// of the descent order. A root mismatch is `CommitmentMismatch`.
    pub fn verify(
        &self,
        record_bytes: &[u8],
        record_count: usize,
        root: &[u8; 32],
    ) -> Result<(), VkError> {
        let index = self.record_index as usize;
        if index >= record_count || self.siblings.len() > 32 {
            return Err(VkError::Malformed(
                "inclusion proof index or sibling count out of range".into(),
            ));
        }
        let mut lo = 0usize;
        let mut hi = record_count;
        let mut directions = Vec::new();
        while hi - lo > 1 {
            let k = largest_pow2_less_than(hi - lo);
            if index < lo + k {
                directions.push(false); // Left
                hi = lo + k;
            } else {
                directions.push(true); // Right
                lo += k;
            }
        }
        if self.siblings.len() != directions.len() {
            return Err(VkError::Malformed(format!(
                "inclusion proof has {} siblings, expected {}",
                self.siblings.len(),
                directions.len()
            )));
        }
        let mut acc = leaf_hash(record_bytes);
        let depth = directions.len();
        for (j, sibling) in self.siblings.iter().enumerate() {
            if directions[depth - 1 - j] {
                acc = internal_hash(sibling, &acc);
            } else {
                acc = internal_hash(&acc, sibling);
            }
        }
        if acc != *root {
            return Err(VkError::CommitmentMismatch {
                expected: *root,
                actual: acc,
            });
        }
        Ok(())
    }
}

/// Caller-held record of the last accepted manifest (RFC-0854p-a §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedVkManifest {
    pub vk_root: [u8; 32],
    pub epoch: u64,
}

/// Successful resolution output (RFC-0854p-a §8).
#[derive(Debug, Clone)]
pub struct ResolvedVk {
    pub registry: VerifierRegistry,
    /// The value the caller stores as `last_accepted`.
    pub accepted: AcceptedVkManifest,
}

/// Metadata of a manifest that passes RFC-0854p-a §8 steps 1–6 (an
/// individually valid candidate, before the step-7 chain check).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndividuallyValidManifest {
    pub version: u16,
    pub vk_root: [u8; 32],
    pub epoch: u64,
    pub previous_vk_root: Option<[u8; 32]>,
}

/// Validate a manifest through RFC-0854p-a §8 steps 1–6 under `authority`
/// without applying the step-7 chain check or building a registry.
///
/// Used by RFC-0854p-b §3's chain-fetch candidate classification, where a
/// predecessor is individually valid but does not chain onto `last_accepted`.
pub fn validate_vk_manifest_individually(
    manifest_bytes: &[u8],
    network_id: u32,
    mission_id: &[u8; 32],
    authority: &ProvisionedVkAuthority,
) -> Result<IndividuallyValidManifest, VkError> {
    let manifest =
        validate_manifest_through_step_6(manifest_bytes, network_id, mission_id, authority)?;
    Ok(IndividuallyValidManifest {
        version: manifest.version(),
        vk_root: manifest.vk_root(),
        epoch: manifest.epoch(),
        previous_vk_root: manifest.previous_vk_root(),
    })
}

/// RFC-0854p-a §8 steps 1–6, shared by [`resolve_vk_manifest`] and
/// [`validate_vk_manifest_individually`].
fn validate_manifest_through_step_6(
    manifest_bytes: &[u8],
    network_id: u32,
    mission_id: &[u8; 32],
    authority: &ProvisionedVkAuthority,
) -> Result<ParsedManifest, VkError> {
    // 1. Decode the manifest DCS struct (format 0x0001 or 0x0002).
    let manifest = ParsedManifest::parse(manifest_bytes)?;

    // 2. Mission context binding.
    if manifest.network_id() != network_id || manifest.mission_id() != *mission_id {
        return Err(VkError::Malformed(
            "manifest network_id or mission_id differs from the mission context".into(),
        ));
    }

    // 3. Authority-kind format check and signature verification.
    let manifest_version = manifest.version();
    if authority.is_single_key() {
        if manifest_version != 0x0001 {
            return Err(VkError::VersionContextMismatch { manifest_version });
        }
    } else if manifest_version != VK_THRESHOLD_MANIFEST_VERSION {
        return Err(VkError::VersionContextMismatch { manifest_version });
    }
    match &manifest {
        ParsedManifest::V1(v1) => {
            let key = authority
                .signing_keys
                .first()
                .ok_or(VkError::InvalidSignature)?;
            v1.verify_signature(key)?;
        }
        ParsedManifest::V2(v2) => {
            if v2.signatures.len() != authority.signing_keys.len() {
                return Err(VkError::SignerCountMismatch {
                    expected: authority.signing_keys.len(),
                    actual: v2.signatures.len(),
                });
            }
            let preimage = v2.signing_preimage()?;
            let mut valid = 0usize;
            for (slot, signature) in v2.signatures.iter().enumerate() {
                let Some(signature_bytes) = signature else {
                    continue;
                };
                let verifying_key = VerifyingKey::from_bytes(&authority.signing_keys[slot])
                    .map_err(|_| VkError::InvalidSignature)?;
                let signature = Signature::from_bytes(signature_bytes);
                verifying_key
                    .verify_strict(&preimage, &signature)
                    .map_err(|_| VkError::InvalidSignature)?;
                valid += 1;
            }
            if valid < authority.threshold as usize {
                return Err(VkError::InsufficientSignatures {
                    valid,
                    threshold: authority.threshold as usize,
                });
            }
        }
    }

    // 4. Recompute vk_root from the records.
    let computed_root = manifest.compute_vk_root()?;
    if computed_root != manifest.vk_root() {
        return Err(VkError::CommitmentMismatch {
            expected: computed_root,
            actual: manifest.vk_root(),
        });
    }

    // 5. Canonical record order and uniqueness.
    manifest.validate_canonical_order()?;

    // 6. Per-system invariants: no overlap (§6); record validity and revocation
    //    bounds were enforced per record in step 1; STWO structural validation
    //    runs over every STWO record in canonical order (RFC-0854p-b §6).
    manifest.validate_non_overlap()?;
    for record in manifest.records() {
        if record.proof_system_id == ProofSystemId::STWO.as_u16()
            && !is_valid_stwo_verification_key(&record.verification_key)
        {
            return Err(VkError::InvalidStwoVerificationKey {
                vk_version: record.vk_version,
            });
        }
    }

    Ok(manifest)
}

/// Resolve a VK manifest into a verifier registry in the RFC-0854p-a §8 order
/// extended by RFC-0854p-b §5 (threshold formats) and §6 (STWO admission).
///
/// Steps 1–7 are refusals and stop before a registry is built; a failure never
/// mutates the caller's state. Step 8 classifies each record at
/// `current_epoch` and omits non-Active records. Step 9 builds one
/// [`VerifierEntry`] per active `proof_system_id` with `backend = None` (the
/// caller sets the backend per RFC-0859 §5.6).
#[allow(clippy::too_many_arguments)]
pub fn resolve_vk_manifest(
    manifest_bytes: &[u8],
    network_id: u32,
    mission_id: &[u8; 32],
    authority: &ProvisionedVkAuthority,
    current_epoch: u64,
    last_accepted: Option<AcceptedVkManifest>,
) -> Result<ResolvedVk, VkError> {
    let manifest =
        validate_manifest_through_step_6(manifest_bytes, network_id, mission_id, authority)?;

    // 7. Chain check against the last accepted manifest.
    let manifest_epoch = manifest.epoch();
    match last_accepted {
        None => {
            if let Some(actual) = manifest.previous_vk_root() {
                return Err(VkError::PreviousRootMismatch {
                    expected: [0u8; 32],
                    actual,
                });
            }
        }
        Some(previous) => {
            if manifest.previous_vk_root() != Some(previous.vk_root) {
                return Err(VkError::PreviousRootMismatch {
                    expected: previous.vk_root,
                    actual: manifest.previous_vk_root().unwrap_or([0u8; 32]),
                });
            }
            if manifest_epoch <= previous.epoch {
                return Err(VkError::NonMonotonicEpoch {
                    expected_greater_than: previous.epoch,
                    actual: manifest_epoch,
                });
            }
        }
    }

    // 8–9. Select Active records at current_epoch and build the registry.
    let mut registry = VerifierRegistry::new();
    for record in manifest.records() {
        if record.state_at(current_epoch) != VkRecordState::Active {
            continue;
        }
        let proof_system = ProofSystemId::from_u16(record.proof_system_id)
            .ok_or(VkError::UnknownProofSystem(record.proof_system_id))?;
        let expires_at = if record.status == 0x01 {
            record.valid_until_epoch.or(record.revoked_at_epoch)
        } else {
            record.valid_until_epoch
        };
        registry.register(VerifierEntry {
            proof_system,
            verification_key: record.verification_key.clone(),
            registered_at: manifest_epoch,
            expires_at,
            backend: None,
        });
    }

    Ok(ResolvedVk {
        registry,
        accepted: AcceptedVkManifest {
            vk_root: manifest.vk_root(),
            epoch: manifest_epoch,
        },
    })
}

/// Whether two records' `[valid_from, valid_until)` intervals overlap.
fn intervals_overlap(a: &VkRecord, b: &VkRecord) -> bool {
    let a_before_b = match a.valid_until_epoch {
        Some(end) => end <= b.valid_from_epoch,
        None => false,
    };
    let b_before_a = match b.valid_until_epoch {
        Some(end) => end <= a.valid_from_epoch,
        None => false,
    };
    !(a_before_b || b_before_a)
}

fn write_field(out: &mut Vec<u8>, field_id: u32, payload: &[u8]) {
    out.extend_from_slice(&field_id.to_be_bytes());
    out.extend_from_slice(payload);
}

fn write_option_u64(out: &mut Vec<u8>, value: Option<u64>) {
    match value {
        Some(v) => {
            out.push(0x01);
            out.extend_from_slice(&v.to_be_bytes());
        }
        None => out.push(0x00),
    }
}

/// Cursor over a canonical VK DCS record.
struct VkCursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> VkCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], VkError> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or_else(|| VkError::Malformed("DCS offset overflow".into()))?;
        if end > self.data.len() {
            return Err(VkError::Malformed("truncated VK DCS record".into()));
        }
        let out = &self.data[self.offset..end];
        self.offset = end;
        Ok(out)
    }

    fn field_id(&mut self, expected: u32) -> Result<(), VkError> {
        let bytes = self.take(4)?;
        let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != expected {
            return Err(VkError::Malformed(format!(
                "DCS field {id} where {expected} was expected"
            )));
        }
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, VkError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, VkError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, VkError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, VkError> {
        let bytes = self.take(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn array32(&mut self) -> Result<[u8; 32], VkError> {
        let bytes = self.take(32)?;
        let mut out = [0u8; 32];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    fn array64(&mut self) -> Result<[u8; 64], VkError> {
        let bytes = self.take(64)?;
        let mut out = [0u8; 64];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    fn option_u64(&mut self) -> Result<Option<u64>, VkError> {
        match self.u8()? {
            0x00 => Ok(None),
            0x01 => Ok(Some(self.u64()?)),
            other => Err(VkError::Malformed(format!(
                "invalid option tag {other:#04x}"
            ))),
        }
    }

    fn finish(&self) -> Result<(), VkError> {
        if self.offset != self.data.len() {
            return Err(VkError::Malformed("trailing VK DCS bytes".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn vector_records() -> Vec<VkRecord> {
        vec![
            VkRecord {
                proof_system_id: 0x0001,
                vk_version: 1,
                verification_key: vec![0xAA, 0xBB, 0xCC],
                status: 0x00,
                valid_from_epoch: 0,
                valid_until_epoch: Some(100),
                revoked_at_epoch: None,
            },
            VkRecord {
                proof_system_id: 0x0002,
                vk_version: 1,
                verification_key: vec![0xDD, 0xEE],
                status: 0x00,
                valid_from_epoch: 0,
                valid_until_epoch: None,
                revoked_at_epoch: None,
            },
        ]
    }

    fn vector_manifest() -> VkManifest {
        let records = vector_records();
        let mut manifest = VkManifest {
            version: 0x0001,
            network_id: 1,
            mission_id: [0x11; 32],
            epoch: 7,
            records,
            vk_root: [0u8; 32],
            previous_vk_root: None,
            signature: [0x99; 64],
        };
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        manifest
    }

    #[test]
    fn record_vector_bytes_and_bounds() {
        let records = vector_records();
        let r1 = records[0].to_canonical_dcs_bytes().unwrap();
        let r2 = records[1].to_canonical_dcs_bytes().unwrap();
        assert_eq!(r1.len(), 60);
        assert_eq!(
            hex_string(&r1),
            "00000001000100000002000000010000000300000003aabbcc0000000400000000050000000000000000000000060100000000000000640000000700"
        );
        assert_eq!(r2.len(), 51);
        assert_eq!(
            hex_string(&r2),
            "00000001000200000002000000010000000300000002ddee000000040000000005000000000000000000000006000000000700"
        );
        assert_eq!(VkRecord::from_canonical_dcs_bytes(&r1).unwrap(), records[0]);
        assert_eq!(VkRecord::from_canonical_dcs_bytes(&r2).unwrap(), records[1]);
    }

    #[test]
    fn manifest_vector_root_preimage_and_lengths() {
        let manifest = vector_manifest();
        assert_eq!(
            hex_string(&manifest.vk_root),
            "5fa7b99c0e81096ed19d414f778591219770350c3d18bd888b6c406e09fe199e"
        );
        let unsigned = manifest.encode_unsigned().unwrap();
        assert_eq!(unsigned.len(), 222);
        assert_eq!(
            hex_string(blake3::hash(&unsigned).as_bytes()),
            "6da6c65f970207ee6d45521717486da69a879ced78f4bafc5269b0acec7543b5"
        );
        let preimage = manifest.signing_preimage().unwrap();
        assert_eq!(preimage.len(), 247);
        assert_eq!(preimage.len() - unsigned.len(), 25);
        assert_eq!(
            hex_string(blake3::hash(&preimage).as_bytes()),
            "04a78c8bb28e403c7650583530b64f4291cd22eb706ce188a9259b32aa5c2c03"
        );
        let signed = manifest.to_canonical_dcs_bytes().unwrap();
        assert_eq!(signed.len(), 290);
        assert_eq!(
            hex_string(blake3::hash(&signed).as_bytes()),
            "da0dccb1d1d420fb35dd6cf1304f9558cfe7db2702b7a66771fc60ee5be0d634"
        );
        assert_eq!(
            VkManifest::from_canonical_dcs_bytes(&signed).unwrap(),
            manifest
        );
    }

    #[test]
    fn inclusion_proof_n2_and_n3_vectors() {
        let records = vector_records();
        let manifest = vector_manifest();
        let r1 = records[0].to_canonical_dcs_bytes().unwrap();
        let r2 = records[1].to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            hex_string(&leaf_hash(&r1)),
            "c217150d62fbbdbfd3288ac52c7e3982a8999e062bf818580c13e063a095d1a5"
        );
        assert_eq!(
            hex_string(&leaf_hash(&r2)),
            "e6ad4d3dac2daf6bcffed9a943e60dbf03b2707c436b9f58705aa0d845be1f2e"
        );
        let proof = VkInclusionProof {
            record_index: 1,
            siblings: vec![leaf_hash(&r1)],
        };
        assert!(proof.verify(&r2, 2, &manifest.vk_root).is_ok());
        // Wrong record fails with CommitmentMismatch.
        assert!(matches!(
            proof.verify(&r1, 2, &manifest.vk_root),
            Err(VkError::CommitmentMismatch { .. })
        ));

        // n = 3 non-leftmost check vector.
        let r3 = VkRecord {
            proof_system_id: 0x0003,
            vk_version: 2,
            verification_key: vec![0x01],
            status: 0x00,
            valid_from_epoch: 0,
            valid_until_epoch: None,
            revoked_at_epoch: None,
        };
        let r3_bytes = r3.to_canonical_dcs_bytes().unwrap();
        assert_eq!(r3_bytes.len(), 50);
        assert_eq!(
            hex_string(&r3_bytes),
            "0000000100030000000200000002000000030000000101000000040000000005000000000000000000000006000000000700"
        );
        let l3 = leaf_hash(&r3_bytes);
        assert_eq!(
            hex_string(&l3),
            "408345fb8001ed83521bfc0eae4ed9da45881f4259bf9afad24cfa7773def98a"
        );
        let leaves = vec![r1.clone(), r2.clone(), r3_bytes.clone()];
        let root = compute_vk_root(&leaves);
        assert_eq!(
            hex_string(&root),
            "19ba337aa749000c45d655bfaec609ea09c92ab3e6a0cd12a16665a193855a98"
        );
        let proof = VkInclusionProof {
            record_index: 1,
            siblings: vec![leaf_hash(&r1), l3],
        };
        assert!(proof.verify(&r2, 3, &root).is_ok());
        // A missing sibling is Malformed, not a tautology.
        assert!(matches!(
            VkInclusionProof {
                record_index: 1,
                siblings: vec![leaf_hash(&r1)],
            }
            .verify(&r2, 3, &root),
            Err(VkError::Malformed(_))
        ));
        // An out-of-range index is Malformed.
        assert!(matches!(
            VkInclusionProof {
                record_index: 3,
                siblings: vec![],
            }
            .verify(&r2, 3, &root),
            Err(VkError::Malformed(_))
        ));
        // vk_root is never zero for a non-empty record list.
        assert_ne!(root, [0u8; 32]);
    }

    #[test]
    fn record_refusals() {
        let base = vector_records()[0].clone();

        let mut r = base.clone();
        r.proof_system_id = 0x0099;
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::UnknownProofSystem(0x0099))
        ));

        let mut r = base.clone();
        r.vk_version = 0;
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));

        let mut r = base.clone();
        r.verification_key = vec![];
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));

        let mut r = base.clone();
        r.verification_key = vec![0u8; MAX_VERIFICATION_KEY_SIZE + 1];
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::VerificationKeyTooLarge { limit, .. }) if limit == MAX_VERIFICATION_KEY_SIZE
        ));

        let mut r = base.clone();
        r.status = 0x02;
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));

        let mut r = base.clone();
        r.valid_until_epoch = Some(0);
        r.valid_from_epoch = 0;
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::InvalidValidityRange { .. })
        ));

        let mut r = base.clone();
        r.revoked_at_epoch = Some(5);
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));

        let mut r = base.clone();
        r.status = 0x01;
        r.revoked_at_epoch = Some(50);
        r.valid_until_epoch = Some(100);
        assert!(matches!(
            r.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));
        r.valid_until_epoch = Some(5);
        assert!(r.to_canonical_dcs_bytes().is_ok());
    }

    #[test]
    fn decoder_refusals() {
        let bytes = vector_records()[0].to_canonical_dcs_bytes().unwrap();

        // Trailing byte.
        let mut trailing = bytes.clone();
        trailing.push(0x00);
        assert!(matches!(
            VkRecord::from_canonical_dcs_bytes(&trailing),
            Err(VkError::Malformed(_))
        ));

        // Out-of-order field id: swap field 1 id to 2.
        let mut wrong_id = bytes.clone();
        wrong_id[3] = 2;
        assert!(matches!(
            VkRecord::from_canonical_dcs_bytes(&wrong_id),
            Err(VkError::Malformed(_))
        ));

        // Truncated record.
        assert!(matches!(
            VkRecord::from_canonical_dcs_bytes(&bytes[..bytes.len() - 1]),
            Err(VkError::Malformed(_))
        ));

        // Declared key length above the bound refuses without allocating.
        let mut oversized = bytes.clone();
        // Field 3's length is at offset 18..22.
        oversized[18..22].copy_from_slice(&((MAX_VERIFICATION_KEY_SIZE as u32) + 1).to_be_bytes());
        assert!(matches!(
            VkRecord::from_canonical_dcs_bytes(&oversized),
            Err(VkError::VerificationKeyTooLarge { .. })
        ));

        // Bad option tag on field 6 (fields 1-5 take 42 bytes, then the
        // 4-byte field id; the option tag sits at offset 46).
        let mut bad_tag = bytes.clone();
        bad_tag[46] = 0x02;
        assert!(matches!(
            VkRecord::from_canonical_dcs_bytes(&bad_tag),
            Err(VkError::Malformed(_))
        ));
    }

    #[test]
    fn manifest_decoder_refusals() {
        let manifest = vector_manifest();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        // Too many records is refused before allocating.
        let mut too_many = bytes.clone();
        // Field 5's count is located after fields 1-4 and the field-5 id.
        // Locate field id 5 by scanning the fixed prefix.
        let prefix = 4 + 2 + 4 + 4 + 4 + 32 + 4 + 8 + 4; // 66
        too_many[prefix..prefix + 4].copy_from_slice(&((MAX_VK_RECORDS as u32) + 1).to_be_bytes());
        assert!(matches!(
            VkManifest::from_canonical_dcs_bytes(&too_many),
            Err(VkError::TooManyRecords { limit, .. }) if limit == MAX_VK_RECORDS
        ));

        // Zero records is Malformed.
        let mut zero = bytes.clone();
        zero[prefix..prefix + 4].copy_from_slice(&0u32.to_be_bytes());
        assert!(matches!(
            VkManifest::from_canonical_dcs_bytes(&zero),
            Err(VkError::Malformed(_))
        ));

        // Version must be 0x0001.
        let mut version = bytes.clone();
        version[4..6].copy_from_slice(&2u16.to_be_bytes());
        assert!(matches!(
            VkManifest::from_canonical_dcs_bytes(&version),
            Err(VkError::Malformed(_))
        ));

        // Trailing byte.
        let mut trailing = bytes.clone();
        trailing.push(0x00);
        assert!(matches!(
            VkManifest::from_canonical_dcs_bytes(&trailing),
            Err(VkError::Malformed(_))
        ));

        // Input longer than the manifest bound is refused before parsing.
        let oversized = vec![0u8; MAX_VK_MANIFEST_LEN + 1];
        assert!(matches!(
            VkManifest::from_canonical_dcs_bytes(&oversized),
            Err(VkError::Malformed(_))
        ));
    }

    #[test]
    fn order_duplicate_and_overlap_invariants() {
        let mut manifest = vector_manifest();
        manifest.records.reverse();
        assert!(matches!(
            manifest.validate_canonical_order(),
            Err(VkError::Malformed(_))
        ));
        assert!(matches!(
            manifest.to_canonical_dcs_bytes(),
            Err(VkError::Malformed(_))
        ));

        let mut manifest = vector_manifest();
        manifest.records[1] = VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            ..manifest.records[0].clone()
        };
        assert!(matches!(
            manifest.validate_canonical_order(),
            Err(VkError::DuplicateRecord {
                proof_system_id: 0x0001,
                vk_version: 1
            })
        ));

        // Overlap: [0, 100) and [99, 200) for STWO.
        let mut manifest = vector_manifest();
        manifest.records = vec![
            VkRecord {
                proof_system_id: 0x0001,
                vk_version: 1,
                verification_key: conformant_stwo_key(),
                status: 0x00,
                valid_from_epoch: 0,
                valid_until_epoch: Some(100),
                revoked_at_epoch: None,
            },
            VkRecord {
                proof_system_id: 0x0001,
                vk_version: 2,
                verification_key: conformant_stwo_key(),
                status: 0x00,
                valid_from_epoch: 99,
                valid_until_epoch: Some(200),
                revoked_at_epoch: None,
            },
        ];
        assert!(matches!(
            manifest.validate_non_overlap(),
            Err(VkError::EntryOverlap {
                proof_system_id: 0x0001
            })
        ));

        // Non-overlapping partition [0, 100) and [100, 200) is allowed.
        manifest.records[1].valid_from_epoch = 100;
        assert!(manifest.validate_non_overlap().is_ok());
    }

    #[test]
    fn state_at_precedence_and_boundaries() {
        let active = VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            verification_key: conformant_stwo_key(),
            status: 0x00,
            valid_from_epoch: 10,
            valid_until_epoch: None,
            revoked_at_epoch: None,
        };
        assert_eq!(active.state_at(9), VkRecordState::NotYetActive);
        assert_eq!(active.state_at(10), VkRecordState::Active);

        let expiring = VkRecord {
            valid_until_epoch: Some(20),
            ..active.clone()
        };
        assert_eq!(expiring.state_at(19), VkRecordState::Active);
        assert_eq!(expiring.state_at(20), VkRecordState::Expired);

        let revoked = VkRecord {
            status: 0x01,
            revoked_at_epoch: Some(15),
            ..active.clone()
        };
        assert_eq!(revoked.state_at(14), VkRecordState::Active);
        assert_eq!(revoked.state_at(15), VkRecordState::Revoked);

        // Revoked at valid_from_epoch: NotYetActive before, Revoked from then.
        let revoked_at_start = VkRecord {
            status: 0x01,
            revoked_at_epoch: Some(10),
            ..active.clone()
        };
        assert_eq!(revoked_at_start.state_at(9), VkRecordState::NotYetActive);
        assert_eq!(revoked_at_start.state_at(10), VkRecordState::Revoked);

        // An unvalidated record with status 0x01 and revoked_at None does not panic.
        let unvalidated = VkRecord {
            status: 0x01,
            revoked_at_epoch: None,
            ..active
        };
        assert_eq!(unvalidated.state_at(50), VkRecordState::Active);
    }

    fn signed_vector_manifest() -> (VkManifest, [u8; 32], [u8; 32]) {
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let public = vk_signing_public_key(&seed);
        let mut manifest = vector_manifest();
        manifest.sign_with_seed(&seed).unwrap();
        (manifest, public, seed)
    }

    fn conformant_stwo_key() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        for limb in 0u32..8 {
            out.extend_from_slice(&limb.to_be_bytes());
        }
        out
    }

    fn resolvable_manifest() -> VkManifest {
        let mut manifest = vector_manifest();
        manifest.records[0].verification_key = conformant_stwo_key();
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        manifest
    }

    fn signed_resolvable_manifest() -> (VkManifest, [u8; 32], [u8; 32]) {
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let public = vk_signing_public_key(&seed);
        let mut manifest = resolvable_manifest();
        manifest.sign_with_seed(&seed).unwrap();
        (manifest, public, seed)
    }

    #[test]
    fn signing_seed_preimage_sizes_and_bad_signature() {
        let (manifest, public, seed) = signed_vector_manifest();
        assert_eq!(
            vk_signing_public_key(&seed),
            public,
            "public key derivation is deterministic"
        );
        assert!(manifest
            .signing_preimage()
            .unwrap()
            .starts_with(VK_MANIFEST_SIGNING_DOMAIN));
        assert_eq!(VK_MANIFEST_SIGNING_DOMAIN.len(), 25);
        assert!(manifest.verify_signature(&public).is_ok());

        let mut tampered = manifest.clone();
        tampered.signature[0] ^= 0xFF;
        assert!(matches!(
            tampered.verify_signature(&public),
            Err(VkError::InvalidSignature)
        ));

        let mut tampered = manifest.clone();
        tampered.epoch += 1;
        assert!(matches!(
            tampered.verify_signature(&public),
            Err(VkError::InvalidSignature)
        ));
    }

    #[test]
    fn resolve_success_chain_and_epoch_boundary() {
        let (mut manifest, public, seed) = signed_resolvable_manifest();
        manifest.epoch = 7;
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        // At epoch 0 both records are Active; registry has two entries.
        let resolved = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            0,
            None,
        )
        .unwrap();
        assert_eq!(resolved.accepted.vk_root, manifest.vk_root);
        assert_eq!(resolved.accepted.epoch, 7);
        assert_eq!(resolved.registry.len(), 2);
        let entry = resolved.registry.lookup(0x0001).unwrap();
        assert_eq!(entry.verification_key, conformant_stwo_key());
        assert_eq!(entry.registered_at, 7);
        assert_eq!(entry.expires_at, Some(100));
        assert!(entry.backend.is_none());

        // At epoch 100 record 1 is Expired and omitted.
        let resolved = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            100,
            None,
        )
        .unwrap();
        assert_eq!(resolved.registry.len(), 1);
        assert!(resolved.registry.lookup(0x0001).is_none());
        assert!(resolved.registry.lookup(0x0002).is_some());

        // At epoch 0 nothing is expired, and evict_expired at 100 removes entry 1.
        let mut registry = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            0,
            None,
        )
        .unwrap()
        .registry;
        assert_eq!(registry.evict_expired(100), 1);
        assert!(registry.lookup(0x0001).is_none());

        // Successor chain: previous root must match, epoch strictly greater.
        let mut successor = VkManifest {
            epoch: 8,
            previous_vk_root: Some(manifest.vk_root),
            ..manifest.clone()
        };
        successor.sign_with_seed(&seed).unwrap();
        let successor_bytes = successor.to_canonical_dcs_bytes().unwrap();
        let held = AcceptedVkManifest {
            vk_root: manifest.vk_root,
            epoch: manifest.epoch,
        };
        let resolved = resolve_vk_manifest(
            &successor_bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            0,
            Some(held),
        )
        .unwrap();
        assert_eq!(resolved.accepted.epoch, 8);

        // Same epoch is NonMonotonicEpoch.
        let mut same_epoch = successor.clone();
        same_epoch.epoch = 7;
        same_epoch.sign_with_seed(&seed).unwrap();
        let same_bytes = same_epoch.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &same_bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                Some(held)
            ),
            Err(VkError::NonMonotonicEpoch {
                expected_greater_than: 7,
                actual: 7
            })
        ));

        // Wrong predecessor root is PreviousRootMismatch.
        let mut wrong_parent = successor.clone();
        wrong_parent.previous_vk_root = Some([0xEE; 32]);
        wrong_parent.sign_with_seed(&seed).unwrap();
        let wrong_bytes = wrong_parent.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &wrong_bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                Some(held)
            ),
            Err(VkError::PreviousRootMismatch { .. })
        ));

        // A first manifest carrying a predecessor is PreviousRootMismatch.
        assert!(matches!(
            resolve_vk_manifest(
                &successor_bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::PreviousRootMismatch { .. })
        ));
    }

    #[test]
    fn resolve_refusals_and_context_checks() {
        let (manifest, public, _seed) = signed_vector_manifest();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        // Context mismatch.
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                2,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::Malformed(_))
        ));
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                1,
                &[0x22; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::Malformed(_))
        ));

        // Signature verified with the wrong key.
        let other_public = vk_signing_public_key(&[0x77; 32]);
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(other_public),
                0,
                None
            ),
            Err(VkError::InvalidSignature)
        ));

        // Root mismatch: tamper vk_root and re-sign.
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let mut bad_root = manifest.clone();
        bad_root.vk_root = [0xEE; 32];
        bad_root.sign_with_seed(&seed).unwrap();
        let bad_root_bytes = bad_root.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &bad_root_bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::CommitmentMismatch { .. })
        ));

        // Duplicate record: decode refuses at record validity? A duplicate
        // record is per-record valid, so step 5 catches it.
        let mut dup = manifest.clone();
        dup.records[1] = dup.records[0].clone();
        dup.vk_root = dup.compute_vk_root().unwrap();
        dup.sign_with_seed(&seed).unwrap();
        // The encoder refuses to emit a non-canonical duplicate, and the
        // resolution step-5 order check names the duplicate pair.
        assert!(matches!(
            dup.to_canonical_dcs_bytes(),
            Err(VkError::DuplicateRecord {
                proof_system_id: 0x0001,
                vk_version: 1
            })
        ));
        assert!(matches!(
            dup.validate_canonical_order(),
            Err(VkError::DuplicateRecord { .. })
        ));
    }

    #[test]
    fn failed_resolution_leaves_caller_registry_and_last_accepted_untouched() {
        use crate::dot::pce::proof_type::ProofSystemId;
        use crate::dot::pce::registry::{VerifierEntry, VerifierRegistry};

        let (mut manifest, public, _seed) = signed_resolvable_manifest();
        let held = Some(AcceptedVkManifest {
            vk_root: manifest.vk_root,
            epoch: manifest.epoch,
        });

        let mut caller_registry = VerifierRegistry::new();
        caller_registry.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0xAB; 4],
            registered_at: 3,
            expires_at: Some(9),
            backend: None,
        });

        // Every refusal leaves the caller's registry and held value intact;
        // `resolve_vk_manifest` builds a fresh registry only on success.
        manifest.signature[0] ^= 0xFF;
        let bad_bytes = manifest.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &bad_bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                held
            ),
            Err(VkError::InvalidSignature)
        ));
        assert_eq!(caller_registry.len(), 1);
        let entry = caller_registry
            .lookup(ProofSystemId::STWO.as_u16())
            .unwrap();
        assert_eq!(entry.verification_key, vec![0xAB; 4]);
        assert_eq!(entry.registered_at, 3);
        assert_eq!(entry.expires_at, Some(9));
        assert_eq!(
            held,
            Some(AcceptedVkManifest {
                vk_root: manifest.vk_root,
                epoch: manifest.epoch,
            })
        );

        // A properly chained successor still resolves against the held value.
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let mut successor = manifest.clone();
        successor.epoch = manifest.epoch + 1;
        successor.previous_vk_root = Some(manifest.vk_root);
        successor.sign_with_seed(&seed).unwrap();
        let successor_bytes = successor.to_canonical_dcs_bytes().unwrap();
        let resolved = resolve_vk_manifest(
            &successor_bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            0,
            held,
        )
        .unwrap();
        assert_eq!(successor.epoch, 8);
        assert_eq!(
            resolved.accepted,
            AcceptedVkManifest {
                vk_root: successor.vk_root,
                epoch: successor.epoch,
            }
        );
    }

    #[test]
    fn revocation_vectors() {
        // Revoked at epoch 5; at epoch 4 still Active with expires_at 5, at 5
        // Revoked and omitted.
        let mut manifest = vector_manifest();
        manifest.records = vec![VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            verification_key: conformant_stwo_key(),
            status: 0x01,
            valid_from_epoch: 0,
            valid_until_epoch: None,
            revoked_at_epoch: Some(5),
        }];
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let public = vk_signing_public_key(&seed);
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        let before = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            4,
            None,
        )
        .unwrap();
        let entry = before.registry.lookup(0x0001).unwrap();
        assert_eq!(entry.expires_at, Some(5));

        // evict_expired removes the revoked entry at its first inactive epoch
        // (5) and never installs a successor.
        let mut held_registry = before.registry;
        assert_eq!(held_registry.evict_expired(4), 0);
        assert!(held_registry.lookup(0x0001).is_some());
        assert_eq!(held_registry.evict_expired(5), 1);
        assert!(held_registry.is_empty());

        let at = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            5,
            None,
        )
        .unwrap();
        assert!(at.registry.is_empty());
        assert_eq!(at.accepted.vk_root, manifest.vk_root);
        assert_eq!(at.accepted.epoch, manifest.epoch);

        // Revoked with valid_until earlier than revoked_at: active until the
        // earlier bound, then Expired before the revocation epoch.
        let mut manifest = vector_manifest();
        manifest.records = vec![VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            verification_key: conformant_stwo_key(),
            status: 0x01,
            valid_from_epoch: 0,
            valid_until_epoch: Some(5),
            revoked_at_epoch: Some(10),
        }];
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        let active = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            3,
            None,
        )
        .unwrap();
        assert_eq!(active.registry.lookup(0x0001).unwrap().expires_at, Some(5));
        let expired = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            5,
            None,
        )
        .unwrap();
        assert!(expired.registry.is_empty());

        // Zero Active records still advances accepted.
        assert_eq!(expired.accepted.vk_root, manifest.vk_root);

        // Revoked at valid_from_epoch: NotYetActive before, Revoked from that
        // epoch onward, so it is never Active and never enters the registry.
        let mut manifest = vector_manifest();
        manifest.records = vec![VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            verification_key: conformant_stwo_key(),
            status: 0x01,
            valid_from_epoch: 5,
            valid_until_epoch: None,
            revoked_at_epoch: Some(5),
        }];
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();
        for epoch in [0, 4, 5, 6] {
            let resolved = resolve_vk_manifest(
                &bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                epoch,
                None,
            )
            .unwrap();
            assert!(resolved.registry.is_empty(), "epoch {epoch}");
            assert_eq!(resolved.accepted.vk_root, manifest.vk_root);
        }
    }

    #[test]
    fn rotation_boundary_at_epoch_e() {
        // Outgoing [0, 10) and incoming [10, 20): at 9 outgoing is Active, at
        // 10 only incoming is Active, no overlap at any epoch.
        let mut manifest = vector_manifest();
        manifest.records = vec![
            VkRecord {
                proof_system_id: 0x0001,
                vk_version: 1,
                verification_key: conformant_stwo_key(),
                status: 0x00,
                valid_from_epoch: 0,
                valid_until_epoch: Some(10),
                revoked_at_epoch: None,
            },
            VkRecord {
                proof_system_id: 0x0001,
                vk_version: 2,
                verification_key: conformant_stwo_key(),
                status: 0x00,
                valid_from_epoch: 10,
                valid_until_epoch: Some(20),
                revoked_at_epoch: None,
            },
        ];
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let public = vk_signing_public_key(&seed);
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();

        let before = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            9,
            None,
        )
        .unwrap();
        assert_eq!(
            before.registry.lookup(0x0001).unwrap().verification_key,
            conformant_stwo_key()
        );
        let at = resolve_vk_manifest(
            &bytes,
            1,
            &[0x11; 32],
            &ProvisionedVkAuthority::single_key(public),
            10,
            None,
        )
        .unwrap();
        assert_eq!(
            at.registry.lookup(0x0001).unwrap().verification_key,
            conformant_stwo_key()
        );
        assert_eq!(at.registry.len(), 1);
    }

    #[test]
    fn resolve_rejects_nonconformant_stwo_key() {
        let (manifest, public, _seed) = signed_vector_manifest();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::InvalidStwoVerificationKey { vk_version: 1 })
        ));
    }

    fn threshold_vector_manifest() -> VkThresholdManifest {
        VkThresholdManifest {
            version: VK_THRESHOLD_MANIFEST_VERSION,
            network_id: 1,
            mission_id: [0x11; 32],
            epoch: 7,
            records: vec![
                VkRecord {
                    proof_system_id: 0x0001,
                    vk_version: 1,
                    verification_key: conformant_stwo_key(),
                    status: 0x00,
                    valid_from_epoch: 0,
                    valid_until_epoch: Some(100),
                    revoked_at_epoch: None,
                },
                VkRecord {
                    proof_system_id: 0x0002,
                    vk_version: 1,
                    verification_key: vec![0xDD, 0xEE],
                    status: 0x00,
                    valid_from_epoch: 0,
                    valid_until_epoch: None,
                    revoked_at_epoch: None,
                },
            ],
            vk_root: [0u8; 32],
            previous_vk_root: None,
            signatures: vec![None, None],
        }
    }

    fn threshold_vector_authority() -> ProvisionedVkAuthority {
        let key0 = SigningKey::from_bytes(&[0x99; 32])
            .verifying_key()
            .to_bytes();
        let key1 = SigningKey::from_bytes(&[0x88; 32])
            .verifying_key()
            .to_bytes();
        assert_eq!(
            hex_string(&key0),
            "332ebe8d27cb7323b3a401c1c13b5dd64bccc0e10ecda1c2b5d11a03779a85e5"
        );
        assert_eq!(
            hex_string(&key1),
            "b2491d9502ae28630a2bacb2e0c74510ffcdd328c334ff3e1393e75b2d31e7dc"
        );
        ProvisionedVkAuthority::multi_key(vec![key0, key1], 2)
    }

    #[test]
    fn threshold_manifest_vector_and_resolution() {
        let mut manifest = threshold_vector_manifest();
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        assert_eq!(
            hex_string(&manifest.vk_root),
            "e69fa4a145083a648fcf04c6a31efa975fb9647aafde1e8bd81aa3a3b0b36c28"
        );
        let unsigned = manifest.encode_unsigned().unwrap();
        assert_eq!(unsigned.len(), 271);
        assert_eq!(
            hex_string(blake3::hash(&unsigned).as_bytes()),
            "45ec71bf92db99329cd55e1579b034ced31fb24d32d777857ed076d29f775881"
        );
        manifest.sign_slot_with_seed(0, &[0x99; 32]).unwrap();
        manifest.sign_slot_with_seed(1, &[0x88; 32]).unwrap();
        assert_eq!(
            hex_string(manifest.signatures[0].as_ref().unwrap()),
            "f6e27f7ac9f84fe66097e6af62acd53f10f13a23138b910777b469fd9813c9c2d775c3448e7159ef976ff01182889f5a721a95cd2ed2e6306f2998c751558106"
        );
        assert_eq!(
            hex_string(manifest.signatures[1].as_ref().unwrap()),
            "3bcebb7fa9ee4075e6397f278332ad0b59b9ae32f34bdb6ccfcabc10aa75815d8cb43348daa64fd35263821f0d4b361f0e45a9dcc016b87d4a849e4725037505"
        );
        let preimage = manifest.signing_preimage().unwrap();
        assert_eq!(preimage.len(), 296);
        assert_eq!(VK_MANIFEST_V2_SIGNING_DOMAIN.len(), 25);
        assert_eq!(
            hex_string(blake3::hash(&preimage).as_bytes()),
            "f78395f24b1047d0ac613b9490fdc83b164af38dcf52a925c1d194b09a930848"
        );
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();
        assert_eq!(bytes.len(), 409);
        assert_eq!(
            hex_string(blake3::hash(&bytes).as_bytes()),
            "d8e1453c313534eec0471fbf01f729974f8e37a3ef6a81dc9b8d2a8230088711"
        );
        assert_eq!(
            VkThresholdManifest::from_canonical_dcs_bytes(&bytes).unwrap(),
            manifest
        );

        let authority = threshold_vector_authority();
        let resolved = resolve_vk_manifest(&bytes, 1, &[0x11; 32], &authority, 0, None).unwrap();
        assert_eq!(resolved.accepted.vk_root, manifest.vk_root);
        assert_eq!(resolved.accepted.epoch, 7);
        assert_eq!(resolved.registry.len(), 2);
        assert_eq!(
            resolved.registry.lookup(0x0001).unwrap().verification_key,
            conformant_stwo_key()
        );

        // Format/authority mismatch: v1 manifest under a multi-key authority
        // and v2 manifest under a single-key authority.
        let (v1, public, _seed) = signed_resolvable_manifest();
        let v1_bytes = v1.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(&v1_bytes, 1, &[0x11; 32], &authority, 0, None),
            Err(VkError::VersionContextMismatch {
                manifest_version: 0x0001
            })
        ));
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::VersionContextMismatch {
                manifest_version: 0x0002
            })
        ));

        // Slot count mismatch.
        let mut one_slot = manifest.clone();
        one_slot.signatures.truncate(1);
        let one_slot_bytes = one_slot.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(&one_slot_bytes, 1, &[0x11; 32], &authority, 0, None),
            Err(VkError::SignerCountMismatch {
                expected: 2,
                actual: 1
            })
        ));

        // Insufficient valid slots.
        let mut insufficient = manifest.clone();
        insufficient.signatures[1] = None;
        let insufficient_bytes = insufficient.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(&insufficient_bytes, 1, &[0x11; 32], &authority, 0, None),
            Err(VkError::InsufficientSignatures {
                valid: 1,
                threshold: 2
            })
        ));

        // A slot signed by the other slot's key is InvalidSignature.
        let mut swapped = manifest.clone();
        swapped.signatures.swap(0, 1);
        let swapped_bytes = swapped.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(&swapped_bytes, 1, &[0x11; 32], &authority, 0, None),
            Err(VkError::InvalidSignature)
        ));
    }

    #[test]
    fn stwo_structural_validation_boundaries() {
        let valid = conformant_stwo_key();
        assert_eq!(valid.len(), 52);
        assert!(is_valid_stwo_verification_key(&valid));

        // trace_variant = 3.
        let mut trace = valid.clone();
        trace[10..12].copy_from_slice(&3u16.to_be_bytes());
        assert!(!is_valid_stwo_verification_key(&trace));

        // program count 0.
        let mut zero = valid.clone();
        zero[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert!(!is_valid_stwo_verification_key(&zero));

        // Trailing byte.
        let mut trailing = valid.clone();
        trailing.push(0);
        assert!(!is_valid_stwo_verification_key(&trailing));

        // Count claims 8192 while the length stays in bound: refused by §6.
        let mut claimed = valid.clone();
        claimed[16..20].copy_from_slice(&8192u32.to_be_bytes());
        assert!(!is_valid_stwo_verification_key(&claimed));

        // Full 8192-word encoding is refused earlier by the key-size bound.
        let mut oversized = Vec::with_capacity(262_164);
        oversized.extend_from_slice(&1u32.to_be_bytes());
        oversized.extend_from_slice(&1u16.to_be_bytes());
        oversized.extend_from_slice(&2u32.to_be_bytes());
        oversized.extend_from_slice(&0u16.to_be_bytes());
        oversized.extend_from_slice(&3u32.to_be_bytes());
        oversized.extend_from_slice(&8192u32.to_be_bytes());
        oversized.extend_from_slice(&vec![0u8; 32 * 8192]);
        assert_eq!(oversized.len(), 262_164);
        let record = VkRecord {
            proof_system_id: 0x0001,
            vk_version: 1,
            verification_key: oversized,
            status: 0x00,
            valid_from_epoch: 0,
            valid_until_epoch: None,
            revoked_at_epoch: None,
        };
        assert!(matches!(
            record.validate(),
            Err(VkError::VerificationKeyTooLarge {
                actual: 262_164,
                limit: 262_144
            })
        ));

        // Largest accepted STWO key: 20 + 32 * 8191 = 262_132 bytes.
        let mut largest = Vec::with_capacity(262_132);
        largest.extend_from_slice(&1u32.to_be_bytes());
        largest.extend_from_slice(&1u16.to_be_bytes());
        largest.extend_from_slice(&2u32.to_be_bytes());
        largest.extend_from_slice(&0u16.to_be_bytes());
        largest.extend_from_slice(&3u32.to_be_bytes());
        largest.extend_from_slice(&8191u32.to_be_bytes());
        largest.extend_from_slice(&vec![0u8; 32 * 8191]);
        assert_eq!(largest.len(), 262_132);
        assert!(is_valid_stwo_verification_key(&largest));

        // Resolution refuses a manifest carrying trace_variant = 3 with the
        // record's vk_version.
        let mut manifest = resolvable_manifest();
        manifest.records[0].verification_key = trace;
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        let seed = vk_signing_seed(&[0x42; 32], &[0x11; 32]);
        let public = vk_signing_public_key(&seed);
        manifest.sign_with_seed(&seed).unwrap();
        let bytes = manifest.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            resolve_vk_manifest(
                &bytes,
                1,
                &[0x11; 32],
                &ProvisionedVkAuthority::single_key(public),
                0,
                None
            ),
            Err(VkError::InvalidStwoVerificationKey { vk_version: 1 })
        ));
    }
}
