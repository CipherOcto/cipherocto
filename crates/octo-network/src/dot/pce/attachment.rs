//! Proof Type Registry and Attachment Protocol (RFC-0859 §4, §6)
//!
//! Maps proof types to verification functions and defines how proofs
//! attach to DOM intents.

use std::collections::BTreeMap;

use crate::dot::pce::proof_type::{ProofType, ProofTypeValue};
use crate::dot::pce::{PceError, MAX_PROOF_BLOB_SIZE};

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
/// An `IntentProofAttachment` binds a proof to a specific intent and proof
/// type through `proof_commitment`:
/// `BLAKE3-256("cipherocto/pce/attachment/v1" || intent_id ||
/// proof_type_be16 || proof_blob)`. Changing `intent_id` or `proof_type`
/// therefore fails [`Self::verify_commitment`] and [`Self::validate`] returns
/// `CommitmentMismatch`; [`Self::validate_for_intent`] additionally checks
/// that `proof_type` is the type the caller's intent type expects.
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

    /// Validate this attachment against a proof type registry.
    ///
    /// Checks:
    /// 1. Proof type is registered
    /// 2. Proof blob is at most `MAX_PROOF_BLOB_SIZE` (1 MiB)
    /// 3. Proof commitment matches intent_id, proof_type and blob
    /// 4. Proof blob is non-empty
    /// 5. Public inputs are non-empty
    pub fn validate(&self, registry: &ProofTypeRegistry) -> Result<(), PceError> {
        if !registry.is_registered(self.proof_type) {
            return Err(PceError::UnsupportedProofType(self.proof_type));
        }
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
        Ok(())
    }

    /// Validate this attachment for an intent type (RFC-0859 §6.2).
    ///
    /// Checks that `proof_type` is the type `intent_type` expects
    /// ([`validate_proof_type_for_intent`]), then runs
    /// [`Self::validate`].
    pub fn validate_for_intent(
        &self,
        intent_type: u16,
        registry: &ProofTypeRegistry,
    ) -> Result<(), PceError> {
        validate_proof_type_for_intent(intent_type, self.proof_type)?;
        self.validate(registry)
    }

    /// Verify the proof using the registry's verification function.
    pub fn verify(&self, registry: &ProofTypeRegistry) -> Result<(), PceError> {
        self.validate(registry)?;
        let verify_fn = registry
            .get_verify_fn(self.proof_type)
            .ok_or(PceError::UnsupportedProofType(self.proof_type))?;
        verify_fn(&self.proof_blob, &self.public_inputs)
    }
}

/// Validate that a proof type matches the expected type for an intent type.
///
/// Maps intent types to their expected proof types; RFC-0859 §6.2 publishes
/// the shipped mapping and §4.1 defines the proof types.
pub fn validate_proof_type_for_intent(intent_type: u16, proof_type: u16) -> Result<(), PceError> {
    let expected = expected_proof_type(intent_type);
    if expected != proof_type {
        return Err(PceError::MalformedProof(format!(
            "intent type {:#06x} expects proof type {:#06x}, got {:#06x}",
            intent_type, expected, proof_type
        )));
    }
    Ok(())
}

/// Get the expected proof type for a given intent type.
///
/// Shipped intent-type-to-proof-type mapping; RFC-0859 §6.2 publishes it and
/// §4.1 defines the proof types.
fn expected_proof_type(intent_type: u16) -> u16 {
    match intent_type {
        0x0001 => ProofType::InferenceProof as u16, // Transaction → Inference
        0x0002 => ProofType::MissionExecutionProof as u16, // MissionCommand → Execution
        0x0003 => ProofType::InferenceProof as u16, // AIExecution → Inference
        0x0004 => ProofType::ValidatorAttestation as u16, // ConsensusVote → Attestation
        0x0005 => ProofType::AggregatedProof as u16, // ProofSubmission → Aggregated
        0x0006 => ProofType::StateTransitionProof as u16, // ResourceLease → State
        0x0007 => ProofType::MembershipProof as u16, // GovernanceProposal → Membership
        0x0008 => ProofType::RelayProof as u16,     // RelayCommitment → Relay
        _ => ProofType::StateTransitionProof as u16, // Default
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
            att.verify(&reg).is_err(),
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
        assert!(att.verify(&accepting).is_ok());

        let refusing = registry_with(ProofType::InferenceProof, refusing_verify);
        assert!(
            att.verify(&refusing).is_err(),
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
        assert!(att.validate_for_intent(0x0001, &reg).is_ok());
        // ConsensusVote (0x0004) expects ValidatorAttestation (0x0005).
        assert!(matches!(
            att.validate_for_intent(0x0004, &reg),
            Err(PceError::MalformedProof(_))
        ));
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
        // All 8 intent types should have a mapping
        for intent_type in 1..=8u16 {
            assert!(
                validate_proof_type_for_intent(intent_type, expected_proof_type(intent_type))
                    .is_ok(),
                "intent type {:#06x} should map to a proof type",
                intent_type
            );
        }
    }

    #[test]
    fn test_expected_proof_type_unknown() {
        // Unknown intent type maps to StateTransitionProof
        assert_eq!(
            expected_proof_type(0x0099),
            ProofType::StateTransitionProof as u16
        );
    }
}
