//! Proof-Carrying Envelope (RFC-0859 §2)
//!
//! Canonical transport wrapper for a DOT envelope and its attached proof.
//! This module is the single canonical Rust definition; `dps::envelope`
//! re-exports it rather than defining a second `ProofCarryingEnvelope`.

use crate::dot::envelope::DeterministicEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::proof_type::{ProofCircuitModel, ProofSystemId};
use crate::dot::pce::MAX_PROOF_BLOB_SIZE;

/// Domain-separation label for the PCE binding leaf (RFC-0859 §2.1).
pub const PCE_BINDING_DOMAIN: &[u8] = b"cipherocto/pce/binding/v2";

/// Domain-separation label for the PCE signing preimage (RFC-0859 §2.3).
pub const PCE_SIGNING_DOMAIN: &[u8] = b"cipherocto/pce/signing/v1";

/// Proof-Carrying Envelope — wraps a DOT envelope with a zero-knowledge proof.
///
/// Fields (RFC-0859 §2):
/// 1. envelope — the underlying DOT envelope (RFC-0850)
/// 2. proof_system_id — which proof backend (`ProofSystemId`)
/// 3. proof_commitment — BLAKE3-256(proof_blob)
/// 4. public_input_root — Merkle root of `[binding_leaf] || public_inputs`
/// 5. proof_blob — the serialized proof bytes
/// 6. execution_model — `ProofCircuitModel` variant
/// 7. parent_proof_commitment — optional, only for `Recursive`
/// 8. proof_signature — Ed25519 signature over [`Self::signing_bytes`]
#[derive(Debug, Clone)]
pub struct ProofCarryingEnvelope {
    /// The underlying DOT envelope
    pub envelope: DeterministicEnvelope,
    /// Proof system identifier (`ProofSystemId` enum)
    pub proof_system_id: u16,
    /// BLAKE3-256 commitment to proof_blob
    pub proof_commitment: [u8; 32],
    /// Merkle root of `[binding_leaf] || public_inputs`
    pub public_input_root: [u8; 32],
    /// Serialized proof blob
    pub proof_blob: Vec<u8>,
    /// Proof circuit model (`ProofCircuitModel` enum)
    pub execution_model: u16,
    /// Parent proof commitment for recursive aggregation (None if top-level)
    pub parent_proof_commitment: Option<[u8; 32]>,
    /// Ed25519 signature over [`Self::signing_bytes`] by `envelope.source_peer`
    pub proof_signature: [u8; 64],
}

impl PartialEq for ProofCarryingEnvelope {
    fn eq(&self, other: &Self) -> bool {
        self.proof_system_id == other.proof_system_id
            && self.proof_commitment == other.proof_commitment
            && self.public_input_root == other.public_input_root
            && self.proof_blob == other.proof_blob
            && self.execution_model == other.execution_model
            && self.parent_proof_commitment == other.parent_proof_commitment
            && self.proof_signature == other.proof_signature
            && envelope_eq(&self.envelope, &other.envelope)
    }
}

impl Eq for ProofCarryingEnvelope {}

fn envelope_eq(a: &DeterministicEnvelope, b: &DeterministicEnvelope) -> bool {
    a.version == b.version
        && a.network_id == b.network_id
        && a.message_type == b.message_type
        && a.envelope_id == b.envelope_id
        && a.mission_id == b.mission_id
        && a.source_peer == b.source_peer
        && a.origin_gateway == b.origin_gateway
        && a.logical_timestamp == b.logical_timestamp
        && a.ttl_hops == b.ttl_hops
        && a.payload_hash == b.payload_hash
        && a.route_trace_root == b.route_trace_root
        && a.flags == b.flags
        && a.signature == b.signature
}

