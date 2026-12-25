//! Proof verification pipeline (RFC-0859 §5)
//!
//! One documented refusal order, shared with RFC-0859 §5.2:
//!
//! 1. structural validation (`ProofCarryingEnvelope::validate`):
//!    proof system known → circuit model known → blob size bound →
//!    non-empty blob → non-zero public input root → commitment →
//!    parent invariant
//! 2. PCE signature over `signing_bytes`, keyed by `envelope.source_peer`
//! 3. mission policy (`MissionProofPolicy::check`): mission id, network id,
//!    allowed systems, aggregation requirement and logical-time age
//! 4. public input root over `[binding_leaf] || public_inputs`
//! 5. verifier lookup in `VerifierRegistry` and backend verification
//!
//! Step 2 proves possession of the key named by `envelope.source_peer`; it
//! does not authorize that key for the mission. Step 5 reads the registry as
//! passed: `verify_pce` never consults `expires_at`, so the caller must call
//! [`VerifierRegistry::evict_expired`] with the shared admission
//! `current_epoch` first (RFC-0859 §5.2, §5.4).
//!
//! Step 5 reads `entry.backend` (RFC-0859 §5.6) and dispatches: a `Recursive`
//! PCE decodes `proof_blob` as the canonical `AggregatedProof` and calls
//! `verify_aggregate`; every other model calls `verify_proof` with the
//! canonical statement. A missing entry or `None` backend is
//! [`PceError::NoVerifierWired`].

use crate::dot::pce::aggregate::AggregatedProof;
use crate::dot::pce::backend::PceStatement;
use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::policy::MissionProofPolicy;
use crate::dot::pce::proof_type::{ProofCircuitModel, VerificationResult};
use crate::dot::pce::registry::VerifierRegistry;
use crate::dot::pce::MAX_PUBLIC_INPUTS;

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

    // 3. Mission policy: mission id, network id, allowed systems, aggregation
    //    requirement, age.
    policy.check(pce, current_timestamp)?;

    // 4. Public input bound and root: at most MAX_PUBLIC_INPUTS inputs, then
    //    the Merkle root over the binding leaf followed by the inputs.
    if public_inputs.len() > MAX_PUBLIC_INPUTS {
        return Err(PceError::MalformedProof(
            "public_inputs exceed MAX_PUBLIC_INPUTS".into(),
        ));
    }
    let mut leaves = Vec::with_capacity(public_inputs.len() + 1);
    leaves.push(pce.binding_leaf());
    leaves.extend_from_slice(public_inputs);
    if compute_merkle_root(&leaves) != pce.public_input_root {
        return Err(PceError::InputMismatch);
    }

    // 5. Verifier lookup and backend verification (RFC-0859 §5.2 step 5,
    //    §5.6). The registry is read as passed: `expires_at` is not consulted,
    //    and the caller is responsible for `evict_expired(current_epoch)`
    //    beforehand. An absent entry or `None` backend is `NoVerifierWired`.
    //    For a `Recursive` PCE, `proof_blob` is the canonical `AggregatedProof`
    //    encoding and `verify_aggregate` is called; every other model calls
    //    `verify_proof` with the canonical statement.
    let entry = registry
        .lookup(pce.proof_system_id)
        .ok_or(PceError::NoVerifierWired(pce.proof_system_id))?;
    let backend = entry
        .backend
        .as_ref()
        .ok_or(PceError::NoVerifierWired(pce.proof_system_id))?;
    if pce.circuit_model() == Some(ProofCircuitModel::Recursive) {
        let aggregate = AggregatedProof::from_canonical_dcs_bytes(&pce.proof_blob)?;
        if aggregate.aggregation_system != pce.proof_system_id {
            return Err(PceError::StatementMismatch("aggregation_system".into()));
        }
        backend.verify_aggregate(&entry.verification_key, &aggregate)
    } else {
        let statement = PceStatement {
            proof_system_id: pce.proof_system_id,
            execution_model: pce.execution_model,
            public_inputs: public_inputs.to_vec(),
        };
        backend.verify_proof(&entry.verification_key, &statement, &pce.proof_blob)
    }
}

/// Domain tag for PCE public-input roots (RFC-0859 §2.1).
pub const PCE_PUBLIC_INPUTS_DOMAIN: &[u8] = b"cipherocto/pce/public-inputs/v1";

/// Domain tag for aggregation roots (RFC-0859 §7.2).
pub const PCE_AGGREGATION_DOMAIN: &[u8] = b"cipherocto/pce/aggregation/v1";

