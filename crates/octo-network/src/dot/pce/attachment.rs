//! Proof Type Registry and Attachment Protocol (RFC-0859 §4, §6)
//!
//! Maps proof types to verification functions and defines how proofs
//! attach to DOM intents.

use std::collections::BTreeMap;

use crate::dot::pce::dcs::{push_field, push_vec32, serialize_blob, Cursor};
use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::proof_type::{ProofType, ProofTypeValue};
use crate::dot::pce::{PceError, MAX_PROOF_BLOB_SIZE, MAX_PUBLIC_INPUTS};

/// Domain-separation label for the intent-attachment commitment
/// (RFC-0859 §6.2).
pub const PCE_ATTACHMENT_DOMAIN: &[u8] = b"cipherocto/pce/attachment/v1";

/// Verification function signature.
///
/// Takes proof blob and public inputs, returns Ok(()) if valid.
pub type VerifyFn = fn(&[u8], &[[u8; 32]]) -> Result<(), PceError>;

/// Entry in the proof type registry.
#[derive(Debug, Clone)]
pub struct ProofTypeEntry {
    /// The proof type
    pub proof_type: ProofTypeValue,
    /// Human-readable name
    pub name: &'static str,
    /// Verification function
    pub verify_fn: VerifyFn,
}

/// Proof type registry — maps proof types to verification functions.
///
/// Uses BTreeMap for deterministic iteration order (Class A requirement).
#[derive(Debug, Clone)]
pub struct ProofTypeRegistry {
    entries: BTreeMap<u16, ProofTypeEntry>,
}

impl ProofTypeRegistry {
    /// Create a new empty registry.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Register a proof type with its verification function.
    pub fn register(&mut self, entry: ProofTypeEntry) {
        self.entries.insert(entry.proof_type.as_u16(), entry);
    }

    /// Look up a proof type entry by raw u16 value.
    pub fn lookup(&self, proof_type: u16) -> Option<&ProofTypeEntry> {
        self.entries.get(&proof_type)
    }

    /// Check if a proof type is registered.
    pub fn is_registered(&self, proof_type: u16) -> bool {
        self.entries.contains_key(&proof_type)
    }

    /// Get the verification function for a proof type.
    pub fn get_verify_fn(&self, proof_type: u16) -> Option<VerifyFn> {
        self.entries.get(&proof_type).map(|e| e.verify_fn)
    }

    /// Number of registered proof types.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A default registry registers **nothing**, deliberately.
///
/// An empty registry fails closed: `IntentProofAttachment::validate` refuses
/// an unregistered proof type, so a caller that has registered no backend
/// verifies nothing. Registering a real backend is an explicit act, which is
/// what makes the difference between "verified" and "nobody checked"
/// visible at the call site instead of hidden in a `Default`.
///
/// This attachment layer is separate from the PCE verification pipeline
/// (`verify_pce`, RFC-0859 §5); a registered `VerifyFn` decides the outcome
/// for an intent attachment, while the PCE pipeline verifies a
/// `ProofCarryingEnvelope` and refuses at its unwired verifier step.
impl Default for ProofTypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Proof attachment to a DOM intent (RFC-0859 §6).
///
/// An `IntentProofAttachment` carries an unkeyed integrity checksum
/// `proof_commitment = BLAKE3-256("cipherocto/pce/attachment/v1" || intent_id ||
/// proof_type_be16 || proof_blob)`. Because the checksum is unkeyed and
/// recomputable, it detects accidental or corrupt edits to `intent_id`,
/// `proof_type` or `proof_blob` but does NOT authenticate them: anyone can
/// build a fresh attachment with a different `intent_id` or `proof_type` and a
/// matching commitment. Passing the caller's expected `intent_id` and
/// `intent_type` to [`Self::validate_for_intent`] or [`Self::verify`] makes
/// them refuse an attachment whose claimed `intent_id` or `proof_type` is not
/// the target's (`IntentMismatch` / `MalformedProof`). That comparison is not
/// authentication: a rebuilt attachment claiming the target intent id passes,
/// and `VerifyFn` receives no intent fields. `public_inputs` is not covered by
/// the commitment; its integrity comes from the registered `VerifyFn` proof
/// check.
#[derive(Debug, Clone)]
pub struct IntentProofAttachment {
    /// The intent ID this proof is attached to
    pub intent_id: [u8; 32],
    /// The proof type (must match the intent's expected proof type)
    pub proof_type: u16,
    /// BLAKE3-256 commitment to intent_id, proof_type and the proof blob
    pub proof_commitment: [u8; 32],
    /// The proof blob itself
    pub proof_blob: Vec<u8>,
    /// Public inputs for verification
    pub public_inputs: Vec<[u8; 32]>,
}

impl IntentProofAttachment {
    /// Create a new proof attachment.
    pub fn new(
        intent_id: [u8; 32],
        proof_type: u16,
        proof_blob: Vec<u8>,
        public_inputs: Vec<[u8; 32]>,
    ) -> Self {
        let proof_commitment =
            Self::compute_attachment_commitment(&intent_id, proof_type, &proof_blob);
        Self {
            intent_id,
            proof_type,
            proof_commitment,
            proof_blob,
            public_inputs,
        }
    }