impl ProofCarryingEnvelope {
    /// Construct a PCE and compute its proof commitment.
    ///
    /// The caller supplies `public_input_root` with
    /// [`ProofCarryingEnvelope::with_public_input_root`] and the proof
    /// signature with [`ProofCarryingEnvelope::with_signature`]; both start
    /// zero and [`ProofCarryingEnvelope::validate`] rejects a zero root.
    pub fn new(
        envelope: DeterministicEnvelope,
        proof_system: ProofSystemId,
        circuit_model: ProofCircuitModel,
        proof_blob: Vec<u8>,
    ) -> Result<Self, PceError> {
        if proof_blob.len() > MAX_PROOF_BLOB_SIZE {
            return Err(PceError::ProofBlobTooLarge {
                actual: proof_blob.len(),
                limit: MAX_PROOF_BLOB_SIZE,
            });
        }
        if proof_blob.is_empty() {
            return Err(PceError::MalformedProof("empty proof_blob".into()));
        }
        let proof_commitment = Self::compute_proof_commitment(&proof_blob);
        Ok(Self {
            envelope,
            proof_system_id: proof_system.as_u16(),
            proof_commitment,
            public_input_root: [0u8; 32],
            proof_blob,
            execution_model: circuit_model.as_u16(),
            parent_proof_commitment: None,
            proof_signature: [0u8; 64],
        })
    }

    /// Set the public input root.
    pub fn with_public_input_root(mut self, root: [u8; 32]) -> Self {
        self.public_input_root = root;
        self
    }

    /// Set the parent proof commitment for recursive aggregation.
    pub fn with_parent(mut self, parent: [u8; 32]) -> Self {
        self.parent_proof_commitment = Some(parent);
        self
    }

    /// Set the PCE proof signature.
    pub fn with_signature(mut self, signature: [u8; 64]) -> Self {
        self.proof_signature = signature;
        self
    }

    /// Return the proof system as an enum when known.
    pub fn proof_system(&self) -> Option<ProofSystemId> {
        ProofSystemId::from_u16(self.proof_system_id)
    }

    /// Return the circuit model as an enum when known.
    pub fn circuit_model(&self) -> Option<ProofCircuitModel> {
        ProofCircuitModel::from_u16(self.execution_model)
    }

    /// Compute the proof commitment from the proof blob.
    /// proof_commitment = BLAKE3-256(proof_blob)
    pub fn compute_proof_commitment(proof_blob: &[u8]) -> [u8; 32] {
        *blake3::hash(proof_blob).as_bytes()
    }

    /// Verify the proof commitment matches the proof blob.
    pub fn verify_commitment(&self) -> bool {
        let expected = Self::compute_proof_commitment(&self.proof_blob);
        expected == self.proof_commitment
    }

    /// Canonical binding leaf that binds the proof to the full embedded
    /// envelope, proof system, execution model and parent commitment.
    ///
    /// `BLAKE3-256("cipherocto/pce/binding/v2" ||
    /// envelope.to_wire_bytes() (282 bytes) || proof_system_id_be16 ||
    /// execution_model_be16 || parent_tag || parent_or_zeros32)`, where
    /// `parent_tag` is `0x00` when the parent is absent and `0x01` when
    /// present (RFC-0859 §2.1). Hashing the full wire form commits every
    /// RFC-0850 field — including `network_id`, `mission_id`,
    /// `envelope_id`, `logical_timestamp`, `payload_hash`, `route_trace_root`,
    /// `flags`, `ttl_hops` and `signature` — so changing any of them changes
    /// the leaf.
    pub fn binding_leaf(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(PCE_BINDING_DOMAIN);
        hasher.update(&self.envelope.to_wire_bytes());
        hasher.update(&self.proof_system_id.to_be_bytes());
        hasher.update(&self.execution_model.to_be_bytes());
        self.write_parent(&mut hasher);
        *hasher.finalize().as_bytes()
    }

    fn write_parent(&self, hasher: &mut blake3::Hasher) {
        match &self.parent_proof_commitment {
            Some(parent) => {
                hasher.update(&[0x01]);
                hasher.update(parent);
            }
            None => {
                hasher.update(&[0x00]);
                hasher.update(&[0u8; 32]);
            }
        }
    }