/// Compute the PCE public-input Merkle root (RFC-0859 §2.1).
///
/// Uses the RFC 6962 Merkle Tree Hash split rule (no odd-leaf duplication)
/// over domain-tagged leaves: `leaf_hash = BLAKE3(0x00 || domain || leaf)`,
/// `internal = BLAKE3(0x01 || left || right)`, and for `n > 1` the tree splits
/// at the largest power of two strictly less than `n`. An empty input yields
/// `[0u8; 32]`.
pub fn compute_merkle_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    compute_merkle_root_domain(PCE_PUBLIC_INPUTS_DOMAIN, leaves)
}

/// Compute a Merkle root under an explicit domain tag (RFC-0859 §2.1).
///
/// The domain tag is prefixed into every leaf hash, so roots over the same
/// leaves under different domains are unrelated. `public_input_root` uses
/// [`PCE_PUBLIC_INPUTS_DOMAIN`]; `aggregated_public_input_root` uses
/// [`PCE_AGGREGATION_DOMAIN`].
pub fn compute_merkle_root_domain(domain: &[u8], leaves: &[[u8; 32]]) -> [u8; 32] {
    if leaves.is_empty() {
        return [0u8; 32];
    }
    mth(domain, leaves)
}

/// RFC 6962 Merkle Tree Hash over `leaves`: split at the largest power of two
/// strictly less than `n`; never duplicate an odd trailing leaf.
fn mth(domain: &[u8], leaves: &[[u8; 32]]) -> [u8; 32] {
    if leaves.len() == 1 {
        return leaf_hash(domain, &leaves[0]);
    }
    let k = leaves.len().next_power_of_two() / 2;
    let left = mth(domain, &leaves[..k]);
    let right = mth(domain, &leaves[k..]);
    internal_hash(&left, &right)
}

/// Leaf hash: `BLAKE3(0x00 || domain || leaf)`.
fn leaf_hash(domain: &[u8], leaf: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x00]);
    hasher.update(domain);
    hasher.update(leaf);
    *hasher.finalize().as_bytes()
}

