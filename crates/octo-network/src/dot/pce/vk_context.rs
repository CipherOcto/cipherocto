//! Verification-Key provisioning context (RFC-0854p-b §2).
//!
//! A [`VkSigningContext`] is the creator-signed record that provisions a
//! mission's VK signing authority. Validation consumes the candidate context
//! bytes, the caller's mission context and the held context bytes; no
//! acceptance step consumes `mission_root_key` (the derived-key comparison is
//! advisory only).

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::dot::pce::vk::{vk_signing_public_key, vk_signing_seed};

/// Context format version (RFC-0854p-b §2).
pub const VK_SIGNING_CONTEXT_VERSION: u16 = 0x0001;

/// Maximum signing keys in one context (RFC-0854p-b §2).
pub const MAX_VK_SIGNERS: usize = 16;

/// Largest canonical context: 340 + 32 * MAX_VK_SIGNERS = 852 bytes.
pub const MAX_VK_SIGNING_CONTEXT_LEN: usize = 852;

/// Domain-separation label for the context signing preimage (32 bytes).
pub const VK_SIGNING_CONTEXT_DOMAIN: &[u8] = b"cipherocto/vk/signing-context/v1";

/// Identity-derivation domain label (RFC-0853 identity derivation).
const IDENTITY_DOMAIN: &[u8] = b"ocrypt:identity:v1";

/// Provisioning refusal (RFC-0854p-b §2, §10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VkContextError {
    Malformed(String),
    InvalidContextVersion(u16),
    ContextMissionMismatch,
    InvalidGenesisBinding,
    InvalidContextSignature,
    TooManySigners { actual: usize, limit: usize },
    UnsortedSigners,
    DuplicateSigner,
    InvalidThreshold { threshold: u16, signer_count: usize },
    ContextEpochNotIncreasing { held: u64, actual: u64 },
}

impl std::fmt::Display for VkContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(detail) => write!(f, "malformed VK signing context: {detail}"),
            Self::InvalidContextVersion(v) => {
                write!(f, "invalid VK signing context version {v:#06x}")
            }
            Self::ContextMissionMismatch => {
                write!(f, "VK signing context network_id or mission_id mismatch")
            }
            Self::InvalidGenesisBinding => write!(f, "invalid creator or mission genesis binding"),
            Self::InvalidContextSignature => write!(f, "VK signing context signature is invalid"),
            Self::TooManySigners { actual, limit } => {
                write!(f, "too many signing keys: {actual} (limit: {limit})")
            }
            Self::UnsortedSigners => write!(f, "signing_keys are not strictly ascending"),
            Self::DuplicateSigner => write!(f, "signing_keys contains a duplicate key"),
            Self::InvalidThreshold {
                threshold,
                signer_count,
            } => write!(
                f,
                "invalid threshold {threshold} for {signer_count} signing key(s)"
            ),
            Self::ContextEpochNotIncreasing { held, actual } => write!(
                f,
                "context issued_epoch {actual} does not increase held epoch {held}"
            ),
        }
    }
}

impl std::error::Error for VkContextError {}

/// Provisioning record for a mission's VK signing authority (RFC-0854p-b §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkSigningContext {
    /// Context format version; MUST be 0x0001
    pub version: u16,
    /// Network the mission belongs to
    pub network_id: u32,
    /// Mission identifier: MissionId.mission_hash (RFC-0855 §2.1)
    pub mission_id: [u8; 32],
    /// Ed25519 public key of the mission creator
    pub creator_public_key: [u8; 32],
    /// Identity epoch bound into creator_peer_id
    pub creator_identity_epoch: u64,
    /// RFC-0853 identity derivation of creator_public_key
    pub creator_peer_id: [u8; 32],
    /// Mission creation epoch
    pub creation_epoch: u64,
    /// Mission genesis nonce
    pub genesis_nonce: [u8; 32],
    pub mission_type: u16,
    pub governance_model: u16,
    pub cryptographic_suite: u16,
    pub max_participants: u32,
    pub min_participants: u32,
    pub ttl_epochs: u64,
    pub flags: u64,
    pub retention_policy: u16,
    /// Authorized VK signing public keys, strictly ascending and distinct
    pub signing_keys: Vec<[u8; 32]>,
    /// Minimum valid signatures required from signing_keys
    pub threshold: u16,
    /// Logical epoch at which this context was issued
    pub issued_epoch: u64,
    /// Ed25519 signature by the mission creator over §2's preimage
    pub signature: [u8; 64],
}