    /// Canonical signing preimage for `proof_signature` (RFC-0859 §2.3).
    ///
    /// `BLAKE3` is not applied here — this is the exact byte string signed
    /// with Ed25519:
    ///
    /// ```text
    /// "cipherocto/pce/signing/v1" ||
    /// envelope.to_wire_bytes() (282 bytes, including the DOT signature) ||
    /// proof_system_id (u16, big-endian) ||
    /// proof_commitment (32 bytes) ||
    /// public_input_root (32 bytes) ||
    /// execution_model (u16, big-endian) ||
    /// parent_tag (0x00 or 0x01) || parent_or_zeros32 (32 bytes)
    /// ```
    pub fn signing_bytes(&self) -> Vec<u8> {
        let envelope_bytes = self.envelope.to_wire_bytes();
        let mut buf = Vec::with_capacity(
            PCE_SIGNING_DOMAIN.len() + envelope_bytes.len() + 2 + 32 + 32 + 2 + 1 + 32,
        );
        buf.extend_from_slice(PCE_SIGNING_DOMAIN);
        buf.extend_from_slice(&envelope_bytes);
        buf.extend_from_slice(&self.proof_system_id.to_be_bytes());
        buf.extend_from_slice(&self.proof_commitment);
        buf.extend_from_slice(&self.public_input_root);
        buf.extend_from_slice(&self.execution_model.to_be_bytes());
        match &self.parent_proof_commitment {
            Some(parent) => {
                buf.push(0x01);
                buf.extend_from_slice(parent);
            }
            None => {
                buf.push(0x00);
                buf.extend_from_slice(&[0u8; 32]);
            }
        }
        buf
    }

    /// Validate the envelope's structural invariants (RFC-0859 §5.2 step 1).
    ///
    /// Order: proof system known, circuit model known, blob size bound,
    /// non-empty blob, non-zero public input root, commitment matches blob,
    /// parent invariant. Signature, mission policy and input-root checks are
    /// performed by [`crate::dot::pce::verify::verify_pce`].
    pub fn validate(&self) -> Result<(), PceError> {
        if ProofSystemId::from_u16(self.proof_system_id).is_none() {
            return Err(PceError::UnsupportedSystem(self.proof_system_id));
        }
        let Some(model) = ProofCircuitModel::from_u16(self.execution_model) else {
            return Err(PceError::MalformedProof(format!(
                "unsupported execution_model {:#06x}",
                self.execution_model
            )));
        };
        if self.proof_blob.len() > MAX_PROOF_BLOB_SIZE {
            return Err(PceError::ProofBlobTooLarge {
                actual: self.proof_blob.len(),
                limit: MAX_PROOF_BLOB_SIZE,
            });
        }
        if self.proof_blob.is_empty() {
            return Err(PceError::MalformedProof("empty proof_blob".into()));
        }
        if self.public_input_root == [0u8; 32] {
            return Err(PceError::MalformedProof(
                "public_input_root must not be zero".into(),
            ));
        }
        if !self.verify_commitment() {
            return Err(PceError::CommitmentMismatch);
        }
        match (model, &self.parent_proof_commitment) {
            (ProofCircuitModel::Recursive, Some(parent)) if *parent != [0u8; 32] => {}
            (ProofCircuitModel::Recursive, _) => {
                return Err(PceError::MalformedProof(
                    "Recursive execution_model requires a non-zero parent_proof_commitment".into(),
                ));
            }
            (_, None) => {}
            (_, Some(_)) => {
                return Err(PceError::MalformedProof(
                    "parent_proof_commitment is only valid for Recursive execution_model".into(),
                ));
            }
        }
        Ok(())
    }

