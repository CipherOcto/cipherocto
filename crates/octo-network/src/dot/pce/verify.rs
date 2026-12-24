//! Proof verification pipeline (RFC-0859 §5)
//!
//! One documented refusal order, shared with RFC-0859 §5.2:
//!
//! 1. structural validation (`ProofCarryingEnvelope::validate`):
//!    proof system known → circuit model known → blob size bound →
//!    non-empty blob → non-zero public input root → commitment →
//!    parent invariant
//! 2. PCE signature over `signing_bytes`, keyed by `envelope.source_peer`
//! 3. mission policy (`MissionProofPolicy::check`)
//! 4. public input root over `[binding_leaf] || public_inputs`
//! 5. verifier lookup in `VerifierRegistry` and backend verification
//!
//! No proof-system backend is wired in this crate. The real STWO verifier
//! lives at `crates/zk-vendor/stwo-sys`, so a structurally sound envelope is
//! refused with [`PceError::NoVerifierWired`] rather than reported valid.

use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::policy::MissionProofPolicy;
use crate::dot::pce::proof_type::VerificationResult;
use crate::dot::pce::registry::VerifierRegistry;

/// Verify a Proof-Carrying Envelope through the deterministic pipeline
/// (RFC-0859 §5.2).
///
/// Returns `Ok(VerificationResult::Valid)` or `Ok(VerificationResult::Invalid)`
/// only when a wired verifier reaches a cryptographic verdict. Every
/// structural, signature, policy or input-root refusal is `Err(PceError)`,
/// and the unwired verifier step is `Err(PceError::NoVerifierWired)`.
pub fn verify_pce(
    pce: &ProofCarryingEnvelope,
    public_inputs: &[[u8; 32]],
    policy: &MissionProofPolicy,
    current_timestamp: u64,
    sender_algorithm: &octo_ident::AlgorithmId,
    registry: &VerifierRegistry,
) -> Result<VerificationResult, PceError> {
    // 1. Structural validation (documented order in `ProofCarryingEnvelope::validate`).
    pce.validate()?;

    // 2. PCE signature over the domain-separated signing preimage.
    //    The key is `envelope.source_peer`; the algorithm is resolved by the
    //    caller from its own registry, so a sender cannot choose its verifier.
    octo_algo_ed25519::verify_dispatch(
        sender_algorithm,
        &pce.envelope.source_peer,
        &pce.signing_bytes(),
        &pce.proof_signature,
    )
    .map_err(|e| PceError::InvalidSignature(e.to_string()))?;

    // 3. Mission policy: mission id, allowed systems, aggregation requirement, age.
    policy.check(pce, current_timestamp)?;

    // 4. Public input root: Merkle over the binding leaf followed by the
    //    application's public inputs.
    let mut leaves = Vec::with_capacity(public_inputs.len() + 1);
    leaves.push(pce.binding_leaf());
    leaves.extend_from_slice(public_inputs);
    if compute_merkle_root(&leaves) != pce.public_input_root {
        return Err(PceError::InputMismatch);
    }

    // 5. Verifier lookup and backend verification. The registry is the source
    //    of the verification key; no proof-system backend is wired here.
    let entry = registry
        .lookup(pce.proof_system_id)
        .ok_or(PceError::NoVerifierWired(pce.proof_system_id))?;
    let _verification_key: &[u8] = &entry.verification_key;
    Err(PceError::NoVerifierWired(pce.proof_system_id))
}