/// Internal node hash: `BLAKE3(0x01 || left || right)`.
fn internal_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x01]);
    hasher.update(left);
    hasher.update(right);
    *hasher.finalize().as_bytes()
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
            network_id: 1,
            mission_id: mission,
            allowed_proof_systems: vec![ProofSystemId::STWO.as_u16()],
            required_proof_types: Vec::new(),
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
            backend: None,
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

        // A different network_id is likewise covered by the full-envelope
        // binding leaf: re-signing does not keep the original root valid. The
        // policy for network 2 lets the check reach step 4; the network 1
        // policy refuses it earlier at step 3 (see the cross-network test).
        let mut other_network = pce.clone();
        other_network.envelope.network_id = 2;
        other_network.proof_signature = sk.sign(&other_network.signing_bytes()).to_bytes();
        let mut policy_network_2 = default_policy(mission);
        policy_network_2.network_id = 2;
        assert!(matches!(
            verify(
                &other_network,
                &inputs,
                &policy_network_2,
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::InputMismatch)
        ));
    }

    #[test]
    fn test_verify_pce_rejects_cross_network_replay_with_recomputed_root() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, sk, mission) = signed_pce(&inputs);

        // A sender constructing the same proof for network 2 recomputes the
        // binding leaf, the public-input root and the signature, so steps 1,
        // 2 and 4 pass on network 2. The policy's network_id is what refuses
        // it on network 1 (step 3).
        let mut moved = pce.clone();
        moved.envelope.network_id = 2;
        let mut leaves = vec![moved.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        moved.public_input_root = compute_merkle_root(&leaves);
        moved.proof_signature = sk.sign(&moved.signing_bytes()).to_bytes();

        assert!(matches!(
            verify(
                &moved,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::PolicyRejected(_))
        ));

        let mut policy_network_2 = default_policy(mission);
        policy_network_2.network_id = 2;
        assert!(matches!(
            verify(
                &moved,
                &inputs,
                &policy_network_2,
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::NoVerifierWired(_))
        ));
    }

    #[test]
    fn test_verify_pce_reads_registry_as_passed_without_expiry_check() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let mut reg = VerifierRegistry::new();
        reg.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0xAA; 64],
            registered_at: 100,
            expires_at: Some(150),
            backend: None,
        });

        // verify_pce never consults expires_at and never mutates the registry;
        // an expired entry is still present until the caller evicts it.
        assert!(matches!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
        assert!(reg.lookup(ProofSystemId::STWO.as_u16()).is_some());
    }

    #[test]
    fn test_merkle_root_empty() {
        assert_eq!(compute_merkle_root(&[]), [0u8; 32]);
    }

    #[test]
    fn test_merkle_root_single() {
        let leaf = [0xAAu8; 32];
        let root = compute_merkle_root(&[leaf]);
        let expected = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &leaf);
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
        let ha = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &a);
        let hb = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &b);
        let expected = internal_hash(&ha, &hb);
        assert_eq!(root, expected);
    }

    #[test]
    fn test_merkle_root_three_leaves_splits_without_duplication() {
        let a = [0xAAu8; 32];
        let b = [0xBBu8; 32];
        let c = [0xCCu8; 32];
        let root = compute_merkle_root(&[a, b, c]);
        let ha = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &a);
        let hb = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &b);
        let hc = leaf_hash(PCE_PUBLIC_INPUTS_DOMAIN, &c);
        // RFC 6962 split: n = 3 -> k = 2, so the last leaf is a subtree of
        // its own, not duplicated.
        let expected = internal_hash(&internal_hash(&ha, &hb), &hc);
        assert_eq!(root, expected);
    }

    #[test]
    fn test_merkle_root_odd_leaf_is_not_duplicated() {
        let base = [0x01u8; 32];
        let x = [0xAAu8; 32];
        let y = [0xBBu8; 32];
        assert_ne!(
            compute_merkle_root(&[base, x, y]),
            compute_merkle_root(&[base, x, y, y]),
            "a trailing duplicate leaf must yield a different root"
        );
    }

    #[test]
    fn test_merkle_root_domains_are_separated() {
        let leaves = [[0xAAu8; 32], [0xBBu8; 32]];
        assert_ne!(
            compute_merkle_root_domain(PCE_PUBLIC_INPUTS_DOMAIN, &leaves),
            compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &leaves),
            "public-input and aggregation roots must not share a domain"
        );
    }

    #[test]
    fn test_merkle_root_deterministic() {
        let leaves = vec![[1u8; 32], [2u8; 32], [3u8; 32]];
        let r1 = compute_merkle_root(&leaves);
        let r2 = compute_merkle_root(&leaves);
        assert_eq!(r1, r2);
    }

    // -- §5.2 step 3 capability checks, step 4 bound, step 5 dispatch --

    #[test]
    fn test_step3_capability_checks() {
        let inputs = vec![[0xAAu8; 32]];

        // A non-Recursive PCE whose model is not the system's native model is
        // refused with PolicyRejected. STWO is AIR (0x0001); R1CS differs.
        let sk = SigningKey::from_bytes(&[0x42u8; 32]);
        let mission = [0x55u8; 32];
        let envelope = make_envelope(sk.verifying_key().to_bytes(), mission, 900);
        let mut pce = ProofCarryingEnvelope::new(
            envelope.clone(),
            ProofSystemId::STWO,
            ProofCircuitModel::R1CS,
            vec![1, 2, 3, 4, 5],
        )
        .unwrap();
        let mut leaves = vec![pce.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::PolicyRejected(_))
        ));

        // A Recursive PCE naming a system that does not support recursion
        // (Groth16) is refused with PolicyRejected.
        let mut policy = default_policy(mission);
        policy.allowed_proof_systems = vec![ProofSystemId::Groth16.as_u16()];
        let mut pce = ProofCarryingEnvelope::new(
            envelope.clone(),
            ProofSystemId::Groth16,
            ProofCircuitModel::Recursive,
            vec![1, 2, 3, 4, 5],
        )
        .unwrap();
        pce.parent_proof_commitment = Some([0xDDu8; 32]);
        let mut leaves = vec![pce.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();
        assert!(matches!(
            verify(&pce, &inputs, &policy, 1000, &VerifierRegistry::new()),
            Err(PceError::PolicyRejected(_))
        ));

        // A Recursive PCE naming a system that supports recursion (STWO)
        // passes step 3 and reaches step 5.
        let mut pce = ProofCarryingEnvelope::new(
            envelope.clone(),
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            vec![1, 2, 3, 4, 5],
        )
        .unwrap();
        pce.parent_proof_commitment = Some([0xDDu8; 32]);
        let mut leaves = vec![pce.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &registry_with_stwo_entry()
            ),
            Err(PceError::NoVerifierWired(_))
        ));
    }

    #[test]
    fn test_step4_public_input_bound() {
        let inputs = vec![[0xAAu8; 32]; MAX_PUBLIC_INPUTS + 1];
        let (pce, _sk, mission) = signed_pce(&inputs[..2]);
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &VerifierRegistry::new()
            ),
            Err(PceError::MalformedProof(m)) if m == "public_inputs exceed MAX_PUBLIC_INPUTS"
        ));
    }

    #[derive(Debug)]
    struct MockBackend {
        verdict: VerificationResult,
    }

    impl crate::dot::pce::backend::PceBackend for MockBackend {
        fn verify_proof(
            &self,
            _verification_key: &[u8],
            statement: &crate::dot::pce::backend::PceStatement,
            _proof_blob: &[u8],
        ) -> Result<VerificationResult, PceError> {
            if statement.execution_model == ProofCircuitModel::Recursive.as_u16() {
                return Err(PceError::StatementMismatch("recursive statement".into()));
            }
            Ok(self.verdict)
        }

        fn verify_aggregate(
            &self,
            _verification_key: &[u8],
            aggregate: &crate::dot::pce::aggregate::AggregatedProof,
        ) -> Result<VerificationResult, PceError> {
            if aggregate.aggregation_system != ProofSystemId::STWO.as_u16() {
                return Err(PceError::StatementMismatch("aggregation_system".into()));
            }
            Ok(self.verdict)
        }
    }

    fn registry_with_backend(verdict: VerificationResult) -> VerifierRegistry {
        let mut reg = VerifierRegistry::new();
        reg.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0xAA; 64],
            registered_at: 100,
            expires_at: None,
            backend: Some(std::sync::Arc::new(MockBackend { verdict })),
        });
        reg
    }

    #[test]
    fn test_step5_dispatches_wired_backend_verdict() {
        let inputs = vec![[0xAAu8; 32]];
        let (pce, _sk, mission) = signed_pce(&inputs);
        let reg = registry_with_backend(VerificationResult::Valid);
        assert_eq!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg).unwrap(),
            VerificationResult::Valid
        );
        let reg = registry_with_backend(VerificationResult::Invalid);
        assert_eq!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg).unwrap(),
            VerificationResult::Invalid
        );
        // No backend on the entry is still NoVerifierWired.
        assert!(matches!(
            verify(
                &pce,
                &inputs,
                &default_policy(mission),
                1000,
                &registry_with_stwo_entry()
            ),
            Err(PceError::NoVerifierWired(_))
        ));
    }

    #[test]
    fn test_step5_recursive_dispatches_verify_aggregate() {
        use crate::dot::pce::aggregate::AggregatedProof;
        use crate::dot::pce::verify::compute_merkle_root_domain;
        use crate::dot::pce::MAX_AGGREGATION_PROOFS;

        let sk = SigningKey::from_bytes(&[0x42u8; 32]);
        let mission = [0x55u8; 32];
        let inputs = vec![[0xAAu8; 32]];
        let commitments = vec![[0x11u8; 32], [0x22u8; 32]];
        let aggregate = AggregatedProof {
            inner_proof_commitments: commitments.clone(),
            aggregated_blob: vec![0xAA, 0xBB, 0xCC],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: compute_merkle_root_domain(
                PCE_AGGREGATION_DOMAIN,
                &commitments,
            ),
            proof_count: commitments.len() as u32,
        };
        assert!(aggregate.proof_count <= MAX_AGGREGATION_PROOFS as u32);
        let aggregate_bytes = aggregate.to_canonical_dcs_bytes().unwrap();

        let envelope = make_envelope(sk.verifying_key().to_bytes(), mission, 900);
        let mut pce = ProofCarryingEnvelope::new(
            envelope,
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            aggregate_bytes,
        )
        .unwrap();
        pce.parent_proof_commitment = Some([0xDDu8; 32]);
        let mut leaves = vec![pce.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();

        let reg = registry_with_backend(VerificationResult::Valid);
        assert_eq!(
            verify(&pce, &inputs, &default_policy(mission), 1000, &reg).unwrap(),
            VerificationResult::Valid
        );

        // A Recursive PCE whose aggregate names another system is
        // StatementMismatch before the backend is called.
        let mut wrong_system = aggregate.clone();
        wrong_system.aggregation_system = ProofSystemId::PLONK.as_u16();
        let wrong_bytes = wrong_system.to_canonical_dcs_bytes().unwrap();
        let mut pce_wrong = ProofCarryingEnvelope::new(
            make_envelope(sk.verifying_key().to_bytes(), mission, 900),
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            wrong_bytes,
        )
        .unwrap();
        pce_wrong.parent_proof_commitment = Some([0xDDu8; 32]);
        let mut leaves = vec![pce_wrong.binding_leaf()];
        leaves.extend_from_slice(&inputs);
        pce_wrong.public_input_root = compute_merkle_root(&leaves);
        pce_wrong.proof_signature = sk.sign(&pce_wrong.signing_bytes()).to_bytes();
        assert!(matches!(
            verify(&pce_wrong, &inputs, &default_policy(mission), 1000, &reg),
            Err(PceError::StatementMismatch(_))
        ));
    }
}