    /// Canonical DCS wire encoding of this PCE (RFC-0859 §2.2).
    ///
    /// Field ids in declared order: 1 envelope (DCS bytes of the 282-byte DOT
    /// wire form), 2 proof_system_id (u16), 3 proof_commitment (32 raw bytes),
    /// 4 public_input_root (32 raw bytes), 5 proof_blob (DCS bytes in shipped
    /// code; RFC-0859 v2.1.3 specifies an RFC-0127 Blob with the 16_777_216
    /// byte bound in the implementation mission), 6
    /// execution_model (u16), 7 parent_proof_commitment (Option<32 raw bytes>),
    /// 8 proof_signature (64 raw bytes).
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, PceError> {
        self.validate()?;
        let envelope_bytes = self.envelope.to_wire_bytes();
        let envelope_field =
            octo_determin::dcs::dcs_serialize_bytes(&envelope_bytes).map_err(|e| {
                PceError::MalformedProof(format!("envelope DCS encoding failed: {e:?}"))
            })?;
        let proof_blob_field =
            octo_determin::dcs::dcs_serialize_bytes(&self.proof_blob).map_err(|e| {
                PceError::MalformedProof(format!("proof_blob DCS encoding failed: {e:?}"))
            })?;
        let parent_field = match &self.parent_proof_commitment {
            Some(parent) => octo_determin::dcs::dcs_serialize_option_some(parent),
            None => octo_determin::dcs::dcs_serialize_option_none(),
        };
        let proof_system_id = self.proof_system_id.to_be_bytes();
        let execution_model = self.execution_model.to_be_bytes();
        octo_determin::dcs::dcs_serialize_struct(&[
            (1, &envelope_field[..]),
            (2, &proof_system_id[..]),
            (3, &self.proof_commitment[..]),
            (4, &self.public_input_root[..]),
            (5, &proof_blob_field[..]),
            (6, &execution_model[..]),
            (7, &parent_field[..]),
            (8, &self.proof_signature[..]),
        ])
        .map_err(|e| PceError::MalformedProof(format!("PCE DCS encoding failed: {e:?}")))
    }