    /// Compute the attachment commitment over intent id, proof type and blob
    /// (RFC-0859 §6.2).
    pub fn compute_attachment_commitment(
        intent_id: &[u8; 32],
        proof_type: u16,
        proof_blob: &[u8],
    ) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(PCE_ATTACHMENT_DOMAIN);
        hasher.update(intent_id);
        hasher.update(&proof_type.to_be_bytes());
        hasher.update(proof_blob);
        *hasher.finalize().as_bytes()
    }

    /// Verify the proof commitment matches intent_id, proof_type and blob.
    pub fn verify_commitment(&self) -> bool {
        let expected =
            Self::compute_attachment_commitment(&self.intent_id, self.proof_type, &self.proof_blob);
        self.proof_commitment == expected
    }

    /// Registry-free structural validation (RFC-0859 §6.2).
    ///
    /// Runs, in order: proof blob is at most `MAX_PROOF_BLOB_SIZE`
    /// (`ProofBlobTooLarge`); commitment matches intent_id, proof_type and blob
    /// (`CommitmentMismatch`); non-empty blob (`MalformedProof`); non-empty
    /// public inputs (`MalformedProof`); at most `MAX_PUBLIC_INPUTS` public
    /// inputs (`MalformedProof`). It does not check `proof_type` registration
    /// or the intent-type mapping.
    pub fn validate_structure(&self) -> Result<(), PceError> {
        if self.proof_blob.len() > MAX_PROOF_BLOB_SIZE {
            return Err(PceError::ProofBlobTooLarge {
                actual: self.proof_blob.len(),
                limit: MAX_PROOF_BLOB_SIZE,
            });
        }
        if !self.verify_commitment() {
            return Err(PceError::CommitmentMismatch);
        }
        if self.proof_blob.is_empty() {
            return Err(PceError::MalformedProof("empty proof_blob".into()));
        }
        if self.public_inputs.is_empty() {
            return Err(PceError::MalformedProof("empty public_inputs".into()));
        }
        if self.public_inputs.len() > MAX_PUBLIC_INPUTS {
            return Err(PceError::MalformedProof(
                "public_inputs exceed MAX_PUBLIC_INPUTS".into(),
            ));
        }
        Ok(())
    }

    /// Validate this attachment against a proof type registry.
    ///
    /// The unregistered-`proof_type` check (`UnsupportedProofType`) runs first,
    /// then [`Self::validate_structure`] in its declared order.
    pub fn validate(&self, registry: &ProofTypeRegistry) -> Result<(), PceError> {
        if !registry.is_registered(self.proof_type) {
            return Err(PceError::UnsupportedProofType(self.proof_type));
        }
        self.validate_structure()
    }

    /// Canonical DCS encoding of the attachment (RFC-0859 §6.3).
    ///
    /// Field ids 1–5 in declared order: `intent_id` (32 raw bytes),
    /// `proof_type` (u16), `proof_commitment` (32 raw bytes), `proof_blob`
    /// (RFC-0127 `Blob`), `public_inputs` (`DVEC<32-byte>`). Refuses an
    /// oversized blob (`ProofBlobTooLarge`) and more than `MAX_PUBLIC_INPUTS`
    /// public inputs (`MalformedProof`). It does not require the unkeyed
    /// commitment to match; `validate_structure` checks it.
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, PceError> {
        if self.proof_blob.len() > MAX_PROOF_BLOB_SIZE {
            return Err(PceError::ProofBlobTooLarge {
                actual: self.proof_blob.len(),
                limit: MAX_PROOF_BLOB_SIZE,
            });
        }
        if self.public_inputs.len() > MAX_PUBLIC_INPUTS {
            return Err(PceError::MalformedProof(
                "public_inputs exceed MAX_PUBLIC_INPUTS".into(),
            ));
        }
        let blob = serialize_blob(&self.proof_blob, MAX_PROOF_BLOB_SIZE)?;
        let mut inputs = Vec::with_capacity(4 + 32 * self.public_inputs.len());
        push_vec32(&mut inputs, &self.public_inputs);
        let mut out = Vec::new();
        push_field(&mut out, 1, &self.intent_id);
        push_field(&mut out, 2, &self.proof_type.to_be_bytes());
        push_field(&mut out, 3, &self.proof_commitment);
        push_field(&mut out, 4, &blob);
        push_field(&mut out, 5, &inputs);
        Ok(out)
    }

    /// Decode a canonical attachment (RFC-0859 §6.3).
    ///
    /// Expects field ids 1–5 in order and refuses unknown or out-of-order
    /// field ids, trailing bytes, truncated fixed fields, a blob length above
    /// `MAX_PROOF_BLOB_SIZE`, and a `public_inputs` count above
    /// `MAX_PUBLIC_INPUTS`. Decoding does not run validation; callers MUST
    /// call [`Self::validate_structure`] or [`Self::validate`].
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, PceError> {
        let mut cursor = Cursor::new(bytes);
        cursor.field_id(1)?;
        let intent_id = cursor.array32()?;
        cursor.field_id(2)?;
        let proof_type = cursor.u16()?;
        cursor.field_id(3)?;
        let proof_commitment = cursor.array32()?;
        cursor.field_id(4)?;
        let proof_blob = cursor.blob(MAX_PROOF_BLOB_SIZE)?;
        cursor.field_id(5)?;
        let public_inputs = cursor.vec32(MAX_PUBLIC_INPUTS)?;
        cursor.finish()?;
        Ok(Self {
            intent_id,
            proof_type,
            proof_commitment,
            proof_blob,
            public_inputs,
        })
    }