/// Compute a Merkle root with RFC 6962 domain separation.
///
/// Delegates to the shared `common::merkle` module: leaf =
/// `BLAKE3(0x00 || leaf)`, internal = `BLAKE3(0x01 || left || right)`, the odd
/// last leaf is duplicated, and an empty input yields `[0u8; 32]`.
pub fn compute_merkle_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    crate::common::merkle::compute_merkle_root(leaves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot::envelope::{DeterministicEnvelope, MessageType};
    use crate::dot::pce::proof_type::{ProofCircuitModel, ProofSystemId};
    use crate::dot::pce::registry::VerifierEntry;
    use ed25519_dalek::{Signer, SigningKey};

    fn make_envelope(source_peer: [u8; 32], mission: [u8; 32], ts: u64) -> DeterministicEnvelope {
        DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [1u8; 32],
            mission_id: mission,
            source_peer,
            origin_gateway: [3u8; 32],
            logical_timestamp: ts,
            ttl_hops: 10,
            payload_hash: [4u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        }
    }

    fn default_policy(mission: [u8; 32]) -> MissionProofPolicy {
        MissionProofPolicy {
            mission_id: mission,
            allowed_proof_systems: vec![ProofSystemId::STWO.as_u16()],
            require_aggregation: false,
            max_proof_age: 1000,
        }
    }

    fn signed_pce(public_inputs: &[[u8; 32]]) -> (ProofCarryingEnvelope, SigningKey, [u8; 32]) {
        let sk = SigningKey::from_bytes(&[0x42u8; 32]);
        let mission = [0x55u8; 32];
        let envelope = make_envelope(sk.verifying_key().to_bytes(), mission, 900);
        let mut pce = ProofCarryingEnvelope::new(
            envelope,
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            vec![1, 2, 3, 4, 5],
        )
        .unwrap();
        let mut leaves = Vec::with_capacity(public_inputs.len() + 1);
        leaves.push(pce.binding_leaf());
        leaves.extend_from_slice(public_inputs);
        let root = compute_merkle_root(&leaves);
        pce.public_input_root = root;
        let sig = sk.sign(&pce.signing_bytes());
        pce.proof_signature = sig.to_bytes();
        (pce, sk, mission)
    }

    fn registry_with_stwo_entry() -> VerifierRegistry {
        let mut reg = VerifierRegistry::new();
        reg.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0xAA; 64],
            registered_at: 100,
            expires_at: None,
        });
        reg
    }

    fn verify(
        pce: &ProofCarryingEnvelope,
        inputs: &[[u8; 32]],
        policy: &MissionProofPolicy,
        now: u64,
        reg: &VerifierRegistry,
    ) -> Result<VerificationResult, PceError> {
        verify_pce(
            pce,
            inputs,
            policy,
            now,
            &octo_algo_ed25519::ed25519_algorithm_id(),
            reg,
        )
    }

    #[test]
    fn test_verify_pce_refuses_without_a_verifier() {
        let inputs = vec![[0xAAu8; 32], [0xBBu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let reg = registry_with_stwo_entry();
        assert!(matches!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
    }

    #[test]
    fn test_verify_pce_missing_registry_entry_is_no_verifier_wired() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let reg = VerifierRegistry::new();
        assert!(matches!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
    }

    #[test]
    fn test_verify_pce_unsupported_system() {
        let inputs = vec![[0xAAu8; 32]];
        let (mut pce, _sk, mission) = signed_pce(&inputs);
        pce.proof_system_id = 0x0099;
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::UnsupportedSystem(0x0099))
        ));
    }

    #[test]
    fn test_verify_pce_commitment_mismatch() {
        let inputs = vec![[0xAAu8; 32]];
        let (mut pce, _sk, mission) = signed_pce(&inputs);
        pce.proof_commitment = [0xFFu8; 32]; // corrupt
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::CommitmentMismatch)
        ));
    }

    #[test]
    fn test_verify_pce_input_mismatch() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let wrong_inputs = vec![[0xFFu8; 32]];
        assert!(matches!(
            verify(
                &pce,
                &wrong_inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InputMismatch)
        ));
    }

    #[test]
    fn test_verify_pce_empty_blob() {
        let inputs = vec![[0xAAu8; 32]];
        let (mut pce, _sk, mission) = signed_pce(&inputs);
        pce.proof_blob = vec![];
        pce.proof_commitment = ProofCarryingEnvelope::compute_proof_commitment(&[]);
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_verify_pce_rejects_bad_signature() {
        let inputs = vec![[0xAAu8; 32]];
        let (mut pce, _sk, mission) = signed_pce(&inputs);
        pce.proof_signature[0] ^= 0xFF;
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InvalidSignature(_))
        ));
    }

    #[test]
    fn test_verify_pce_signature_covers_proof_system_and_mission() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);

        let mut changed_system = pce.clone();
        changed_system.proof_system_id = ProofSystemId::PLONK.as_u16();
        assert!(matches!(
            verify(
                &changed_system,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InvalidSignature(_))
        ));

        let mut changed_mission = pce.clone();
        changed_mission.envelope.mission_id = [0x77u8; 32];
        assert!(matches!(
            verify(
                &changed_mission,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InvalidSignature(_))
        ));
    }

    #[test]
    fn test_verify_pce_rejects_wrong_mission() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, _mission) = signed_pce(&inputs);
        let wrong_mission = [0x99u8; 32];
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(wrong_mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::MissionMismatch { .. })
        ));
    }

    #[test]
    fn test_verify_pce_rejects_policy_system_and_age() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let mut policy = default_policy(mission);
        policy.allowed_proof_systems = vec![ProofSystemId::Groth16.as_u16()];
        assert!(matches!(
            verify(&pce, &inputs, &policy, 1000, &VerifierRegistry::new()),
            Err(PceError::PolicyRejected(_))
        ));

        let mut policy = default_policy(mission);
        policy.max_proof_age = 10;
        assert!(matches!(
            verify(&pce, &inputs, &policy, 1000, &VerifierRegistry::new()),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_verify_pce_binding_leaf_prevents_root_substitution() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, sk, mission) = signed_pce(&inputs);
        // Swap the envelope id and re-sign: the PCE signature is valid, but
        // the binding leaf changes, so the original public input root no
        // longer matches at step 4.
        let mut swapped = pce.clone();
        swapped.envelope.envelope_id = [0xEEu8; 32];
        swapped.proof_signature = sk.sign(&swapped.signing_bytes()).to_bytes();
        assert!(matches!(
            verify(
                &swapped,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InputMismatch)
        ));
    }

    #[test]
    fn test_merkle_root_empty() {
        assert_eq!(compute_merkle_root(&[]), [0u8; 32]);
    }

    #[test]
    fn test_merkle_root_single() {
        let leaf = [0xAAu8; 32];
        let root = compute_merkle_root(&[leaf]);
        let expected = crate::common::merkle::hash_leaf(&leaf);
        assert_eq!(root, expected);
        assert_ne!(
            root, leaf,
            "single leaf must be hashed with domain separation"
        );
    }

    #[test]
    fn test_merkle_root_two_leaves() {
        let a = [0xAAu8; 32];
        let b = [0xBBu8; 32];
        let root = compute_merkle_root(&[a, b]);
        let ha = crate::common::merkle::hash_leaf(&a);
        let hb = crate::common::merkle::hash_leaf(&b);
        let expected = crate::common::merkle::hash_internal(&ha, &hb);
        assert_eq!(root, expected);
    }

    #[test]
    fn test_merkle_root_three_leaves() {
        let a = [0xAAu8; 32];
        let b = [0xBBu8; 32];
        let c = [0xCCu8; 32];
        let root = compute_merkle_root(&[a, b, c]);
        assert_ne!(root, [0u8; 32]);
    }

    #[test]
    fn test_merkle_root_deterministic() {
        let leaves = vec![[1u8; 32], [2u8; 32], [3u8; 32]];
        let r1 = compute_merkle_root(&leaves);
        let r2 = compute_merkle_root(&leaves);
        assert_eq!(r1, r2);
    }
}