    /// Decode a canonical DCS PCE wire record (RFC-0859 §2.2).
    ///
    /// The decoder is schema-driven: it expects field ids 1 through 8 in
    /// declared order, rejects unknown fields and trailing bytes, and rejects
    /// an unknown proof system, unknown circuit model or oversized blob. It
    /// does not run [`Self::validate`]; callers must validate the decoded
    /// record before trusting it.
    pub fn from_canonical_dcs_bytes(data: &[u8]) -> Result<Self, PceError> {
        struct Cursor<'a> {
            data: &'a [u8],
            offset: usize,
        }
        impl<'a> Cursor<'a> {
            fn take(&mut self, n: usize) -> Result<&'a [u8], PceError> {
                let end = self
                    .offset
                    .checked_add(n)
                    .ok_or_else(|| PceError::MalformedProof("DCS offset overflow".into()))?;
                if end > self.data.len() {
                    return Err(PceError::MalformedProof("truncated DCS PCE".into()));
                }
                let out = &self.data[self.offset..end];
                self.offset = end;
                Ok(out)
            }
            fn field_id(&mut self, expected: u32) -> Result<(), PceError> {
                let bytes = self.take(4)?;
                let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if id != expected {
                    return Err(PceError::MalformedProof(format!(
                        "DCS field {id} where {expected} was expected"
                    )));
                }
                Ok(())
            }
            fn u16(&mut self) -> Result<u16, PceError> {
                let bytes = self.take(2)?;
                Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
            }
            fn array32(&mut self) -> Result<[u8; 32], PceError> {
                let bytes = self.take(32)?;
                let mut out = [0u8; 32];
                out.copy_from_slice(bytes);
                Ok(out)
            }
            fn array64(&mut self) -> Result<[u8; 64], PceError> {
                let bytes = self.take(64)?;
                let mut out = [0u8; 64];
                out.copy_from_slice(bytes);
                Ok(out)
            }
            fn bytes(&mut self, limit: usize) -> Result<Vec<u8>, PceError> {
                let len_bytes = self.take(4)?;
                let len =
                    u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]])
                        as usize;
                if len > limit {
                    return Err(PceError::ProofBlobTooLarge { actual: len, limit });
                }
                Ok(self.take(len)?.to_vec())
            }
            fn exact_bytes(&mut self, expected: usize) -> Result<Vec<u8>, PceError> {
                let len_bytes = self.take(4)?;
                let len =
                    u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]])
                        as usize;
                if len != expected {
                    return Err(PceError::MalformedProof(format!(
                        "envelope DCS field length {len} != {expected}"
                    )));
                }
                Ok(self.take(len)?.to_vec())
            }
        }

        let mut cursor = Cursor { data, offset: 0 };

        cursor.field_id(1)?;
        let envelope_bytes = cursor.exact_bytes(crate::dot::envelope::ENVELOPE_WIRE_LEN)?;
        let envelope = DeterministicEnvelope::from_wire_bytes(&envelope_bytes)
            .map_err(|e| PceError::MalformedProof(format!("invalid embedded envelope: {e}")))?;

        cursor.field_id(2)?;
        let proof_system_id = cursor.u16()?;
        if ProofSystemId::from_u16(proof_system_id).is_none() {
            return Err(PceError::UnsupportedSystem(proof_system_id));
        }

        cursor.field_id(3)?;
        let proof_commitment = cursor.array32()?;

        cursor.field_id(4)?;
        let public_input_root = cursor.array32()?;

        cursor.field_id(5)?;
        let proof_blob = cursor.bytes(MAX_PROOF_BLOB_SIZE)?;

        cursor.field_id(6)?;
        let execution_model = cursor.u16()?;
        if ProofCircuitModel::from_u16(execution_model).is_none() {
            return Err(PceError::MalformedProof(format!(
                "unsupported execution_model {execution_model:#06x}"
            )));
        }

        cursor.field_id(7)?;
        let tag = cursor.take(1)?[0];
        let parent_proof_commitment = match tag {
            0x00 => None,
            0x01 => Some(cursor.array32()?),
            other => {
                return Err(PceError::MalformedProof(format!(
                    "invalid parent_proof_commitment option tag {other:#04x}"
                )));
            }
        };

        cursor.field_id(8)?;
        let proof_signature = cursor.array64()?;

        if cursor.offset != data.len() {
            return Err(PceError::MalformedProof("trailing DCS PCE bytes".into()));
        }

        Ok(Self {
            envelope,
            proof_system_id,
            proof_commitment,
            public_input_root,
            proof_blob,
            execution_model,
            parent_proof_commitment,
            proof_signature,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot::envelope::MessageType;

    fn make_test_envelope() -> DeterministicEnvelope {
        DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [1u8; 32],
            mission_id: [0x55u8; 32],
            source_peer: [2u8; 32],
            origin_gateway: [3u8; 32],
            logical_timestamp: 1000,
            ttl_hops: 10,
            payload_hash: [4u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        }
    }

    fn make_pce() -> ProofCarryingEnvelope {
        ProofCarryingEnvelope::new(
            make_test_envelope(),
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            vec![1u8, 2, 3, 4, 5],
        )
        .unwrap()
        .with_public_input_root([0xABu8; 32])
    }

    #[test]
    fn test_pce_compute_proof_commitment() {
        let blob = b"test proof data";
        let commitment = ProofCarryingEnvelope::compute_proof_commitment(blob);
        assert_eq!(commitment, *blake3::hash(blob).as_bytes());
        assert_ne!(commitment, [0u8; 32]);
    }

    #[test]
    fn test_pce_verify_commitment_valid() {
        let pce = make_pce();
        assert!(pce.verify_commitment());
        assert!(pce.validate().is_ok());
    }

    #[test]
    fn test_pce_verify_commitment_mismatch() {
        let mut pce = make_pce();
        pce.proof_commitment = [0xFFu8; 32];
        assert!(!pce.verify_commitment());
        assert!(matches!(pce.validate(), Err(PceError::CommitmentMismatch)));
    }

    #[test]
    fn test_pce_binding_leaf_depends_on_fields_and_parent_presence() {
        let pce = make_pce();
        let base = pce.binding_leaf();

        let mut other_mission = pce.clone();
        other_mission.envelope.mission_id = [0x66u8; 32];
        assert_ne!(base, other_mission.binding_leaf());

        let mut other_envelope = pce.clone();
        other_envelope.envelope.envelope_id = [0x67u8; 32];
        assert_ne!(base, other_envelope.binding_leaf());

        let mut other_network = pce.clone();
        other_network.envelope.network_id = 2;
        assert_ne!(base, other_network.binding_leaf());

        let mut other_payload = pce.clone();
        other_payload.envelope.payload_hash = [0x68u8; 32];
        assert_ne!(base, other_payload.binding_leaf());

        let mut other_timestamp = pce.clone();
        other_timestamp.envelope.logical_timestamp = 2000;
        assert_ne!(base, other_timestamp.binding_leaf());

        let mut other_system = pce.clone();
        other_system.proof_system_id = ProofSystemId::PLONK as u16;
        assert_ne!(base, other_system.binding_leaf());

        let mut other_model = pce.clone();
        other_model.execution_model = ProofCircuitModel::R1CS as u16;
        assert_ne!(base, other_model.binding_leaf());

        let mut none_parent = pce.clone();
        none_parent.parent_proof_commitment = None;
        let mut zero_parent = none_parent.clone();
        zero_parent.parent_proof_commitment = Some([0u8; 32]);
        assert_ne!(none_parent.binding_leaf(), zero_parent.binding_leaf());

        let same = pce.binding_leaf();
        assert_eq!(same, base);
    }

    #[test]
    fn test_pce_signing_bytes_cover_parent_presence_not_own_signature() {
        let pce = make_pce();
        let base = pce.signing_bytes();
        assert!(base.starts_with(PCE_SIGNING_DOMAIN));

        let mut signed = pce.clone();
        signed.proof_signature = [0x99u8; 64];
        // The envelope wire bytes include the DOT signature; the PCE signature
        // itself is not part of its own preimage.
        assert_eq!(base, signed.signing_bytes());

        let mut with_parent = pce.clone();
        with_parent.parent_proof_commitment = Some([0u8; 32]);
        assert_ne!(base, with_parent.signing_bytes());

        let mut other_system = pce.clone();
        other_system.proof_system_id = ProofSystemId::PLONK as u16;
        assert_ne!(base, other_system.signing_bytes());

        let mut other_env_sig = pce.clone();
        other_env_sig.envelope.signature = [0x77u8; 64];
        assert_ne!(base, other_env_sig.signing_bytes());

        let mut other_model = pce.clone();
        other_model.execution_model = ProofCircuitModel::R1CS.as_u16();
        assert_ne!(base, other_model.signing_bytes());

        let mut other_commitment = pce.clone();
        other_commitment.proof_commitment = [0x11u8; 32];
        assert_ne!(base, other_commitment.signing_bytes());

        let mut other_root = pce.clone();
        other_root.public_input_root = [0x22u8; 32];
        assert_ne!(base, other_root.signing_bytes());
    }

    #[test]
    fn test_pce_dcs_roundtrip_and_layout() {
        let pce = make_pce()
            .with_parent([0xCCu8; 32])
            .with_signature([0x5Au8; 64]);
        let mut pce = pce;
        pce.execution_model = ProofCircuitModel::Recursive as u16;
        let encoded = pce.to_canonical_dcs_bytes().unwrap();
        // field 1 id prefix is 1u32 big-endian
        assert_eq!(&encoded[0..4], &1u32.to_be_bytes());
        let decoded = ProofCarryingEnvelope::from_canonical_dcs_bytes(&encoded).unwrap();
        assert_eq!(decoded, pce);

        let mut no_parent = make_pce().with_signature([0x5Au8; 64]);
        no_parent.parent_proof_commitment = None;
        let encoded_none = no_parent.to_canonical_dcs_bytes().unwrap();
        let decoded_none = ProofCarryingEnvelope::from_canonical_dcs_bytes(&encoded_none).unwrap();
        assert_eq!(decoded_none, no_parent);

        // Framing overhead excluding proof_blob: 455 bytes without parent and
        // 487 bytes with a parent (RFC-0859 §2.2).
        assert_eq!(encoded_none.len(), 455 + no_parent.proof_blob.len());
        assert_eq!(encoded.len(), 487 + pce.proof_blob.len());
    }

    #[test]
    fn test_pce_dcs_rejects_trailing_and_unknown_fields() {
        let pce = make_pce();
        let mut encoded = pce.to_canonical_dcs_bytes().unwrap();
        encoded.push(0x00);
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&encoded),
            Err(PceError::MalformedProof(_))
        ));

        let mut wrong_field = pce.to_canonical_dcs_bytes().unwrap();
        wrong_field[0..4].copy_from_slice(&9u32.to_be_bytes());
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&wrong_field),
            Err(PceError::MalformedProof(_))
        ));

        // An embedded-envelope length over ENVELOPE_WIRE_LEN is refused as a
        // malformed envelope, not as an oversized proof blob.
        let mut oversized_envelope = pce.to_canonical_dcs_bytes().unwrap();
        let bad_len = (crate::dot::envelope::ENVELOPE_WIRE_LEN + 1) as u32;
        oversized_envelope[4..8].copy_from_slice(&bad_len.to_be_bytes());
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&oversized_envelope),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_pce_decoder_rejects_bad_fields_and_bounds() {
        let pce = make_pce();
        let dcs = pce.to_canonical_dcs_bytes().unwrap();
        // make_pce has a 5-byte blob and no parent: 455 + 5 = 460 bytes.
        assert_eq!(dcs.len(), 460);

        // field 2 value (proof_system_id) at 294..296
        let mut unknown_system = dcs.clone();
        unknown_system[294..296].copy_from_slice(&0x9999u16.to_be_bytes());
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&unknown_system),
            Err(PceError::UnsupportedSystem(0x9999))
        ));

        // field 6 value (execution_model) at 385..387
        let mut unknown_model = dcs.clone();
        unknown_model[385..387].copy_from_slice(&0x7777u16.to_be_bytes());
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&unknown_model),
            Err(PceError::MalformedProof(_))
        ));

        // field 7 option tag at 391
        let mut bad_tag = dcs.clone();
        bad_tag[391] = 0x02;
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&bad_tag),
            Err(PceError::MalformedProof(_))
        ));

        // field 5 length at 372..376, checked before the bytes are read
        let mut oversized_blob = dcs.clone();
        oversized_blob[372..376].copy_from_slice(&((MAX_PROOF_BLOB_SIZE as u32) + 1).to_be_bytes());
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&oversized_blob),
            Err(PceError::ProofBlobTooLarge { .. })
        ));

        // truncation
        assert!(matches!(
            ProofCarryingEnvelope::from_canonical_dcs_bytes(&dcs[..dcs.len() - 1]),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_pce_validate_rejects_unknown_system_model_and_oversized_blob() {
        let mut unknown_system = make_pce();
        unknown_system.proof_system_id = 0x9999;
        assert!(matches!(
            unknown_system.validate(),
            Err(PceError::UnsupportedSystem(0x9999))
        ));

        let mut unknown_model = make_pce();
        unknown_model.execution_model = 0x7777;
        assert!(matches!(
            unknown_model.validate(),
            Err(PceError::MalformedProof(_))
        ));

        let mut oversized = make_pce();
        oversized.proof_blob = vec![0u8; MAX_PROOF_BLOB_SIZE + 1];
        assert!(matches!(
            oversized.validate(),
            Err(PceError::ProofBlobTooLarge { .. })
        ));
    }

    #[test]
    fn test_pce_validation_rejects_zero_root_and_bad_parent() {
        let mut pce = make_pce();
        pce.public_input_root = [0u8; 32];
        assert!(matches!(pce.validate(), Err(PceError::MalformedProof(_))));

        let mut recursive = make_pce();
        recursive.execution_model = ProofCircuitModel::Recursive as u16;
        assert!(matches!(
            recursive.validate(),
            Err(PceError::MalformedProof(_))
        ));
        recursive.parent_proof_commitment = Some([0u8; 32]);
        assert!(matches!(
            recursive.validate(),
            Err(PceError::MalformedProof(_))
        ));
        recursive.parent_proof_commitment = Some([0xCCu8; 32]);
        assert!(recursive.validate().is_ok());

        let mut non_recursive_with_parent = make_pce().with_parent([0xCCu8; 32]);
        assert!(matches!(
            non_recursive_with_parent.validate(),
            Err(PceError::MalformedProof(_))
        ));
        non_recursive_with_parent.parent_proof_commitment = None;
        assert!(non_recursive_with_parent.validate().is_ok());
    }

    #[test]
    fn test_pce_new_rejects_empty_and_oversized_blob() {
        let envelope = make_test_envelope();
        assert!(matches!(
            ProofCarryingEnvelope::new(
                envelope.clone(),
                ProofSystemId::STWO,
                ProofCircuitModel::AIR,
                vec![]
            ),
            Err(PceError::MalformedProof(_))
        ));
        assert!(matches!(
            ProofCarryingEnvelope::new(
                envelope,
                ProofSystemId::STWO,
                ProofCircuitModel::AIR,
                vec![0u8; MAX_PROOF_BLOB_SIZE + 1]
            ),
            Err(PceError::ProofBlobTooLarge { .. })
        ));
    }
    #[test]
    fn test_pce_concrete_wire_vector() {
        use crate::dot::pce::verify::compute_merkle_root;
        use ed25519_dalek::{Signer, SigningKey};

        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|b| format!("{:02x}", b)).collect()
        }

        let sk = SigningKey::from_bytes(&[0x42u8; 32]);
        let env = DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [0x11u8; 32],
            mission_id: [0x22u8; 32],
            source_peer: sk.verifying_key().to_bytes(),
            origin_gateway: [0x33u8; 32],
            logical_timestamp: 1000,
            ttl_hops: 10,
            payload_hash: [0x44u8; 32],
            route_trace_root: [0x55u8; 32],
            flags: 0,
            signature: [0u8; 64],
        };
        let blob: Vec<u8> = (0..=255u8).collect();
        let inputs = vec![[0xAAu8; 32], [0xBBu8; 32]];
        let mut pce =
            ProofCarryingEnvelope::new(env, ProofSystemId::STWO, ProofCircuitModel::AIR, blob)
                .unwrap();
        let mut leaves = vec![pce.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();

        assert_eq!(pce.envelope.to_wire_bytes().len(), 282);
        assert_eq!(
            hex(&pce.envelope.source_peer),
            "2152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db12"
        );
        assert_eq!(
            hex(&pce.binding_leaf()),
            "0b1343e1a0e0aa01cd6140d77e1a1f2fe45f11104f2ad7ab9963df0b834e4f2b"
        );
        assert_eq!(
            hex(&pce.proof_commitment),
            "4a495ba42461748eca8fdad618f976aa726cc2903de9fcb40735a786ac1c196b"
        );
        assert_eq!(
            hex(&pce.public_input_root),
            "25f53441cc96cd8b96e839692ce6e6ba4434af87359755d55613d16b530fa8f0"
        );
        assert_eq!(pce.signing_bytes().len(), 408);
        assert_eq!(
            hex(&pce.proof_signature),
            "340aed58e156fbaf52b8171ac4f05788976856718169ed0b02c1d8ab6b9e4331de06780a8b0a24041d369350a272e0352dcd60e62e6ffc8df7841756d94ab301"
        );
        assert_eq!(pce.to_canonical_dcs_bytes().unwrap().len(), 711);
    }
}