impl VkSigningContext {
    /// Canonical DCS encoding of fields 1–19 (the unsigned context, and the
    /// signed context body).
    pub fn encode_unsigned(&self) -> Result<Vec<u8>, VkContextError> {
        let mut out = Vec::new();
        write_field(&mut out, 1, &self.version.to_be_bytes());
        write_field(&mut out, 2, &self.network_id.to_be_bytes());
        write_field(&mut out, 3, &self.mission_id);
        write_field(&mut out, 4, &self.creator_public_key);
        write_field(&mut out, 5, &self.creator_identity_epoch.to_be_bytes());
        write_field(&mut out, 6, &self.creator_peer_id);
        write_field(&mut out, 7, &self.creation_epoch.to_be_bytes());
        write_field(&mut out, 8, &self.genesis_nonce);
        write_field(&mut out, 9, &self.mission_type.to_be_bytes());
        write_field(&mut out, 10, &self.governance_model.to_be_bytes());
        write_field(&mut out, 11, &self.cryptographic_suite.to_be_bytes());
        write_field(&mut out, 12, &self.max_participants.to_be_bytes());
        write_field(&mut out, 13, &self.min_participants.to_be_bytes());
        write_field(&mut out, 14, &self.ttl_epochs.to_be_bytes());
        write_field(&mut out, 15, &self.flags.to_be_bytes());
        write_field(&mut out, 16, &self.retention_policy.to_be_bytes());
        let mut keys = Vec::with_capacity(4 + self.signing_keys.len() * 32);
        keys.extend_from_slice(&(self.signing_keys.len() as u32).to_be_bytes());
        for key in &self.signing_keys {
            keys.extend_from_slice(key);
        }
        write_field(&mut out, 17, &keys);
        write_field(&mut out, 18, &self.threshold.to_be_bytes());
        write_field(&mut out, 19, &self.issued_epoch.to_be_bytes());
        Ok(out)
    }

    /// Canonical DCS encoding of the full context (fields 1–20).
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, VkContextError> {
        if self.version != VK_SIGNING_CONTEXT_VERSION {
            return Err(VkContextError::InvalidContextVersion(self.version));
        }
        if self.signing_keys.len() > MAX_VK_SIGNERS {
            return Err(VkContextError::TooManySigners {
                actual: self.signing_keys.len(),
                limit: MAX_VK_SIGNERS,
            });
        }
        let mut out = self.encode_unsigned()?;
        write_field(&mut out, 20, &self.signature);
        if out.len() > MAX_VK_SIGNING_CONTEXT_LEN {
            return Err(VkContextError::Malformed(format!(
                "context length {} exceeds {}",
                out.len(),
                MAX_VK_SIGNING_CONTEXT_LEN
            )));
        }
        Ok(out)
    }

