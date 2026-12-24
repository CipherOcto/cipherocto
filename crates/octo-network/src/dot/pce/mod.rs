//! Proof-Carrying Envelopes (PCE) — RFC-0859
//!
//! Extends DOT envelopes with zero-knowledge proof attachment,
//! deterministic verification, and recursive aggregation.

pub mod aggregate;
pub mod attachment;
pub mod envelope;
pub mod error;
pub mod policy;
pub mod proof_type;
pub mod registry;
pub mod verify;

pub use aggregate::{aggregate_proofs, verify_aggregated, AggregatedProof};
pub use attachment::{IntentProofAttachment, ProofTypeEntry, ProofTypeRegistry};
pub use envelope::ProofCarryingEnvelope;
pub use error::PceError;
pub use policy::MissionProofPolicy;
pub use proof_type::{
    ProofCircuitModel, ProofSystemId, ProofType, ProofTypeValue, VerificationResult,
};
pub use registry::{VerifierEntry, VerifierRegistry};
pub use verify::{compute_merkle_root, verify_pce};

/// PCE protocol version (bumped for the v2 canonical wire record).
pub const PCE_PROTOCOL_VERSION: u16 = 2;

/// Shipped maximum proof blob size (1 MiB — the `octo-determin` DCS length
/// limit). RFC-0859 v2.1.3 raises this to 16_777_216 in the implementation
/// mission; this crate has not adopted that bound yet.
pub const MAX_PROOF_BLOB_SIZE: usize = 1_048_576;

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
            require_aggregation: false,
            max_proof_age: 1000,
        }
    }

    #[test]
    fn test_pce_constants() {
        assert_eq!(PCE_PROTOCOL_VERSION, 2);
        assert_eq!(MAX_PROOF_BLOB_SIZE, 1_048_576);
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