    /// Validate this attachment against the intent being processed
    /// (RFC-0859 §6.2).
    ///
    /// Refusal order: `intent_id` differs from `expected_intent_id`
    /// (`IntentMismatch`); `intent_type` is unknown or `proof_type` is not the
    /// type it expects (`MalformedProof`, fail-closed); then [`Self::validate`].
    /// The comparison checks the attachment's *claimed* `intent_id`; the unkeyed
    /// commitment is not authentication, so a rebuilt attachment claiming the
    /// expected id still passes.
    pub fn validate_for_intent(
        &self,
        expected_intent_id: &[u8; 32],
        intent_type: u16,
        registry: &ProofTypeRegistry,
    ) -> Result<(), PceError> {
        if self.intent_id != *expected_intent_id {
            return Err(PceError::IntentMismatch {
                expected: *expected_intent_id,
                actual: self.intent_id,
            });
        }
        validate_proof_type_for_intent(intent_type, self.proof_type)?;
        self.validate(registry)
    }

    /// Verify the proof for the intent being processed using the registry's
    /// verification function.
    ///
    /// Runs [`Self::validate_for_intent`] against `expected_intent_id` and
    /// `intent_type`, then calls the registered `VerifyFn`. There is no
    /// verification path that skips the expected-intent and intent-type
    /// checks. `VerifyFn` receives only `proof_blob` and `public_inputs`, not
    /// `intent_id` or `proof_type`, so proof-level intent binding is not
    /// established here (RFC-0859 §6.2).
    pub fn verify(
        &self,
        expected_intent_id: &[u8; 32],
        intent_type: u16,
        registry: &ProofTypeRegistry,
    ) -> Result<(), PceError> {
        self.validate_for_intent(expected_intent_id, intent_type, registry)?;
        let verify_fn = registry
            .get_verify_fn(self.proof_type)
            .ok_or(PceError::UnsupportedProofType(self.proof_type))?;
        verify_fn(&self.proof_blob, &self.public_inputs)
    }
}

/// Derived metadata for a verified proof (RFC-0859 §4.2).
///
/// A derived view, not a wire record: every field is read from the signed
/// attachment and PCE the pipeline already holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofMetadata {
    /// Claimed proof type from the signed `IntentProofAttachment`
    pub proof_type: u16,
    /// Proof system from the PCE wire record
    pub proof_system: u16,
    /// Circuit model from the PCE wire record
    pub execution_model: u16,
    /// Mission from the embedded DOT envelope
    pub mission_id: [u8; 32],
    /// Logical timestamp from the embedded DOT envelope
    pub logical_timestamp: u64,
}

impl ProofMetadata {
    /// Build the derived view, refusing an attachment built for another intent.
    ///
    /// Compares `attachment.intent_id` to `expected_intent_id` and refuses a
    /// mismatch with `PceError::IntentMismatch { expected, actual }` (the §6.2
    /// order).
    pub fn from_parts(
        attachment: &IntentProofAttachment,
        pce: &ProofCarryingEnvelope,
        expected_intent_id: &[u8; 32],
    ) -> Result<Self, PceError> {
        if attachment.intent_id != *expected_intent_id {
            return Err(PceError::IntentMismatch {
                expected: *expected_intent_id,
                actual: attachment.intent_id,
            });
        }
        Ok(Self {
            proof_type: attachment.proof_type,
            proof_system: pce.proof_system_id,
            execution_model: pce.execution_model,
            mission_id: pce.envelope.mission_id,
            logical_timestamp: pce.envelope.logical_timestamp,
        })
    }
}

/// Validate that a proof type matches the expected type for an intent type.
///
/// Maps intent types to their expected proof types; RFC-0859 §6.2 publishes
/// the mapping and §4.1 defines the proof types. `ProofSubmission` (`0x0005`)
/// accepts any allocated standard `ProofType` (`0x0001..=0x0008`); every other
/// intent type keeps its single expected type. `ProofTypeValue::Custom` has no
/// allocated semantics and is refused for every intent type.
pub fn validate_proof_type_for_intent(intent_type: u16, proof_type: u16) -> Result<(), PceError> {
    if intent_type == 0x0005 {
        if (0x0001..=0x0008).contains(&proof_type) {
            return Ok(());
        }
        return Err(PceError::MalformedProof(format!(
            "proof submission expects an allocated standard proof type, got {proof_type:#06x}"
        )));
    }
    let Some(expected) = expected_proof_type(intent_type) else {
        return Err(PceError::MalformedProof(format!(
            "unknown intent type {intent_type:#06x}"
        )));
    };
    if (0x0001..=0x0008).contains(&proof_type) && expected == proof_type {
        Ok(())
    } else {
        Err(PceError::MalformedProof(format!(
            "intent type {:#06x} expects proof type {:#06x}, got {:#06x}",
            intent_type, expected, proof_type
        )))
    }
}