    /// Decode fields 1–20 in order with no trailing bytes (RFC-0854p-b §2
    /// step 1 order).
    ///
    /// Order inside step 1: field 1's version (a truncated field 1 is
    /// `Malformed`); fields 1–16 and field 17's id (`Malformed` on a
    /// mismatch); field 17's count (`TooManySigners`); the 852-byte length
    /// bound and remaining fields (`Malformed`).
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, VkContextError> {
        let mut cursor = ContextCursor::new(bytes);
        cursor.field_id(1)?;
        let version = cursor.u16()?;
        if version != VK_SIGNING_CONTEXT_VERSION {
            return Err(VkContextError::InvalidContextVersion(version));
        }
        cursor.field_id(2)?;
        let network_id = cursor.u32()?;
        cursor.field_id(3)?;
        let mission_id = cursor.array32()?;
        cursor.field_id(4)?;
        let creator_public_key = cursor.array32()?;
        cursor.field_id(5)?;
        let creator_identity_epoch = cursor.u64()?;
        cursor.field_id(6)?;
        let creator_peer_id = cursor.array32()?;
        cursor.field_id(7)?;
        let creation_epoch = cursor.u64()?;
        cursor.field_id(8)?;
        let genesis_nonce = cursor.array32()?;
        cursor.field_id(9)?;
        let mission_type = cursor.u16()?;
        cursor.field_id(10)?;
        let governance_model = cursor.u16()?;
        cursor.field_id(11)?;
        let cryptographic_suite = cursor.u16()?;
        cursor.field_id(12)?;
        let max_participants = cursor.u32()?;
        cursor.field_id(13)?;
        let min_participants = cursor.u32()?;
        cursor.field_id(14)?;
        let ttl_epochs = cursor.u64()?;
        cursor.field_id(15)?;
        let flags = cursor.u64()?;
        cursor.field_id(16)?;
        let retention_policy = cursor.u16()?;
        cursor.field_id(17)?;
        let count = cursor.u32()? as usize;
        if count > MAX_VK_SIGNERS {
            return Err(VkContextError::TooManySigners {
                actual: count,
                limit: MAX_VK_SIGNERS,
            });
        }
        if bytes.len() > MAX_VK_SIGNING_CONTEXT_LEN {
            return Err(VkContextError::Malformed(format!(
                "context length {} exceeds {}",
                bytes.len(),
                MAX_VK_SIGNING_CONTEXT_LEN
            )));
        }
        let mut signing_keys = Vec::with_capacity(count);
        for _ in 0..count {
            signing_keys.push(cursor.array32()?);
        }
        cursor.field_id(18)?;
        let threshold = cursor.u16()?;
        cursor.field_id(19)?;
        let issued_epoch = cursor.u64()?;
        cursor.field_id(20)?;
        let signature = cursor.array64()?;
        cursor.finish()?;
        Ok(Self {
            version,
            network_id,
            mission_id,
            creator_public_key,
            creator_identity_epoch,
            creator_peer_id,
            creation_epoch,
            genesis_nonce,
            mission_type,
            governance_model,
            cryptographic_suite,
            max_participants,
            min_participants,
            ttl_epochs,
            flags,
            retention_policy,
            signing_keys,
            threshold,
            issued_epoch,
            signature,
        })
    }

    /// The creator's signing preimage:
    /// `VK_SIGNING_CONTEXT_DOMAIN || dcs_struct(fields 1 through 19)`.
    pub fn signing_preimage(&self) -> Result<Vec<u8>, VkContextError> {
        let unsigned = self.encode_unsigned()?;
        let mut preimage = Vec::with_capacity(VK_SIGNING_CONTEXT_DOMAIN.len() + unsigned.len());
        preimage.extend_from_slice(VK_SIGNING_CONTEXT_DOMAIN);
        preimage.extend_from_slice(&unsigned);
        Ok(preimage)
    }

    /// Sign the context in place with the creator's Ed25519 seed.
    pub fn sign_with_seed(&mut self, creator_seed: &[u8; 32]) -> Result<(), VkContextError> {
        let preimage = self.signing_preimage()?;
        let signing_key = SigningKey::from_bytes(creator_seed);
        self.signature = signing_key.sign(&preimage).to_bytes();
        Ok(())
    }

    /// Verify the creator signature over the §2 preimage.
    pub fn verify_signature(&self) -> Result<(), VkContextError> {
        let verifying_key = VerifyingKey::from_bytes(&self.creator_public_key)
            .map_err(|_| VkContextError::InvalidContextSignature)?;
        let preimage = self.signing_preimage()?;
        let signature = Signature::from_bytes(&self.signature);
        verifying_key
            .verify_strict(&preimage, &signature)
            .map_err(|_| VkContextError::InvalidContextSignature)
    }
}

/// Output of provisioning validation (RFC-0854p-b §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionedVkAuthority {
    pub signing_keys: Vec<[u8; 32]>,
    pub threshold: u16,
}

