//! Proof-Carrying Envelopes (PCE) — RFC-0859
//!
//! Extends DOT envelopes with zero-knowledge proof attachment,
//! deterministic verification, and recursive aggregation.

pub mod aggregate;
pub mod attachment;
pub mod backend;
pub mod dcs;
pub mod envelope;
pub mod error;
pub mod policy;
pub mod proof_type;
pub mod registry;
pub mod verify;
pub mod vk;
pub mod vk_acquisition;
pub mod vk_context;
pub mod vk_fetch;
pub mod vk_retention;

pub use aggregate::{
    aggregate_proofs, verify_aggregated, AggregatedProof, PCE_TOP_LEVEL_AGGREGATE_PARENT,
};
pub use attachment::{IntentProofAttachment, ProofMetadata, ProofTypeEntry, ProofTypeRegistry};
pub use backend::{PceBackend, PceStatement};
pub use dcs::serialize_blob;
pub use envelope::ProofCarryingEnvelope;
pub use error::PceError;
pub use policy::MissionProofPolicy;
pub use proof_type::{
    capabilities, ProofCircuitModel, ProofSystemCapabilities, ProofSystemId, ProofType,
    ProofTypeValue, VerificationResult,
};
pub use registry::{VerifierEntry, VerifierRegistry};
pub use verify::{compute_merkle_root, verify_pce};
pub use vk::{
    compute_vk_root, is_valid_stwo_verification_key, resolve_vk_manifest,
    validate_vk_manifest_individually, vk_signing_public_key, vk_signing_seed, AcceptedVkManifest,
    IndividuallyValidManifest, ResolvedVk, VkError, VkInclusionProof, VkManifest, VkRecord,
    VkRecordState, VkThresholdManifest, MAX_STWO_PROGRAM_WORDS, MAX_VERIFICATION_KEY_SIZE,
    MAX_VK_FORMAT_V1_MANIFEST_LEN, MAX_VK_MANIFEST_LEN, MAX_VK_RECORDS,
    MAX_VK_THRESHOLD_MANIFEST_LEN, VK_MANIFEST_V2_SIGNING_DOMAIN, VK_THRESHOLD_MANIFEST_VERSION,
};
pub use vk_acquisition::{
    acquire_manifest_chain, AcceptedChainEntry, AcquisitionStartLimiter, ChainFetchContext,
    ChainFetchError, ChainFetchOutcome, ChainFetchStatus, ReceivedManifest, VkFetchTransport,
};
pub use vk_context::{
    compute_mission_hash, derive_creator_peer_id, validate_vk_signing_context,
    ProvisionedVkAuthority, ValidatedVkSigningContext, VkContextError, VkSigningContext,
    MAX_VK_SIGNERS, MAX_VK_SIGNING_CONTEXT_LEN, VK_SIGNING_CONTEXT_DOMAIN,
    VK_SIGNING_CONTEXT_VERSION,
};
pub use vk_fetch::{
    build_manifest_reply_gossip_object, validate_fetch_gossip_object, VkFetchConfigError,
    VkFetchResponder, VkManifestFetch, MAX_CHAIN_FETCH, VK_MANIFEST_FETCH_VERSION,
};
pub use vk_retention::{
    MissionKey, RetainedChain, RetainedManifest, RetentionOutcome, VkRetentionError,
    VkRetentionStore, MAX_RETAINED_WINDOW_BYTES, VK_MANIFEST_RETENTION_DEPTH,
    VK_REVOCATION_PROPAGATION_SLA_EPOCHS,
};

/// PCE protocol version (bumped for the v2 canonical wire record).
pub const PCE_PROTOCOL_VERSION: u16 = 2;

/// Maximum proof blob size (16 MiB, RFC-0859 §2.2).
pub const MAX_PROOF_BLOB_SIZE: usize = 16_777_216;

/// Maximum public inputs accepted by a PCE or an attachment (RFC-0859 §2.2).
pub const MAX_PUBLIC_INPUTS: usize = 1024;

/// Maximum number of inner proofs in one aggregation.
pub const MAX_AGGREGATION_PROOFS: usize = 1024;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot::envelope::{DeterministicEnvelope, MessageType};
    use ed25519_dalek::{Signer, SigningKey};

    fn make_envelope(source_peer: [u8; 32], mission_id: [u8; 32]) -> DeterministicEnvelope {
        DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [1u8; 32],
            mission_id,
            source_peer,
            origin_gateway: [3u8; 32],
            logical_timestamp: 1000,
            ttl_hops: 10,
            payload_hash: [4u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        }
    }

    fn make_signed_pce(
        model: ProofCircuitModel,
        system: ProofSystemId,
        parent: Option<[u8; 32]>,
        public_inputs: &[[u8; 32]],
    ) -> (ProofCarryingEnvelope, [u8; 32]) {
        let sk = SigningKey::from_bytes(&[0x21u8; 32]);
        let mission_id = [0x55u8; 32];
        let envelope = make_envelope(sk.verifying_key().to_bytes(), mission_id);
        let mut pce =
            ProofCarryingEnvelope::new(envelope, system, model, vec![1, 2, 3, 4, 5]).unwrap();
        if let Some(p) = parent {
            pce.parent_proof_commitment = Some(p);
        }
        let mut leaves = Vec::with_capacity(public_inputs.len() + 1);
        leaves.push(pce.binding_leaf());
        leaves.extend_from_slice(public_inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();
        (pce, mission_id)
    }

    fn policy(mission_id: [u8; 32], system: ProofSystemId) -> MissionProofPolicy {
        MissionProofPolicy {
            network_id: 1,
            mission_id,
            allowed_proof_systems: vec![system.as_u16()],
            required_proof_types: Vec::new(),
            require_aggregation: false,
            max_proof_age: 1000,
        }
    }

    #[test]
    fn test_pce_constants() {
        assert_eq!(PCE_PROTOCOL_VERSION, 2);
        assert_eq!(MAX_PROOF_BLOB_SIZE, 16_777_216);
        assert_eq!(MAX_PUBLIC_INPUTS, 1024);
        assert_eq!(MAX_AGGREGATION_PROOFS, 1024);
    }

    #[test]
    fn test_pce_full_pipeline() {
        let public_inputs = vec![[0xAAu8; 32], [0xBBu8; 32]];
        let (pce, mission_id) = make_signed_pce(
            ProofCircuitModel::AIR,
            ProofSystemId::STWO,
            None,
            &public_inputs,
        );

        // Structural + signature + policy + root checks all pass; the
        // unwired verifier step refuses rather than reporting valid.
        assert!(pce.validate().is_ok());
        assert!(matches!(
            verify_pce(
                &pce,
                &public_inputs,
                &policy(mission_id, ProofSystemId::STWO),
                1000,
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &VerifierRegistry::new(),
            ),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));

        // Canonical DCS encoding round-trips.
        let encoded = pce.to_canonical_dcs_bytes().unwrap();
        let decoded = ProofCarryingEnvelope::from_canonical_dcs_bytes(&encoded).unwrap();
        assert_eq!(decoded, pce);
    }

    #[test]
    fn test_pce_with_parent_aggregation() {
        let public_inputs = vec![[0xCCu8; 32]];
        let (pce, mission_id) = make_signed_pce(
            ProofCircuitModel::Recursive,
            ProofSystemId::PLONK,
            Some([0xDDu8; 32]),
            &public_inputs,
        );

        assert!(matches!(
            verify_pce(
                &pce,
                &public_inputs,
                &policy(mission_id, ProofSystemId::PLONK),
                1000,
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &VerifierRegistry::new(),
            ),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::PLONK.as_u16()
        ));
    }
}