/// Get the expected proof type for a given intent type.
///
/// Shipped intent-type-to-proof-type mapping; RFC-0859 §6.2 publishes it and
/// §4.1 defines the proof types. An unrecognized intent type returns `None`
/// and is refused by [`validate_proof_type_for_intent`] (fail-closed).
fn expected_proof_type(intent_type: u16) -> Option<u16> {
    match intent_type {
        0x0001 => Some(ProofType::InferenceProof as u16), // Transaction → Inference
        0x0002 => Some(ProofType::MissionExecutionProof as u16), // MissionCommand → Execution
        0x0003 => Some(ProofType::InferenceProof as u16), // AIExecution → Inference
        0x0004 => Some(ProofType::ValidatorAttestation as u16), // ConsensusVote → Attestation
        // ProofSubmission (0x0005) accepts any allocated standard proof type
        // and is handled in `validate_proof_type_for_intent`.
        0x0006 => Some(ProofType::StateTransitionProof as u16), // ResourceLease → State
        0x0007 => Some(ProofType::MembershipProof as u16),      // GovernanceProposal → Membership
        0x0008 => Some(ProofType::RelayProof as u16),           // RelayCommitment → Relay
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -- ProofTypeRegistry tests --

    /// A verifier that accepts, for tests that need a registered type.
    ///
    /// This lives in the test module on purpose. The stub it replaces was
    /// reachable through `Default`, so the fact that nothing was actually
    /// verified was invisible at every call site; a test-local verifier makes
    /// it visible in the test that wants it.
    fn accepting_verify(_blob: &[u8], _inputs: &[[u8; 32]]) -> Result<(), PceError> {
        Ok(())
    }

    /// A verifier that refuses, for tests that need a registered type which
    /// does not accept.
    fn refusing_verify(_blob: &[u8], _inputs: &[[u8; 32]]) -> Result<(), PceError> {
        Err(PceError::MalformedProof("test verifier refused".into()))
    }

    /// Register one standard proof type against a verifier the test names.
    fn registry_with(proof_type: ProofType, verify_fn: VerifyFn) -> ProofTypeRegistry {
        let mut reg = ProofTypeRegistry::new();
        reg.register(ProofTypeEntry {
            proof_type: ProofTypeValue::Standard(proof_type),
            name: "Test Proof",
            verify_fn,
        });
        reg
    }

    /// A default registry must verify nothing.
    ///
    /// It used to pre-register all eight standard proof types against a stub
    /// that returned `Ok` for anything, so `default().verify(att)` succeeded
    /// for every proof. This is the property that had to become false.
    #[test]
    fn default_registry_verifies_nothing() {
        let reg = ProofTypeRegistry::default();
        assert_eq!(reg.len(), 0);
        assert!(!reg.is_registered(ProofType::InferenceProof as u16));

        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(
            att.validate(&reg).is_err(),
            "an empty registry must not validate a proof"
        );
        assert!(
            att.verify(&[0xAA; 32], 0x0001, &reg).is_err(),
            "an empty registry must not verify a proof"
        );
    }

    #[test]
    fn test_registry_lookup() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let entry = reg.lookup(ProofType::InferenceProof as u16).unwrap();
        assert_eq!(entry.name, "Test Proof");
    }

    #[test]
    fn test_registry_custom_type() {
        let mut reg = ProofTypeRegistry::default();
        reg.register(ProofTypeEntry {
            proof_type: ProofTypeValue::Custom(0x8001),
            name: "Custom Proof",
            verify_fn: accepting_verify,
        });
        assert!(reg.is_registered(0x8001));
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn test_registry_get_verify_fn() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        assert!(reg
            .get_verify_fn(ProofType::InferenceProof as u16)
            .is_some());
        assert!(reg.get_verify_fn(0x0099).is_none());
    }

    /// The registered verifier is actually consulted, in both directions.
    ///
    /// The old suite could not tell a registry that ran a verifier from one
    /// that returned `Ok` unconditionally, because the only verifier it ever
    /// had accepted everything. These two are what make the difference
    /// observable: same registry shape, opposite outcomes.
    #[test]
    fn registered_verifier_decides_the_outcome() {
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );

        let accepting = registry_with(ProofType::InferenceProof, accepting_verify);
        assert!(att.verify(&[0xAA; 32], 0x0001, &accepting).is_ok());

        let refusing = registry_with(ProofType::InferenceProof, refusing_verify);
        assert!(
            att.verify(&[0xAA; 32], 0x0001, &refusing).is_err(),
            "a registered verifier that refuses must decide the outcome"
        );
    }

    // -- ProofTypeValue tests --

    #[test]
    fn test_proof_type_value_standard() {
        let val = ProofTypeValue::from_u16(0x0001);
        assert_eq!(val, ProofTypeValue::Standard(ProofType::InferenceProof));
        assert_eq!(val.as_u16(), 0x0001);
    }

    #[test]
    fn test_proof_type_value_custom() {
        let val = ProofTypeValue::from_u16(0x8001);
        assert_eq!(val, ProofTypeValue::Custom(0x8001));
        assert_eq!(val.as_u16(), 0x8001);
    }

    // -- IntentProofAttachment tests --

    #[test]
    fn test_attachment_new() {
        let blob = vec![1, 2, 3];
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            blob.clone(),
            vec![[0xBB; 32]],
        );
        assert_eq!(att.intent_id, [0xAA; 32]);
        assert_eq!(att.proof_type, ProofType::InferenceProof as u16);
        assert_eq!(
            att.proof_commitment,
            IntentProofAttachment::compute_attachment_commitment(
                &[0xAA; 32],
                ProofType::InferenceProof as u16,
                &blob
            )
        );
    }

    #[test]
    fn test_attachment_commitment_binds_intent_id_and_proof_type() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );

        let mut other_intent = att.clone();
        other_intent.intent_id = [0xAB; 32];
        assert!(!other_intent.verify_commitment());
        assert!(matches!(
            other_intent.validate(&reg),
            Err(PceError::CommitmentMismatch)
        ));

        let mut both = registry_with(ProofType::InferenceProof, accepting_verify);
        both.register(ProofTypeEntry {
            proof_type: ProofTypeValue::Standard(ProofType::RelayProof),
            name: "Relay",
            verify_fn: accepting_verify,
        });
        assert!(att.validate(&both).is_ok());
        let mut other_type = att.clone();
        other_type.proof_type = ProofType::RelayProof as u16;
        assert!(!other_type.verify_commitment());
        assert!(matches!(
            other_type.validate(&both),
            Err(PceError::CommitmentMismatch)
        ));
    }

    #[test]
    fn test_attachment_validate_rejects_oversized_blob() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![0u8; MAX_PROOF_BLOB_SIZE + 1],
            vec![[0xBB; 32]],
        );
        assert!(matches!(
            att.validate(&reg),
            Err(PceError::ProofBlobTooLarge { .. })
        ));
    }

    #[test]
    fn test_attachment_validate_for_intent_checks_mapping() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        // Transaction (0x0001) expects InferenceProof (0x0001).
        assert!(att.validate_for_intent(&[0xAA; 32], 0x0001, &reg).is_ok());
        // ConsensusVote (0x0004) expects ValidatorAttestation (0x0005).
        assert!(matches!(
            att.validate_for_intent(&[0xAA; 32], 0x0004, &reg),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_attachment_validate_for_intent_rejects_transplant_with_recomputed_commitment() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let blob = vec![1, 2, 3];
        let inputs = vec![[0xBB; 32]];

        // An attacker holding a valid (blob, inputs) for intent 0xAA rebuilds
        // the attachment for intent 0xAB with a matching recomputed
        // commitment. The checksum alone accepts it; the expected-intent-id
        // comparison refuses it for intent 0xAA.
        let transplanted = IntentProofAttachment::new(
            [0xAB; 32],
            ProofType::InferenceProof as u16,
            blob.clone(),
            inputs.clone(),
        );
        assert!(transplanted.verify_commitment());
        assert!(matches!(
            transplanted.validate_for_intent(&[0xAA; 32], 0x0001, &reg),
            Err(PceError::IntentMismatch { expected, actual })
                if expected == [0xAA; 32] && actual == [0xAB; 32]
        ));
        assert!(matches!(
            transplanted.verify(&[0xAA; 32], 0x0001, &reg),
            Err(PceError::IntentMismatch { .. })
        ));

        // Recomputing the commitment with a different proof_type does not move
        // the attachment to an intent type that expects a different type.
        let mut both = registry_with(ProofType::InferenceProof, accepting_verify);
        both.register(ProofTypeEntry {
            proof_type: ProofTypeValue::Standard(ProofType::RelayProof),
            name: "Relay",
            verify_fn: accepting_verify,
        });
        let retyped =
            IntentProofAttachment::new([0xAA; 32], ProofType::RelayProof as u16, blob, inputs);
        assert!(retyped.verify_commitment());
        assert!(matches!(
            retyped.validate_for_intent(&[0xAA; 32], 0x0001, &both),
            Err(PceError::MalformedProof(_))
        ));

        // A rebuilt attachment claiming the target intent id passes the
        // claimed-id comparison: the check is not authentication (§6.2).
        let rebuilt_for_target = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(rebuilt_for_target.verify_commitment());
        assert!(rebuilt_for_target
            .validate_for_intent(&[0xAA; 32], 0x0001, &reg)
            .is_ok());
    }

    #[test]
    fn test_attachment_validate_for_intent_reports_intent_mismatch_first() {
        // RFC-0859 §6.2 fixes the refusal order: intent_id comparison first,
        // then the intent-type mapping, then validate(registry). Each
        // attachment below also fails a later check, so moving the intent-id
        // check after either one changes the returned variant.
        let empty_registry = ProofTypeRegistry::default();
        let att = IntentProofAttachment::new(
            [0xAB; 32],
            ProofType::RelayProof as u16, // unregistered and wrong for 0x0001
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(matches!(
            att.validate_for_intent(&[0xAA; 32], 0x0001, &empty_registry),
            Err(PceError::IntentMismatch { .. })
        ));
        // Unknown intent_type would return MalformedProof for a matching id.
        assert!(matches!(
            att.validate_for_intent(&[0xAA; 32], 0xFFFF, &empty_registry),
            Err(PceError::IntentMismatch { .. })
        ));
        // A bad commitment would return CommitmentMismatch for a matching id.
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let mut bad_commitment = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        bad_commitment.proof_commitment = [0x00; 32];
        assert!(matches!(
            bad_commitment.validate_for_intent(&[0xAA; 32], 0x0001, &reg),
            Err(PceError::CommitmentMismatch)
        ));
        // Wrong intent id with a matching proof type still reports the intent
        // mismatch before validate's UnsupportedProofType.
        let matching_type = IntentProofAttachment::new(
            [0xAB; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(matches!(
            matching_type.validate_for_intent(&[0xAA; 32], 0x0001, &empty_registry),
            Err(PceError::IntentMismatch { .. })
        ));
    }

    #[test]
    fn test_attachment_validate_for_intent_rejects_unknown_intent_type() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        // The pre-fix default mapping would have accepted an attachment typed
        // StateTransitionProof (0x0008) for any unknown intent type.
        let state_att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::StateTransitionProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        for unknown in [0x0000u16, 0x0009, 0xFFFF] {
            assert!(matches!(
                att.validate_for_intent(&[0xAA; 32], unknown, &reg),
                Err(PceError::MalformedProof(_))
            ));
            assert!(matches!(
                state_att.validate_for_intent(&[0xAA; 32], unknown, &reg),
                Err(PceError::MalformedProof(_))
            ));
        }
    }

    #[test]
    fn test_attachment_commitment_concrete_vector() {
        // Fixed vector pinning the domain tag and field order (RFC-0859
        // §Test Vectors). Removing or changing the domain tag changes this
        // digest, so domain separation cannot regress silently.
        let blob: Vec<u8> = (0..=255u8).collect();
        let commitment = IntentProofAttachment::compute_attachment_commitment(
            &[0x77u8; 32],
            ProofType::InferenceProof as u16,
            &blob,
        );
        let hex: String = commitment.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "329f562e39391fe2ea4855b6c1f6f05c8147a86f7b7279eca0b03b45e123626f"
        );
    }

    #[test]
    fn test_attachment_verify_commitment() {
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(att.verify_commitment());
    }

    #[test]
    fn test_attachment_verify_commitment_tampered() {
        let mut att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        att.proof_commitment = [0xFF; 32];
        assert!(!att.verify_commitment());
    }

    #[test]
    fn test_attachment_validate_ok() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(att.validate(&reg).is_ok());
    }

    #[test]
    fn test_attachment_validate_unsupported_type() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            0x0099, // unsupported
            vec![1, 2, 3],
            vec![[0xBB; 32]],
        );
        assert!(matches!(
            att.validate(&reg),
            Err(PceError::UnsupportedProofType(0x0099))
        ));
    }

    #[test]
    fn test_attachment_validate_empty_blob() {
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        let att = IntentProofAttachment::new(
            [0xAA; 32],
            ProofType::InferenceProof as u16,
            vec![],
            vec![[0xBB; 32]],
        );
        assert!(att.validate(&reg).is_err());
    }

    // -- Proof type for intent validation tests --

    #[test]
    fn test_validate_proof_type_for_intent_valid() {
        // Transaction (0x0001) expects InferenceProof (0x0001)
        assert!(validate_proof_type_for_intent(0x0001, ProofType::InferenceProof as u16).is_ok());
    }

    #[test]
    fn test_validate_proof_type_for_intent_mismatch() {
        // Transaction (0x0001) does NOT expect RelayProof (0x0004)
        assert!(validate_proof_type_for_intent(0x0001, ProofType::RelayProof as u16).is_err());
    }

    #[test]
    fn test_validate_proof_type_all_intent_types() {
        // Pin the RFC-0859 §6.2 mapping table against concrete values so a
        // drift in any entry fails here rather than comparing the function to
        // itself.
        let table = [
            (0x0001u16, ProofType::InferenceProof as u16),
            (0x0002, ProofType::MissionExecutionProof as u16),
            (0x0003, ProofType::InferenceProof as u16),
            (0x0004, ProofType::ValidatorAttestation as u16),
            (0x0006, ProofType::StateTransitionProof as u16),
            (0x0007, ProofType::MembershipProof as u16),
            (0x0008, ProofType::RelayProof as u16),
        ];
        for (intent_type, proof_type) in table {
            assert_eq!(expected_proof_type(intent_type), Some(proof_type));
            assert!(
                validate_proof_type_for_intent(intent_type, proof_type).is_ok(),
                "intent type {:#06x} should map to proof type {:#06x}",
                intent_type,
                proof_type
            );
        }
        // ProofSubmission (0x0005) has no single expected type; it accepts
        // any allocated standard proof type (0x0001..=0x0008).
        assert_eq!(expected_proof_type(0x0005), None);
        for proof_type in 0x0001u16..=0x0008 {
            assert!(
                validate_proof_type_for_intent(0x0005, proof_type).is_ok(),
                "ProofSubmission should accept standard proof type {proof_type:#06x}"
            );
        }
        // Every other intent type refuses a proof type other than its own.
        for (intent_type, proof_type) in table {
            for other in 0x0001u16..=0x0008 {
                if other != proof_type {
                    assert!(
                        matches!(
                            validate_proof_type_for_intent(intent_type, other),
                            Err(PceError::MalformedProof(_))
                        ),
                        "intent {intent_type:#06x} must refuse proof type {other:#06x}"
                    );
                }
            }
        }
        // ProofSubmission refuses an unallocated/Custom proof type.
        for proof_type in [0x0000u16, 0x0009, 0x00FF, 0x8001, 0xFFFF] {
            assert!(
                matches!(
                    validate_proof_type_for_intent(0x0005, proof_type),
                    Err(PceError::MalformedProof(_))
                ),
                "ProofSubmission must refuse non-standard proof type {proof_type:#06x}"
            );
        }
        // Custom is refused for every intent type.
        for intent_type in 0x0001u16..=0x0008 {
            assert!(matches!(
                validate_proof_type_for_intent(intent_type, 0xFFFF),
                Err(PceError::MalformedProof(_))
            ));
        }
    }

    #[test]
    fn test_expected_proof_type_unknown() {
        // Unknown intent types map to nothing and are refused (fail-closed).
        assert_eq!(expected_proof_type(0x0099), None);
        assert!(matches!(
            validate_proof_type_for_intent(0x0099, ProofType::StateTransitionProof as u16),
            Err(PceError::MalformedProof(_))
        ));
    }

    // -- §6.3 canonical attachment codec --

    fn codec_vector_attachment() -> IntentProofAttachment {
        let proof_blob: Vec<u8> = (0u8..=255).collect();
        IntentProofAttachment::new(
            [0x77; 32],
            ProofType::InferenceProof as u16,
            proof_blob,
            vec![[0xAA; 32], [0xBB; 32]],
        )
    }

    #[test]
    fn test_attachment_canonical_codec_round_trip() {
        let att = codec_vector_attachment();
        assert_eq!(
            hex_string(&att.proof_commitment),
            "329f562e39391fe2ea4855b6c1f6f05c8147a86f7b7279eca0b03b45e123626f"
        );
        let encoded = att.to_canonical_dcs_bytes().unwrap();
        // 36 + 6 + 36 + 264 + 72 bytes.
        assert_eq!(encoded.len(), 414);
        // Field 1 intent_id, field 2 proof_type, field 3 commitment.
        assert_eq!(&encoded[0..4], &1u32.to_be_bytes());
        assert_eq!(&encoded[4..36], &[0x77u8; 32]);
        assert_eq!(&encoded[36..40], &2u32.to_be_bytes());
        assert_eq!(&encoded[40..42], &0x0001u16.to_be_bytes());
        assert_eq!(&encoded[42..46], &3u32.to_be_bytes());
        assert_eq!(&encoded[46..78], &att.proof_commitment);
        // Field 4 blob id, length and first bytes.
        assert_eq!(&encoded[78..82], &4u32.to_be_bytes());
        assert_eq!(&encoded[82..86], &256u32.to_be_bytes());
        assert_eq!(encoded[86], 0x00);
        assert_eq!(encoded[341], 0xFF);
        // Field 5 public inputs: id, count, two leaves.
        assert_eq!(&encoded[342..346], &5u32.to_be_bytes());
        assert_eq!(&encoded[346..350], &2u32.to_be_bytes());
        assert_eq!(&encoded[350..382], &[0xAAu8; 32]);
        assert_eq!(&encoded[382..414], &[0xBBu8; 32]);

        let decoded = IntentProofAttachment::from_canonical_dcs_bytes(&encoded).unwrap();
        assert_eq!(decoded.intent_id, att.intent_id);
        assert_eq!(decoded.proof_type, att.proof_type);
        assert_eq!(decoded.proof_commitment, att.proof_commitment);
        assert_eq!(decoded.proof_blob, att.proof_blob);
        assert_eq!(decoded.public_inputs, att.public_inputs);
    }

    fn hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn test_attachment_codec_encoder_refusals() {
        let mut att = codec_vector_attachment();
        att.proof_blob = vec![0u8; MAX_PROOF_BLOB_SIZE + 1];
        assert!(matches!(
            att.to_canonical_dcs_bytes(),
            Err(PceError::ProofBlobTooLarge { limit, .. }) if limit == MAX_PROOF_BLOB_SIZE
        ));

        let mut att = codec_vector_attachment();
        att.public_inputs = vec![[0u8; 32]; MAX_PUBLIC_INPUTS + 1];
        assert!(matches!(
            att.to_canonical_dcs_bytes(),
            Err(PceError::MalformedProof(m)) if m == "public_inputs exceed MAX_PUBLIC_INPUTS"
        ));

        // Encoding does not require the unkeyed commitment to match.
        let mut att = codec_vector_attachment();
        att.proof_commitment = [0xEE; 32];
        assert!(att.to_canonical_dcs_bytes().is_ok());
    }

    #[test]
    fn test_attachment_codec_decoder_refusals() {
        let encoded = codec_vector_attachment().to_canonical_dcs_bytes().unwrap();

        // Trailing byte.
        let mut trailing = encoded.clone();
        trailing.push(0x00);
        assert!(matches!(
            IntentProofAttachment::from_canonical_dcs_bytes(&trailing),
            Err(PceError::MalformedProof(_))
        ));

        // Out-of-order field id: field 2's id -> 3.
        let mut wrong_id = encoded.clone();
        wrong_id[39] = 3;
        assert!(matches!(
            IntentProofAttachment::from_canonical_dcs_bytes(&wrong_id),
            Err(PceError::MalformedProof(_))
        ));

        // Declared blob length above MAX_PROOF_BLOB_SIZE.
        let mut oversized = encoded.clone();
        oversized[82..86].copy_from_slice(&((MAX_PROOF_BLOB_SIZE as u32) + 1).to_be_bytes());
        assert!(matches!(
            IntentProofAttachment::from_canonical_dcs_bytes(&oversized),
            Err(PceError::ProofBlobTooLarge { limit, .. }) if limit == MAX_PROOF_BLOB_SIZE
        ));

        // Public inputs count above MAX_PUBLIC_INPUTS.
        let mut too_many = encoded.clone();
        too_many[346..350].copy_from_slice(&((MAX_PUBLIC_INPUTS as u32) + 1).to_be_bytes());
        assert!(matches!(
            IntentProofAttachment::from_canonical_dcs_bytes(&too_many),
            Err(PceError::MalformedProof(_))
        ));

        // Truncated fixed field.
        assert!(matches!(
            IntentProofAttachment::from_canonical_dcs_bytes(&encoded[..30]),
            Err(PceError::MalformedProof(_))
        ));

        // Decoding does not run validate: a mismatching commitment still
        // decodes.
        let mut bad_commitment = encoded.clone();
        bad_commitment[46] ^= 0xFF;
        let decoded = IntentProofAttachment::from_canonical_dcs_bytes(&bad_commitment)
            .expect("decode does not validate the commitment");
        assert!(!decoded.verify_commitment());
    }

    #[test]
    fn test_validate_structure_order_and_bounds() {
        let att = codec_vector_attachment();
        assert!(att.validate_structure().is_ok());

        // Commitment mismatch comes before empty blob/public-input checks.
        let mut wrong_commitment = codec_vector_attachment();
        wrong_commitment.proof_commitment = [0xEE; 32];
        wrong_commitment.proof_blob = vec![];
        wrong_commitment.public_inputs = vec![];
        assert!(matches!(
            wrong_commitment.validate_structure(),
            Err(PceError::CommitmentMismatch)
        ));

        // Empty blob.
        let mut empty_blob = codec_vector_attachment();
        empty_blob.proof_blob = vec![];
        empty_blob.proof_commitment = IntentProofAttachment::compute_attachment_commitment(
            &empty_blob.intent_id,
            empty_blob.proof_type,
            &[],
        );
        assert!(matches!(
            empty_blob.validate_structure(),
            Err(PceError::MalformedProof(m)) if m == "empty proof_blob"
        ));

        // Empty public inputs.
        let mut empty_inputs = codec_vector_attachment();
        empty_inputs.public_inputs = vec![];
        assert!(matches!(
            empty_inputs.validate_structure(),
            Err(PceError::MalformedProof(m)) if m == "empty public_inputs"
        ));

        // Too many public inputs.
        let mut too_many = codec_vector_attachment();
        too_many.public_inputs = vec![[0u8; 32]; MAX_PUBLIC_INPUTS + 1];
        assert!(matches!(
            too_many.validate_structure(),
            Err(PceError::MalformedProof(m)) if m == "public_inputs exceed MAX_PUBLIC_INPUTS"
        ));

        // validate(registry) checks registration first, then validate_structure.
        let empty_registry = ProofTypeRegistry::new();
        let att = codec_vector_attachment();
        assert!(matches!(
            att.validate(&empty_registry),
            Err(PceError::UnsupportedProofType(0x0001))
        ));
        let reg = registry_with(ProofType::InferenceProof, accepting_verify);
        assert!(att.validate(&reg).is_ok());
        let mut wrong_commitment = codec_vector_attachment();
        wrong_commitment.proof_commitment = [0xEE; 32];
        assert!(matches!(
            wrong_commitment.validate(&reg),
            Err(PceError::CommitmentMismatch)
        ));
    }

    #[test]
    fn test_proof_metadata_from_parts() {
        use crate::dot::envelope::{DeterministicEnvelope, MessageType};
        use crate::dot::pce::envelope::ProofCarryingEnvelope;
        use crate::dot::pce::proof_type::{ProofCircuitModel, ProofSystemId};

        let att = codec_vector_attachment();
        let pce = ProofCarryingEnvelope::new(
            DeterministicEnvelope {
                version: 1,
                network_id: 1,
                message_type: MessageType::Message as u16,
                envelope_id: [1u8; 32],
                mission_id: [0x55; 32],
                source_peer: [2u8; 32],
                origin_gateway: [3u8; 32],
                logical_timestamp: 1000,
                ttl_hops: 10,
                payload_hash: [4u8; 32],
                route_trace_root: [0u8; 32],
                flags: 0,
                signature: [0u8; 64],
            },
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            vec![1, 2, 3],
        )
        .unwrap();

        let metadata = ProofMetadata::from_parts(&att, &pce, &[0x77; 32]).unwrap();
        assert_eq!(metadata.proof_type, 0x0001);
        assert_eq!(metadata.proof_system, ProofSystemId::STWO.as_u16());
        assert_eq!(metadata.execution_model, ProofCircuitModel::AIR.as_u16());
        assert_eq!(metadata.mission_id, [0x55; 32]);
        assert_eq!(metadata.logical_timestamp, 1000);

        assert!(matches!(
            ProofMetadata::from_parts(&att, &pce, &[0x78; 32]),
            Err(PceError::IntentMismatch { expected, actual })
                if expected == [0x78; 32] && actual == [0x77; 32]
        ));
    }
}