impl ProvisionedVkAuthority {
    /// Single-key generalization of RFC-0854p-a §5's provisioned
    /// `vk_signing_public_key`.
    pub fn single_key(public_key: [u8; 32]) -> Self {
        Self {
            signing_keys: vec![public_key],
            threshold: 1,
        }
    }

    /// Multi-key authority; the caller supplies keys and threshold.
    pub fn multi_key(signing_keys: Vec<[u8; 32]>, threshold: u16) -> Self {
        Self {
            signing_keys,
            threshold,
        }
    }

    /// True when this authority is the single-key generalization of
    /// RFC-0854p-a §5's provisioned `vk_signing_public_key`.
    pub fn is_single_key(&self) -> bool {
        self.threshold == 1 && self.signing_keys.len() == 1
    }
}

/// Successful context validation result (RFC-0854p-b §2 step 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedVkSigningContext {
    pub authority: ProvisionedVkAuthority,
    pub issued_epoch: u64,
    /// True when a held context exists and this one has a strictly higher
    /// `issued_epoch`; false for a first context or an equal-epoch
    /// byte-for-byte replay.
    pub is_replacement: bool,
    /// Canonical context bytes retained as the held context.
    pub canonical_bytes: Vec<u8>,
}

/// Compute the RFC-0853 identity derivation of `creator_public_key`.
pub fn derive_creator_peer_id(creator_public_key: &[u8; 32], identity_epoch: u64) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(creator_public_key);
    hasher.update(&identity_epoch.to_be_bytes());
    hasher.update(IDENTITY_DOMAIN);
    *hasher.finalize().as_bytes()
}

/// Recompute `mission_hash` from genesis fields (RFC-0855 §2.1 as amended by
/// RFC-0985 §C6.3).
#[allow(clippy::too_many_arguments)]
pub fn compute_mission_hash(
    creator_peer_id: &[u8; 32],
    creation_epoch: u64,
    genesis_nonce: &[u8; 32],
    mission_type: u16,
    governance_model: u16,
    cryptographic_suite: u16,
    max_participants: u32,
    min_participants: u32,
    ttl_epochs: u64,
    flags: u64,
    retention_policy: u16,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(creator_peer_id);
    hasher.update(&creation_epoch.to_be_bytes());
    hasher.update(genesis_nonce);
    hasher.update(&mission_type.to_be_bytes());
    hasher.update(&governance_model.to_be_bytes());
    hasher.update(&cryptographic_suite.to_be_bytes());
    hasher.update(&max_participants.to_be_bytes());
    hasher.update(&min_participants.to_be_bytes());
    hasher.update(&ttl_epochs.to_be_bytes());
    hasher.update(&flags.to_be_bytes());
    hasher.update(&retention_policy.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// Validate a candidate context in RFC-0854p-b §2 step order.
///
/// `mission_root_key` is accepted for the advisory derived-key comparison
/// only; no acceptance step consumes it.
pub fn validate_vk_signing_context(
    context_bytes: &[u8],
    network_id: u32,
    mission_id: &[u8; 32],
    held: Option<&[u8]>,
    mission_root_key: Option<&[u8; 32]>,
) -> Result<ValidatedVkSigningContext, VkContextError> {
    // 1. Decode in the §2 step 1 order.
    let context = VkSigningContext::from_canonical_dcs_bytes(context_bytes)?;

    // 2. Caller mission-context binding.
    if context.network_id != network_id || context.mission_id != *mission_id {
        return Err(VkContextError::ContextMissionMismatch);
    }

    // 3. Signing keys and threshold, precedence a–d.
    if context.signing_keys.is_empty() {
        return Err(VkContextError::Malformed("empty signing_keys".into()));
    }
    for i in 0..context.signing_keys.len() {
        for j in (i + 1)..context.signing_keys.len() {
            if context.signing_keys[i] == context.signing_keys[j] {
                return Err(VkContextError::DuplicateSigner);
            }
        }
    }
    for pair in context.signing_keys.windows(2) {
        if pair[0] >= pair[1] {
            return Err(VkContextError::UnsortedSigners);
        }
    }
    if context.threshold == 0 || context.threshold as usize > context.signing_keys.len() {
        return Err(VkContextError::InvalidThreshold {
            threshold: context.threshold,
            signer_count: context.signing_keys.len(),
        });
    }

    // 4. Creator identity derivation binding.
    let derived_peer_id =
        derive_creator_peer_id(&context.creator_public_key, context.creator_identity_epoch);
    if derived_peer_id != context.creator_peer_id {
        return Err(VkContextError::InvalidGenesisBinding);
    }

    // 5. Mission-hash recomputation binding.
    let recomputed_mission_id = compute_mission_hash(
        &context.creator_peer_id,
        context.creation_epoch,
        &context.genesis_nonce,
        context.mission_type,
        context.governance_model,
        context.cryptographic_suite,
        context.max_participants,
        context.min_participants,
        context.ttl_epochs,
        context.flags,
        context.retention_policy,
    );
    if recomputed_mission_id != context.mission_id {
        return Err(VkContextError::InvalidGenesisBinding);
    }

    // 6. Creator signature over the §2 preimage.
    context.verify_signature()?;

    // 7. Ordering against the held context bytes.
    let is_replacement = match held {
        None => false,
        Some(held_bytes) => {
            let held_context =
                VkSigningContext::from_canonical_dcs_bytes(held_bytes).map_err(|_| {
                    VkContextError::Malformed("held context bytes are malformed".into())
                })?;
            if context.issued_epoch > held_context.issued_epoch {
                true
            } else if context.issued_epoch == held_context.issued_epoch
                && context_bytes == held_bytes
            {
                // Idempotent equal-epoch replay: no-op.
                false
            } else {
                return Err(VkContextError::ContextEpochNotIncreasing {
                    held: held_context.issued_epoch,
                    actual: context.issued_epoch,
                });
            }
        }
    };

    // The derived-key comparison is advisory only: no acceptance step
    // consumes `mission_root_key`. A caller holding one may compare
    // `signing_keys[0]` with the derived key locally; a mismatch is not a
    // refusal.
    if let Some(root_key) = mission_root_key {
        if context.signing_keys.len() == 1 && context.threshold == 1 {
            let seed = vk_signing_seed(root_key, mission_id);
            let derived_key = vk_signing_public_key(&seed);
            let _matches = derived_key == context.signing_keys[0];
            // Intentionally not an acceptance refusal; the creator signature
            // in step 6 is the acceptance authority.
        }
    }

    Ok(ValidatedVkSigningContext {
        authority: ProvisionedVkAuthority {
            signing_keys: context.signing_keys,
            threshold: context.threshold,
        },
        issued_epoch: context.issued_epoch,
        is_replacement,
        canonical_bytes: context_bytes.to_vec(),
    })
}

fn write_field(out: &mut Vec<u8>, field_id: u32, payload: &[u8]) {
    out.extend_from_slice(&field_id.to_be_bytes());
    out.extend_from_slice(payload);
}

struct ContextCursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> ContextCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], VkContextError> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or_else(|| VkContextError::Malformed("DCS offset overflow".into()))?;
        if end > self.data.len() {
            return Err(VkContextError::Malformed("truncated VK context".into()));
        }
        let out = &self.data[self.offset..end];
        self.offset = end;
        Ok(out)
    }

    fn field_id(&mut self, expected: u32) -> Result<(), VkContextError> {
        let bytes = self.take(4)?;
        let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != expected {
            return Err(VkContextError::Malformed(format!(
                "DCS field {id} where {expected} was expected"
            )));
        }
        Ok(())
    }

    fn u16(&mut self) -> Result<u16, VkContextError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, VkContextError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, VkContextError> {
        let bytes = self.take(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn array32(&mut self) -> Result<[u8; 32], VkContextError> {
        let bytes = self.take(32)?;
        let mut out = [0u8; 32];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    fn array64(&mut self) -> Result<[u8; 64], VkContextError> {
        let bytes = self.take(64)?;
        let mut out = [0u8; 64];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    fn finish(&self) -> Result<(), VkContextError> {
        if self.offset != self.data.len() {
            return Err(VkContextError::Malformed(
                "trailing VK context bytes".into(),
            ));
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

    fn vector_context() -> VkSigningContext {
        let creator_seed = [0x42u8; 32];
        let creator_public_key = SigningKey::from_bytes(&creator_seed)
            .verifying_key()
            .to_bytes();
        let creator_peer_id = derive_creator_peer_id(&creator_public_key, 0);
        let mission_id =
            compute_mission_hash(&creator_peer_id, 100, &[0xAB; 32], 1, 1, 1, 10, 2, 0, 0, 1);
        let seed = vk_signing_seed(&[0x77; 32], &mission_id);
        let signing_key = vk_signing_public_key(&seed);
        let mut context = VkSigningContext {
            version: VK_SIGNING_CONTEXT_VERSION,
            network_id: 1,
            mission_id,
            creator_public_key,
            creator_identity_epoch: 0,
            creator_peer_id,
            creation_epoch: 100,
            genesis_nonce: [0xAB; 32],
            mission_type: 1,
            governance_model: 1,
            cryptographic_suite: 1,
            max_participants: 10,
            min_participants: 2,
            ttl_epochs: 0,
            flags: 0,
            retention_policy: 1,
            signing_keys: vec![signing_key],
            threshold: 1,
            issued_epoch: 7,
            signature: [0u8; 64],
        };
        context.sign_with_seed(&creator_seed).unwrap();
        context
    }

    #[test]
    fn provisioning_context_vector() {
        let context = vector_context();
        assert_eq!(
            hex_string(&context.creator_peer_id),
            "c4734ac5bac531c2fca8a248acc36bcedbd6ae0528851b92d84bc4ca196953f6"
        );
        assert_eq!(
            hex_string(&context.mission_id),
            "69d004be406e4d0124de18478a9c596bfb7ae5e359b6b6b4049f1b580cb6d892"
        );
        assert_eq!(
            hex_string(&context.signing_keys[0]),
            "c488e56e1c7ce5762fe67987713ec75864f0581b5a5d98be217930bac947abc8"
        );
        let unsigned = context.encode_unsigned().unwrap();
        assert_eq!(unsigned.len(), 304);
        assert_eq!(
            hex_string(blake3::hash(&unsigned).as_bytes()),
            "8a5472116b050df9bb6ffcaee9e9b1cfde1d7a3ca0ab70da2056fc6b20080db9"
        );
        let preimage = context.signing_preimage().unwrap();
        assert_eq!(preimage.len(), 336);
        assert_eq!(
            hex_string(blake3::hash(&preimage).as_bytes()),
            "bffba7e341a478df6e1824c145338f1408d874c8493cea05af97eefce686fa23"
        );
        assert_eq!(
            hex_string(&context.signature),
            "f647929d35f268ddf7d14f974fdff8e2999cce482dcfdac957c713dcbfd1437aff2c527c2316d0404311fe064339395e46a1a732527df8a6c7453d80c5a1500f"
        );
        let bytes = context.to_canonical_dcs_bytes().unwrap();
        assert_eq!(bytes.len(), 372);
        assert_eq!(
            hex_string(blake3::hash(&bytes).as_bytes()),
            "c845725f31e96bc3370b6de90f220c527a34cdac7c347a1ca371f0c5a8c2a02f"
        );
        assert_eq!(
            hex_string(&bytes),
            "00000001000100000002000000010000000369d004be406e4d0124de18478a9c596bfb7ae5e359b6b6b4049f1b580cb6d892000000042152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db1200000005000000000000000000000006c4734ac5bac531c2fca8a248acc36bcedbd6ae0528851b92d84bc4ca196953f600000007000000000000006400000008abababababababababababababababababababababababababababababababab0000000900010000000a00010000000b00010000000c0000000a0000000d000000020000000e00000000000000000000000f00000000000000000000001000010000001100000001c488e56e1c7ce5762fe67987713ec75864f0581b5a5d98be217930bac947abc800000012000100000013000000000000000700000014f647929d35f268ddf7d14f974fdff8e2999cce482dcfdac957c713dcbfd1437aff2c527c2316d0404311fe064339395e46a1a732527df8a6c7453d80c5a1500f"
        );
        assert_eq!(
            VkSigningContext::from_canonical_dcs_bytes(&bytes).unwrap(),
            context
        );

        // Accepting the vector through validation.
        let validated =
            validate_vk_signing_context(&bytes, 1, &context.mission_id, None, None).unwrap();
        assert!(validated.authority.is_single_key());
        assert_eq!(validated.issued_epoch, 7);
        assert!(!validated.is_replacement);
        assert_eq!(validated.canonical_bytes, bytes);

        // Stale root key is advisory and does not refuse the context.
        let validated =
            validate_vk_signing_context(&bytes, 1, &context.mission_id, None, Some(&[0x99; 32]))
                .unwrap();
        assert!(validated.authority.is_single_key());
    }

    #[test]
    fn context_refusal_vectors() {
        let context = vector_context();
        let creator_seed = [0x42u8; 32];
        let bytes = context.to_canonical_dcs_bytes().unwrap();

        // Version 0x0002.
        let mut changed = bytes.clone();
        changed[4..6].copy_from_slice(&2u16.to_be_bytes());
        assert_eq!(
            VkSigningContext::from_canonical_dcs_bytes(&changed),
            Err(VkContextError::InvalidContextVersion(2))
        );

        // 17 signing keys is refused at step 1 before the length bound.
        let mut many = context.clone();
        many.signing_keys = (0..17u8).map(|i| [i; 32]).collect();
        let many_unsigned = many.encode_unsigned().unwrap();
        let mut raw_many = many_unsigned;
        // Append a field 20 so the length is over 852; step 1 must still
        // refuse TooManySigners at field 17's count.
        raw_many.extend_from_slice(&20u32.to_be_bytes());
        raw_many.extend_from_slice(&[0u8; 64]);
        assert_eq!(
            VkSigningContext::from_canonical_dcs_bytes(&raw_many),
            Err(VkContextError::TooManySigners {
                actual: 17,
                limit: 16
            })
        );

        // Wrong mission context.
        assert_eq!(
            validate_vk_signing_context(&bytes, 2, &context.mission_id, None, None),
            Err(VkContextError::ContextMissionMismatch)
        );
        assert_eq!(
            validate_vk_signing_context(&bytes, 1, &[0x22; 32], None, None),
            Err(VkContextError::ContextMissionMismatch)
        );

        // Empty signing keys.
        let mut empty = context.clone();
        empty.signing_keys = vec![];
        empty.threshold = 0;
        let empty_bytes = empty.to_canonical_dcs_bytes().unwrap();
        assert!(matches!(
            validate_vk_signing_context(&empty_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::Malformed(_))
        ));

        // Duplicate signing key.
        let mut dup = context.clone();
        dup.signing_keys = vec![[0x01; 32], [0x01; 32]];
        dup.threshold = 1;
        let dup_bytes = dup.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&dup_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::DuplicateSigner)
        );

        // Unsorted signing keys.
        let mut unsorted = context.clone();
        unsorted.signing_keys = vec![[0x02; 32], [0x01; 32]];
        unsorted.threshold = 1;
        let unsorted_bytes = unsorted.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&unsorted_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::UnsortedSigners)
        );

        // Invalid threshold.
        let mut bad_threshold = context.clone();
        bad_threshold.threshold = 2;
        let bad_threshold_bytes = bad_threshold.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&bad_threshold_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::InvalidThreshold {
                threshold: 2,
                signer_count: 1
            })
        );

        // Invalid genesis binding (creator peer id).
        let mut bad_peer = context.clone();
        bad_peer.creator_peer_id = [0x00; 32];
        bad_peer.sign_with_seed(&creator_seed).unwrap();
        let bad_peer_bytes = bad_peer.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&bad_peer_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::InvalidGenesisBinding)
        );

        // Invalid genesis binding (mission hash).
        let mut bad_mission = context.clone();
        bad_mission.genesis_nonce = [0x00; 32];
        bad_mission.sign_with_seed(&creator_seed).unwrap();
        let bad_mission_bytes = bad_mission.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&bad_mission_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::InvalidGenesisBinding)
        );

        // Invalid creator signature.
        let mut bad_sig = context.clone();
        bad_sig.signature[0] ^= 0xFF;
        let bad_sig_bytes = bad_sig.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&bad_sig_bytes, 1, &context.mission_id, None, None),
            Err(VkContextError::InvalidContextSignature)
        );

        // Equal-epoch differing bytes and lower epoch are refused.
        let mut lower = context.clone();
        lower.issued_epoch = 6;
        lower.sign_with_seed(&creator_seed).unwrap();
        let lower_bytes = lower.to_canonical_dcs_bytes().unwrap();
        assert_eq!(
            validate_vk_signing_context(&lower_bytes, 1, &context.mission_id, Some(&bytes), None),
            Err(VkContextError::ContextEpochNotIncreasing { held: 7, actual: 6 })
        );
        // Equal issued_epoch with differing bytes is refused; the held bytes
        // need not verify here because only the ordering compared is parsed.
        let mut held_diff = bytes.clone();
        let last = held_diff.len() - 1;
        held_diff[last] ^= 0x01;
        assert_eq!(
            validate_vk_signing_context(&bytes, 1, &context.mission_id, Some(&held_diff), None),
            Err(VkContextError::ContextEpochNotIncreasing { held: 7, actual: 7 })
        );
        // Equal-epoch byte-for-byte replay is a no-op.
        let replay =
            validate_vk_signing_context(&bytes, 1, &context.mission_id, Some(&bytes), None)
                .unwrap();
        assert!(!replay.is_replacement);

        // Higher issued_epoch is a replacement.
        let mut higher = context.clone();
        higher.issued_epoch = 8;
        higher.sign_with_seed(&creator_seed).unwrap();
        let higher_bytes = higher.to_canonical_dcs_bytes().unwrap();
        let replaced =
            validate_vk_signing_context(&higher_bytes, 1, &context.mission_id, Some(&bytes), None)
                .unwrap();
        assert!(replaced.is_replacement);
        assert_eq!(replaced.issued_epoch, 8);
    }

    #[test]
    fn multi_key_context_ordering_and_codec() {
        let creator_seed = [0x42u8; 32];
        let creator_public_key = SigningKey::from_bytes(&creator_seed)
            .verifying_key()
            .to_bytes();
        let creator_peer_id = derive_creator_peer_id(&creator_public_key, 0);
        let mission_id =
            compute_mission_hash(&creator_peer_id, 100, &[0xAB; 32], 1, 1, 1, 10, 2, 0, 0, 1);
        let mut context = VkSigningContext {
            version: VK_SIGNING_CONTEXT_VERSION,
            network_id: 1,
            mission_id,
            creator_public_key,
            creator_identity_epoch: 0,
            creator_peer_id,
            creation_epoch: 100,
            genesis_nonce: [0xAB; 32],
            mission_type: 1,
            governance_model: 1,
            cryptographic_suite: 1,
            max_participants: 10,
            min_participants: 2,
            ttl_epochs: 0,
            flags: 0,
            retention_policy: 1,
            signing_keys: vec![[0x01; 32], [0x02; 32]],
            threshold: 2,
            issued_epoch: 1,
            signature: [0u8; 64],
        };
        context.sign_with_seed(&creator_seed).unwrap();
        let bytes = context.to_canonical_dcs_bytes().unwrap();
        assert_eq!(bytes.len(), 404);
        let validated = validate_vk_signing_context(&bytes, 1, &mission_id, None, None).unwrap();
        assert!(!validated.authority.is_single_key());
        assert_eq!(validated.authority.signing_keys.len(), 2);
        assert_eq!(validated.authority.threshold, 2);

        // 16-key context hits the 852-byte maximum.
        let mut max = context.clone();
        max.signing_keys = (0..16u8).map(|i| [i + 1; 32]).collect();
        max.threshold = 9;
        max.sign_with_seed(&creator_seed).unwrap();
        let max_bytes = max.to_canonical_dcs_bytes().unwrap();
        assert_eq!(max_bytes.len(), MAX_VK_SIGNING_CONTEXT_LEN);
    }
}
