//! Deterministic Admission — RFC-0857 §3
//!
//! Admission checks: signature validity, replay window, sequence validity,
//! mission authorization, resource constraints.
//!
//! Forbidden inputs: local latency, wall-clock, CPU load, thread order.

use crate::dom::error::DomError;
use crate::dom::intent::OverlayIntent;
use crate::dom::pool::MempoolPool;
use crate::dot::pce::aggregate::{
    verify_aggregated, AggregatedProof, PCE_TOP_LEVEL_AGGREGATE_PARENT,
};
use crate::dot::pce::attachment::{validate_proof_type_for_intent, IntentProofAttachment};
use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::policy::MissionProofPolicy;
use crate::dot::pce::proof_type::{ProofCircuitModel, ProofType, VerificationResult};
use crate::dot::pce::registry::VerifierRegistry;
use crate::dot::pce::verify::verify_pce;
use std::collections::BTreeMap;

/// Sequence tracker per (sender_id, mission_id).
/// Uses [u8; 32] keys to avoid heap allocation on the hot path.
pub type SequenceTracker = BTreeMap<([u8; 32], [u8; 32]), u64>;

/// Replay cache — maps intent_id to first_seen logical timestamp.
pub type ReplayCache = BTreeMap<[u8; 32], u64>;

/// Admission configuration.
pub struct AdmissionConfig {
    /// Maximum pending intents globally
    pub max_pending_intents: u32,
    /// Maximum pending intents per mission
    pub max_per_mission: u32,
    /// Maximum intents per sender per logical_timestamp window
    pub max_per_sender_per_window: u32,
}

impl Default for AdmissionConfig {
    fn default() -> Self {
        Self {
            max_pending_intents: 100_000,
            max_per_mission: 10_000,
            max_per_sender_per_window: 100,
        }
    }
}

/// Check if an intent passes deterministic admission (RFC-0857 §3).
///
/// Returns Ok(()) if admitted, Err(DomError) if rejected.
///
/// Check ordering: cheap checks first, expensive signature verification last.
pub fn check_admission(
    intent: &OverlayIntent,
    current_timestamp: u64,
    replay_cache: &ReplayCache,
    sequence_tracker: &SequenceTracker,
    pending_count: u32,
    config: &AdmissionConfig,
    sender_algorithm: &octo_ident::AlgorithmId,
) -> Result<(), DomError> {
    // 1. Check expiration (O(1), cheapest)
    if intent.expiration <= current_timestamp {
        return Err(DomError::AdmissionRejected {
            intent_id: intent.intent_id,
            reason: 0x0001, // expired
        });
    }

    // 2. Check replay (O(log n) BTreeMap lookup)
    if let Some(&first_seen) = replay_cache.get(&intent.intent_id) {
        return Err(DomError::ReplayDetected {
            intent_id: intent.intent_id,
            first_seen,
        });
    }

    // 3. Validate execution class range (O(1))
    if intent.execution_class > 0x0006 {
        return Err(DomError::InvalidExecutionClass {
            execution_class: intent.execution_class,
        });
    }

    // 4. Validate intent type range (O(1))
    if intent.intent_type == 0 || intent.intent_type > 0x0008 {
        return Err(DomError::InvalidIntentType {
            intent_type: intent.intent_type,
        });
    }

    // 5. Check global capacity using actual pending count (O(1))
    if pending_count >= config.max_pending_intents {
        return Err(DomError::CapacityExceeded {
            scope: 0x0001, // GLOBAL
            max_entries: config.max_pending_intents,
        });
    }

    // 6. Check sequence monotonicity (O(log n))
    let key = (intent.sender_id, intent.mission_id);
    if let Some(&last_seq) = sequence_tracker.get(&key) {
        if intent.sequence <= last_seq {
            return Err(DomError::SequenceInvalid {
                sender_id: intent.sender_id,
                sequence: intent.sequence,
            });
        }
    }

    // 7. Ed25519 signature verification (expensive, ~50-100us, done last)
    //
    // `sender_id` is a field on the wire, so the envelope carries no algorithm
    // to read — and it should not: the intent arrives from the very party
    // being verified, so an algorithm field would let the sender choose its own
    // verifier. The caller resolves it from its own registry instead, and an
    // unregistered algorithm fails closed.
    //
    // The sequence tracker above keys on `sender_id` as an identity only; the
    // algorithm applies to this verification and not to that map.
    octo_algo_ed25519::verify_dispatch(
        sender_algorithm,
        &intent.sender_id,
        &intent.to_signing_bytes(),
        &intent.signature,
    )
    .map_err(|_| DomError::InvalidSignature {
        intent_id: intent.intent_id,
    })?;

    Ok(())
}

/// Proof-submission admission hook (RFC-0859 §9.1).
///
/// For a `ProofSubmission` intent (`intent_type = 0x0005`) the reassembled DGP
/// payload is the canonical `IntentProofAttachment` encoding, and
/// `intent.payload_root = BLAKE3-256(payload)`. The hook evaluates the §9.1
/// checks in order and returns the first failure with its reason code
/// (`DomError::ProofRejected`).
///
/// Step 16 (sender authorization) is out of band: the hook proves possession
/// of `pce.envelope.source_peer` only, and the caller MUST check that key is
/// authorized for the mission (`DomError::MissionUnauthorized`). The caller
/// records the intent in `replay_cache` and inserts it into the mempool, and
/// inserts `pce.envelope.envelope_id` into `envelope_replay_cache`, only after
/// this returns `Ok(())`.
#[allow(clippy::too_many_arguments)]
pub fn check_proof_admission(
    intent: &OverlayIntent,
    payload: &[u8],
    current_timestamp: u64,
    replay_cache: &ReplayCache,
    sequence_tracker: &SequenceTracker,
    pending_count: u32,
    config: &AdmissionConfig,
    sender_algorithm: &octo_ident::AlgorithmId,
    policy: &MissionProofPolicy,
    registry: &VerifierRegistry,
    envelope_replay_cache: &ReplayCache,
) -> Result<(), DomError> {
    let reject = |reason: u16| DomError::ProofRejected {
        intent_id: intent.intent_id,
        reason,
    };

    // 1. Intent type must be ProofSubmission.
    if intent.intent_type != 0x0005 {
        return Err(DomError::InvalidIntentType {
            intent_type: intent.intent_type,
        });
    }

    // 2. Existing DOM admission (expiry, replay, ranges, capacity, sequence,
    //    intent signature over `intent.payload_root`).
    check_admission(
        intent,
        current_timestamp,
        replay_cache,
        sequence_tracker,
        pending_count,
        config,
        sender_algorithm,
    )?;

    // 3. Payload root binds the payload bytes to the signed intent.
    if *blake3::hash(payload).as_bytes() != intent.payload_root {
        return Err(reject(0x0001));
    }

    // 4. Decode the attachment.
    let attachment =
        IntentProofAttachment::from_canonical_dcs_bytes(payload).map_err(|_| reject(0x0002))?;

    // 5. Attachment must name this intent.
    if attachment.intent_id != intent.intent_id {
        return Err(reject(0x0003));
    }

    // 6. Intent-type / proof-type routing (§6.2).
    validate_proof_type_for_intent(intent.intent_type, attachment.proof_type)
        .map_err(|_| reject(0x0004))?;

    // 7. Registry-free structural validation.
    attachment
        .validate_structure()
        .map_err(|_| reject(0x0005))?;

    // 8. Mission proof-type policy.
    policy
        .check_proof_type(attachment.proof_type)
        .map_err(|_| reject(0x0006))?;

    // 9. Decode the PCE carried as the proof blob.
    let pce = ProofCarryingEnvelope::from_canonical_dcs_bytes(&attachment.proof_blob)
        .map_err(|_| reject(0x0007))?;

    // 10. Structural PCE validation.
    pce.validate().map_err(|_| reject(0x0008))?;

    // 11. Mission binding: the embedded envelope and the policy agree.
    if pce.envelope.mission_id != intent.mission_id || pce.envelope.mission_id != policy.mission_id
    {
        return Err(reject(0x0009));
    }

    // 12. Embedded DOT envelope signature under RFC-0850 (`verify_pce` does not
    //     check this signature).
    pce.envelope
        .verify(sender_algorithm, &pce.envelope.source_peer)
        .map_err(|_| reject(0x000A))?;

    // 13. Full PCE verification pipeline.
    match verify_pce(
        &pce,
        &attachment.public_inputs,
        policy,
        current_timestamp,
        sender_algorithm,
        registry,
    ) {
        Ok(VerificationResult::Valid) => {}
        Ok(VerificationResult::Invalid) => return Err(reject(0x000C)),
        Err(_) => return Err(reject(0x000B)),
    }

    // 14. Envelope replay cache keyed by `pce.envelope.envelope_id`.
    if envelope_replay_cache.contains_key(&pce.envelope.envelope_id) {
        return Err(reject(0x000D));
    }

    // 15. Aggregate / Recursive invariant and the §7.4 aggregate checks.
    let is_aggregate = attachment.proof_type == ProofType::AggregatedProof as u16;
    let is_recursive = pce.execution_model == ProofCircuitModel::Recursive.as_u16();
    if is_aggregate != is_recursive {
        return Err(reject(0x000E));
    }
    if is_aggregate {
        check_aggregate_admission(&pce, registry).map_err(reject)?;
    }

    // 16. Sender authorization is out of band (see doc comment).
    // 17. Admitted.
    Ok(())
}

/// The §7.4 aggregate admission checks, in their stated order: top-level
/// parent sentinel (`0x0011`), aggregate decode (`0x000F`), aggregation-system
/// match (`0x0010`), then `verify_aggregated` (`0x0012` / `0x0013`).
///
/// In a conforming `verify_pce` only `0x0011` can be the first failure because
/// step 13 already decoded the aggregate, matched the system and called the
/// same backend; the remaining codes are the defensive checks §7.4 and §9.1
/// define so any divergence refuses admission.
fn check_aggregate_admission(
    pce: &ProofCarryingEnvelope,
    registry: &VerifierRegistry,
) -> Result<(), u16> {
    if pce.parent_proof_commitment != Some(PCE_TOP_LEVEL_AGGREGATE_PARENT) {
        return Err(0x0011);
    }
    let aggregate =
        AggregatedProof::from_canonical_dcs_bytes(&pce.proof_blob).map_err(|_| 0x000Fu16)?;
    if aggregate.aggregation_system != pce.proof_system_id {
        return Err(0x0010);
    }
    match verify_aggregated(&aggregate, registry) {
        Ok(VerificationResult::Valid) => Ok(()),
        Ok(VerificationResult::Invalid) => Err(0x0013),
        Err(_) => Err(0x0012),
    }
}

/// Admitting a `ProofSubmission` intent through the mempool admission path.
///
/// For a `ProofSubmission` intent this runs [`check_proof_admission`] before
/// inserting it; every other intent type runs [`check_admission`]. Only after
/// the checks return `Ok(())` does it insert the intent into the pool, record
/// it in `replay_cache`, advance `sequence_tracker`, and (for a proof
/// submission) record the PCE `envelope_id` in `envelope_replay_cache`.
///
/// Sender authorization for the mission is still the caller's out-of-band
/// check (`check_proof_admission` step 16).
#[allow(clippy::too_many_arguments)]
pub fn admit_intent(
    pool: &mut MempoolPool,
    intent: OverlayIntent,
    payload: &[u8],
    current_timestamp: u64,
    replay_cache: &mut ReplayCache,
    sequence_tracker: &mut SequenceTracker,
    config: &AdmissionConfig,
    sender_algorithm: &octo_ident::AlgorithmId,
    policy: &MissionProofPolicy,
    registry: &VerifierRegistry,
    envelope_replay_cache: &mut ReplayCache,
) -> Result<(), DomError> {
    let pending_count = pool.total_count() as u32;
    if intent.intent_type == 0x0005 {
        check_proof_admission(
            &intent,
            payload,
            current_timestamp,
            replay_cache,
            sequence_tracker,
            pending_count,
            config,
            sender_algorithm,
            policy,
            registry,
            envelope_replay_cache,
        )?;
    } else {
        check_admission(
            &intent,
            current_timestamp,
            replay_cache,
            sequence_tracker,
            pending_count,
            config,
            sender_algorithm,
        )?;
    }

    let intent_id = intent.intent_id;
    let sender_id = intent.sender_id;
    let mission_id = intent.mission_id;
    let sequence = intent.sequence;
    let envelope_id = if intent.intent_type == 0x0005 {
        IntentProofAttachment::from_canonical_dcs_bytes(payload)
            .ok()
            .and_then(|att| ProofCarryingEnvelope::from_canonical_dcs_bytes(&att.proof_blob).ok())
            .map(|pce| pce.envelope.envelope_id)
    } else {
        None
    };

    pool.insert(intent)?;
    replay_cache.insert(intent_id, current_timestamp);
    sequence_tracker.insert((sender_id, mission_id), sequence);
    if let Some(envelope_id) = envelope_id {
        envelope_replay_cache.insert(envelope_id, current_timestamp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::intent::ExecutionClass;
    use ed25519_dalek::{Signer, SigningKey, VerifyingKey};

    fn make_signing_key() -> SigningKey {
        SigningKey::from_bytes(&[0xCCu8; 32])
    }

    fn make_signed_intent(seq: u64, ts: u64, exp: u64) -> (OverlayIntent, VerifyingKey) {
        let sk = make_signing_key();
        let vk = sk.verifying_key();
        let intent = OverlayIntent {
            intent_id: [0xAA; 32],
            intent_type: 0x0001,
            mission_id: [0xBB; 32],
            sender_id: vk.to_bytes(),
            sequence: seq,
            logical_timestamp: ts,
            expiration: exp,
            payload_root: [0u8; 32],
            economic_weight: 100,
            execution_class: ExecutionClass::Economic as u16,
            signature: [0u8; 64], // placeholder
        };
        let msg = intent.to_signing_bytes();
        let sig = sk.sign(&msg);
        let mut signed = intent;
        signed.signature = sig.to_bytes();
        (signed, vk)
    }

    fn default_config() -> AdmissionConfig {
        AdmissionConfig::default()
    }

    #[test]
    fn test_admission_signature_valid() {
        let (intent, _vk) = make_signed_intent(1, 100, 200);
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_admission_signature_invalid() {
        let (mut intent, _vk) = make_signed_intent(1, 100, 200);
        intent.signature[0] ^= 0xFF; // corrupt signature
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(result, Err(DomError::InvalidSignature { .. })));
    }

    #[test]
    fn test_admission_expired() {
        let (intent, _vk) = make_signed_intent(1, 100, 50); // expiration=50, current=100
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(result, Err(DomError::AdmissionRejected { .. })));
    }

    #[test]
    fn test_admission_replay() {
        let (intent, _vk) = make_signed_intent(1, 100, 200);
        let mut replay = BTreeMap::new();
        replay.insert(intent.intent_id, 50u64);
        let result = check_admission(
            &intent,
            100,
            &replay,
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(result, Err(DomError::ReplayDetected { .. })));
    }

    #[test]
    fn test_admission_sequence_stale() {
        let (intent, _vk) = make_signed_intent(5, 100, 200);
        let mut seq: SequenceTracker = BTreeMap::new();
        seq.insert((intent.sender_id, intent.mission_id), 10u64);
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &seq,
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(result, Err(DomError::SequenceInvalid { .. })));
    }

    #[test]
    fn test_admission_invalid_class() {
        let (mut intent, _vk) = make_signed_intent(1, 100, 200);
        intent.execution_class = 0x00FF;
        // Re-sign after mutation
        let sk = make_signing_key();
        let msg = intent.to_signing_bytes();
        intent.signature = sk.sign(&msg).to_bytes();
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(
            result,
            Err(DomError::InvalidExecutionClass { .. })
        ));
    }

    #[test]
    fn test_admission_invalid_type() {
        let (mut intent, _vk) = make_signed_intent(1, 100, 200);
        intent.intent_type = 0x0000;
        // Re-sign after mutation
        let sk = make_signing_key();
        let msg = intent.to_signing_bytes();
        intent.signature = sk.sign(&msg).to_bytes();
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(matches!(result, Err(DomError::InvalidIntentType { .. })));
    }

    #[test]
    fn test_admission_success() {
        let (intent, _vk) = make_signed_intent(1, 100, 200);
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(result.is_ok());
    }

    // ── Mission 0009-c9: dispatch vectors ──────────────────────────────────
    //
    // Without the fail-closed control these two would be satisfied by a
    // verifier that ignores the algorithm argument entirely.

    #[test]
    fn admit_intent_dispatches_on_the_declared_algorithm() {
        let (intent, _vk) = make_signed_intent(1, 100, 200);
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn admit_intent_refuses_an_unregistered_algorithm() {
        let (intent, _vk) = make_signed_intent(1, 100, 200);
        let bogus = octo_ident::AlgorithmId::derive("not-a-registered-dom-algorithm");
        let result = check_admission(
            &intent,
            100,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &bogus,
        );
        assert!(
            matches!(result, Err(DomError::InvalidSignature { .. })),
            "an unregistered algorithm must fail closed"
        );
    }

    // ── RFC-0859 §9.1 proof-submission admission hook ─────────────────────

    use crate::dot::envelope::{DeterministicEnvelope, MessageType};
    use crate::dot::pce::aggregate::verify_aggregated;
    use crate::dot::pce::backend::{PceBackend, PceStatement};
    use crate::dot::pce::envelope::ProofCarryingEnvelope;
    use crate::dot::pce::error::PceError;
    use crate::dot::pce::proof_type::{
        ProofCircuitModel, ProofSystemId, ProofType, VerificationResult,
    };
    use crate::dot::pce::registry::VerifierEntry;
    use crate::dot::pce::verify::PCE_AGGREGATION_DOMAIN;
    use crate::dot::pce::verify::{compute_merkle_root, compute_merkle_root_domain};
    use std::sync::Arc;

    const MISSION: [u8; 32] = [0xBB; 32];
    const INTENT_ID: [u8; 32] = [0xAA; 32];
    const PROOF_TS: u64 = 900;

    #[derive(Debug)]
    struct VerdictBackend {
        verdict: VerificationResult,
    }

    impl PceBackend for VerdictBackend {
        fn verify_proof(
            &self,
            _verification_key: &[u8],
            _statement: &PceStatement,
            _proof_blob: &[u8],
        ) -> Result<VerificationResult, PceError> {
            Ok(self.verdict)
        }

        fn verify_aggregate(
            &self,
            _verification_key: &[u8],
            _aggregate: &AggregatedProof,
        ) -> Result<VerificationResult, PceError> {
            Ok(self.verdict)
        }
    }

    fn dom_registry(verdict: VerificationResult) -> VerifierRegistry {
        let mut reg = VerifierRegistry::new();
        reg.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0x11; 64],
            registered_at: 100,
            expires_at: None,
            backend: Some(Arc::new(VerdictBackend { verdict })),
        });
        reg
    }

    fn dom_policy(mission: [u8; 32]) -> MissionProofPolicy {
        MissionProofPolicy {
            network_id: 1,
            mission_id: mission,
            allowed_proof_systems: vec![ProofSystemId::STWO.as_u16()],
            required_proof_types: Vec::new(),
            require_aggregation: false,
            max_proof_age: 1000,
        }
    }

    fn peer_signing_key() -> SigningKey {
        SigningKey::from_bytes(&[0x42u8; 32])
    }

    fn signed_dot_envelope(sk: &SigningKey, mission: [u8; 32]) -> DeterministicEnvelope {
        let mut envelope = DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [0u8; 32],
            mission_id: mission,
            source_peer: sk.verifying_key().to_bytes(),
            origin_gateway: [3u8; 32],
            logical_timestamp: PROOF_TS,
            ttl_hops: 10,
            payload_hash: [4u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        };
        envelope.envelope_id = envelope.derive_envelope_id();
        envelope.signature = sk.sign(&envelope.to_signing_bytes()).to_bytes();
        envelope
    }

    fn build_pce(
        proof_system: ProofSystemId,
        model: ProofCircuitModel,
        blob: Vec<u8>,
        inputs: &[[u8; 32]],
        mission: [u8; 32],
        parent: Option<[u8; 32]>,
    ) -> ProofCarryingEnvelope {
        let sk = peer_signing_key();
        let envelope = signed_dot_envelope(&sk, mission);
        let mut pce = ProofCarryingEnvelope::new(envelope, proof_system, model, blob).unwrap();
        pce.parent_proof_commitment = parent;
        let mut leaves = Vec::with_capacity(inputs.len() + 1);
        leaves.push(pce.binding_leaf());
        leaves.extend_from_slice(inputs);
        pce.public_input_root = compute_merkle_root(&leaves);
        pce.proof_signature = sk.sign(&pce.signing_bytes()).to_bytes();
        pce
    }

    fn aggregate_blob(system: ProofSystemId) -> Vec<u8> {
        let commitments = vec![[0x11u8; 32], [0x22u8; 32]];
        let root = compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &commitments);
        AggregatedProof {
            proof_count: commitments.len() as u32,
            inner_proof_commitments: commitments,
            aggregated_blob: vec![0xAA, 0xBB, 0xCC],
            aggregation_system: system.as_u16(),
            aggregated_public_input_root: root,
        }
        .to_canonical_dcs_bytes()
        .unwrap()
    }

    fn non_aggregate_pce(inputs: &[[u8; 32]]) -> ProofCarryingEnvelope {
        build_pce(
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            vec![1, 2, 3, 4, 5],
            inputs,
            MISSION,
            None,
        )
    }

    fn aggregate_pce(inputs: &[[u8; 32]], parent: [u8; 32]) -> ProofCarryingEnvelope {
        build_pce(
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            aggregate_blob(ProofSystemId::STWO),
            inputs,
            MISSION,
            Some(parent),
        )
    }

    fn signed_proof_intent(intent_id: [u8; 32], payload: &[u8], seq: u64) -> OverlayIntent {
        let sk = SigningKey::from_bytes(&[0xCCu8; 32]);
        let mut intent = OverlayIntent {
            intent_id,
            intent_type: 0x0005,
            mission_id: MISSION,
            sender_id: sk.verifying_key().to_bytes(),
            sequence: seq,
            logical_timestamp: PROOF_TS,
            expiration: 2000,
            payload_root: *blake3::hash(payload).as_bytes(),
            economic_weight: 100,
            execution_class: ExecutionClass::MissionCritical as u16,
            signature: [0u8; 64],
        };
        intent.signature = sk.sign(&intent.to_signing_bytes()).to_bytes();
        intent
    }

    fn encode_submission(
        intent_id: [u8; 32],
        proof_type: u16,
        proof_blob: Vec<u8>,
        inputs: &[[u8; 32]],
    ) -> (Vec<u8>, OverlayIntent) {
        let attachment =
            IntentProofAttachment::new(intent_id, proof_type, proof_blob, inputs.to_vec());
        let payload = attachment.to_canonical_dcs_bytes().unwrap();
        let intent = signed_proof_intent(intent_id, &payload, 1);
        (payload, intent)
    }

    fn run_hook(
        intent: &OverlayIntent,
        payload: &[u8],
        policy: &MissionProofPolicy,
        registry: &VerifierRegistry,
        envelope_replay: &ReplayCache,
    ) -> Result<(), DomError> {
        check_proof_admission(
            intent,
            payload,
            1000,
            &BTreeMap::new(),
            &BTreeMap::new(),
            0,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
            policy,
            registry,
            envelope_replay,
        )
    }

    fn assert_reason(result: Result<(), DomError>, expected: u16) {
        match result {
            Err(DomError::ProofRejected { reason, .. }) => {
                assert_eq!(reason, expected, "wrong refusal reason");
            }
            other => panic!("expected ProofRejected {expected:#06x}, got {other:?}"),
        }
    }

    #[test]
    fn proof_admission_accepts_valid_non_aggregate_submission() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        assert!(matches!(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            Ok(())
        ));
    }

    #[test]
    fn proof_admission_accepts_valid_aggregate_submission() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = aggregate_pce(&inputs, PCE_TOP_LEVEL_AGGREGATE_PARENT);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::AggregatedProof as u16,
            pce_bytes,
            &inputs,
        );
        assert!(matches!(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            Ok(())
        ));
    }

    #[test]
    fn proof_admission_refuses_a_non_proof_submission_intent_type() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, mut intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        intent.intent_type = 0x0001;
        let sk = SigningKey::from_bytes(&[0xCCu8; 32]);
        intent.signature = sk.sign(&intent.to_signing_bytes()).to_bytes();
        assert!(matches!(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            Err(DomError::InvalidIntentType {
                intent_type: 0x0001
            })
        ));
    }

    #[test]
    fn proof_admission_runs_existing_admission_before_the_payload_checks() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, mut intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes.clone(),
            &inputs,
        );
        let policy = dom_policy(MISSION);
        let registry = dom_registry(VerificationResult::Valid);
        let algo = octo_algo_ed25519::ed25519_algorithm_id();

        // Expired at step 2.
        intent.expiration = 1000;
        assert!(matches!(
            run_hook(&intent, &payload, &policy, &registry, &ReplayCache::new()),
            Err(DomError::AdmissionRejected { reason: 0x0001, .. })
        ));

        // Intent replay at step 2.
        let mut replay = ReplayCache::new();
        replay.insert(INTENT_ID, 500);
        let (_, valid_intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes.clone(),
            &inputs,
        );
        assert!(matches!(
            check_proof_admission(
                &valid_intent,
                &payload,
                1000,
                &replay,
                &BTreeMap::new(),
                0,
                &default_config(),
                &algo,
                &policy,
                &registry,
                &ReplayCache::new(),
            ),
            Err(DomError::ReplayDetected { .. })
        ));

        // Stale sequence at step 2.
        let mut sequences = SequenceTracker::new();
        sequences.insert((valid_intent.sender_id, valid_intent.mission_id), 10);
        assert!(matches!(
            check_proof_admission(
                &valid_intent,
                &payload,
                1000,
                &ReplayCache::new(),
                &sequences,
                0,
                &default_config(),
                &algo,
                &policy,
                &registry,
                &ReplayCache::new(),
            ),
            Err(DomError::SequenceInvalid { .. })
        ));
    }

    #[test]
    fn proof_admission_refuses_payload_root_mismatch_0001() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        let mut altered = payload.clone();
        altered[0] ^= 0xFF;
        assert_reason(
            run_hook(
                &intent,
                &altered,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0001,
        );
    }

    #[test]
    fn proof_admission_refuses_attachment_decode_0002() {
        let payload = b"not a canonical attachment".to_vec();
        let intent = signed_proof_intent(INTENT_ID, &payload, 1);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0002,
        );
    }

    #[test]
    fn proof_admission_refuses_attachment_intent_id_mismatch_0003() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let attachment = IntentProofAttachment::new(
            [0x77u8; 32],
            ProofType::InferenceProof as u16,
            pce_bytes,
            inputs,
        );
        let payload = attachment.to_canonical_dcs_bytes().unwrap();
        let intent = signed_proof_intent(INTENT_ID, &payload, 1);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0003,
        );
    }

    #[test]
    fn proof_admission_refuses_intent_proof_type_mismatch_0004() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(INTENT_ID, 0x0099, pce_bytes, &inputs);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0004,
        );
    }

    #[test]
    fn proof_admission_refuses_attachment_structure_0005() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        // Empty public_inputs encodes, but `validate_structure` refuses it.
        let (payload, intent) =
            encode_submission(INTENT_ID, ProofType::InferenceProof as u16, pce_bytes, &[]);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0005,
        );
    }

    #[test]
    fn proof_admission_refuses_mission_policy_proof_type_0006() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        let mut policy = dom_policy(MISSION);
        policy.required_proof_types = vec![ProofType::AggregatedProof as u16];
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &policy,
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0006,
        );
    }

    #[test]
    fn proof_admission_refuses_pce_decode_0007() {
        let inputs = vec![[0xAAu8; 32]];
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            vec![0xFF; 10],
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0007,
        );
    }

    #[test]
    fn proof_admission_refuses_pce_validate_0008() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let mut encoded = pce.to_canonical_dcs_bytes().unwrap();
        // Field 4 (public_input_root) is 32 raw bytes at offset 336..
        assert_eq!(&encoded[332..336], &4u32.to_be_bytes());
        for byte in &mut encoded[336..368] {
            *byte = 0;
        }
        let attachment = IntentProofAttachment::new(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            encoded,
            inputs,
        );
        let payload = attachment.to_canonical_dcs_bytes().unwrap();
        let intent = signed_proof_intent(INTENT_ID, &payload, 1);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0008,
        );
    }

    #[test]
    fn proof_admission_refuses_mission_mismatch_0009() {
        let inputs = vec![[0xAAu8; 32]];
        let other_mission = [0x99u8; 32];

        // PCE names another mission than the intent and policy.
        let pce = build_pce(
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            vec![1, 2, 3, 4, 5],
            &inputs,
            other_mission,
            None,
        );
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0009,
        );

        // PCE matches the intent, but the policy is for another mission.
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(other_mission),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0009,
        );
    }

    #[test]
    fn proof_admission_refuses_envelope_signature_000a() {
        let inputs = vec![[0xAAu8; 32]];
        let mut pce = non_aggregate_pce(&inputs);
        pce.envelope.signature[0] ^= 0xFF;
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x000A,
        );
    }

    #[test]
    fn proof_admission_maps_verify_pce_error_and_invalid() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );

        // No wired backend: verify_pce refuses with NoVerifierWired -> 0x000B.
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &VerifierRegistry::new(),
                &ReplayCache::new(),
            ),
            0x000B,
        );

        // Network mismatch: policy rejects -> verify_pce Err -> 0x000B.
        let mut policy = dom_policy(MISSION);
        policy.network_id = 2;
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &policy,
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x000B,
        );

        // Wired backend returns Invalid -> 0x000C.
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Invalid),
                &ReplayCache::new(),
            ),
            0x000C,
        );
    }

    #[test]
    fn proof_admission_refuses_envelope_replay_000d() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let envelope_id = pce.envelope.envelope_id;
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        let mut envelope_replay = ReplayCache::new();
        envelope_replay.insert(envelope_id, 900);
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &envelope_replay,
            ),
            0x000D,
        );
    }

    #[test]
    fn proof_admission_refuses_aggregate_recursive_invariant_000e() {
        let inputs = vec![[0xAAu8; 32]];

        // AggregatedProof proof_type with a non-Recursive PCE.
        let pce = non_aggregate_pce(&inputs);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::AggregatedProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x000E,
        );

        // Recursive PCE with a non-AggregatedProof proof_type.
        let pce = aggregate_pce(&inputs, PCE_TOP_LEVEL_AGGREGATE_PARENT);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x000E,
        );
    }

    #[test]
    fn proof_admission_refuses_top_level_parent_mismatch_0011() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = aggregate_pce(&inputs, [0xDDu8; 32]);
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::AggregatedProof as u16,
            pce_bytes,
            &inputs,
        );
        assert_reason(
            run_hook(
                &intent,
                &payload,
                &dom_policy(MISSION),
                &dom_registry(VerificationResult::Valid),
                &ReplayCache::new(),
            ),
            0x0011,
        );
    }

    #[test]
    fn aggregate_admission_defensive_checks_cover_000f_0010_0012_0013() {
        let inputs = vec![[0xAAu8; 32]];

        // 0x000F: aggregate decode failure on a top-level-parented PCE.
        let bad_blob = build_pce(
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            vec![0xFF, 0x00],
            &inputs,
            MISSION,
            Some(PCE_TOP_LEVEL_AGGREGATE_PARENT),
        );
        assert_eq!(
            check_aggregate_admission(&bad_blob, &dom_registry(VerificationResult::Valid)),
            Err(0x000F)
        );

        // 0x0010: aggregation_system differs from pce.proof_system_id.
        let wrong_system = build_pce(
            ProofSystemId::STWO,
            ProofCircuitModel::Recursive,
            aggregate_blob(ProofSystemId::PLONK),
            &inputs,
            MISSION,
            Some(PCE_TOP_LEVEL_AGGREGATE_PARENT),
        );
        assert_eq!(
            check_aggregate_admission(&wrong_system, &dom_registry(VerificationResult::Valid)),
            Err(0x0010)
        );

        // 0x0012: verify_aggregated refuses (no wired backend).
        let valid = aggregate_pce(&inputs, PCE_TOP_LEVEL_AGGREGATE_PARENT);
        assert_eq!(
            check_aggregate_admission(&valid, &VerifierRegistry::new()),
            Err(0x0012)
        );

        // 0x0013: verify_aggregated returns Invalid.
        assert_eq!(
            check_aggregate_admission(&valid, &dom_registry(VerificationResult::Invalid)),
            Err(0x0013)
        );

        // The helper agrees with the public standalone verifier.
        assert!(matches!(
            verify_aggregated(
                &AggregatedProof::from_canonical_dcs_bytes(&valid.proof_blob).unwrap(),
                &dom_registry(VerificationResult::Invalid)
            ),
            Ok(VerificationResult::Invalid)
        ));
        assert_eq!(
            check_aggregate_admission(&valid, &dom_registry(VerificationResult::Valid)),
            Ok(())
        );
    }

    #[test]
    fn admit_intent_admits_a_valid_proof_submission_and_records_caches() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let envelope_id = pce.envelope.envelope_id;
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        let sender_id = intent.sender_id;

        let mut pool = MempoolPool::with_defaults();
        let mut replay = ReplayCache::new();
        let mut sequences = SequenceTracker::new();
        let mut envelope_replay = ReplayCache::new();
        let registry = dom_registry(VerificationResult::Valid);
        let policy = dom_policy(MISSION);

        assert!(matches!(
            admit_intent(
                &mut pool,
                intent,
                &payload,
                1000,
                &mut replay,
                &mut sequences,
                &default_config(),
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &policy,
                &registry,
                &mut envelope_replay,
            ),
            Ok(())
        ));
        assert_eq!(pool.total_count(), 1);
        assert_eq!(pool.mission_count(&MISSION), 1);
        assert_eq!(replay.get(&INTENT_ID), Some(&1000));
        assert_eq!(sequences.get(&(sender_id, MISSION)), Some(&1));
        assert_eq!(envelope_replay.get(&envelope_id), Some(&1000));
        assert_eq!(pool.get_ordered(&MISSION)[0].intent_id, INTENT_ID);
    }

    #[test]
    fn admit_intent_keeps_the_non_proof_path_and_does_not_touch_envelope_cache() {
        let (intent, _vk) = make_signed_intent(1, 900, 2000);
        let sender_id = intent.sender_id;
        let mut pool = MempoolPool::with_defaults();
        let mut replay = ReplayCache::new();
        let mut sequences = SequenceTracker::new();
        let mut envelope_replay = ReplayCache::new();
        let registry = dom_registry(VerificationResult::Valid);
        let policy = dom_policy(MISSION);

        assert!(matches!(
            admit_intent(
                &mut pool,
                intent,
                &[],
                1000,
                &mut replay,
                &mut sequences,
                &default_config(),
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &policy,
                &registry,
                &mut envelope_replay,
            ),
            Ok(())
        ));
        assert_eq!(pool.total_count(), 1);
        assert_eq!(replay.get(&[0xAAu8; 32]), Some(&1000));
        assert_eq!(sequences.get(&(sender_id, [0xBBu8; 32])), Some(&1));
        assert!(envelope_replay.is_empty());
    }

    #[test]
    fn admit_intent_records_nothing_before_the_hook_returns_ok() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let envelope_id = pce.envelope.envelope_id;
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();
        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes,
            &inputs,
        );
        let sender_id = intent.sender_id;

        let mut pool = MempoolPool::with_defaults();
        let mut replay = ReplayCache::new();
        let mut sequences = SequenceTracker::new();
        let mut envelope_replay = ReplayCache::new();
        let policy = dom_policy(MISSION);

        // No wired backend: the hook refuses at step 13 (0x000B).
        let refused = admit_intent(
            &mut pool,
            intent.clone(),
            &payload,
            1000,
            &mut replay,
            &mut sequences,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &policy,
            &VerifierRegistry::new(),
            &mut envelope_replay,
        );
        assert_reason(refused, 0x000B);
        assert_eq!(pool.total_count(), 0);
        assert!(replay.is_empty());
        assert!(sequences.is_empty());
        assert!(envelope_replay.is_empty());

        // Retrying the same sequence with a wired backend succeeds.
        assert!(matches!(
            admit_intent(
                &mut pool,
                intent,
                &payload,
                1000,
                &mut replay,
                &mut sequences,
                &default_config(),
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &policy,
                &dom_registry(VerificationResult::Valid),
                &mut envelope_replay,
            ),
            Ok(())
        ));
        assert_eq!(pool.total_count(), 1);
        assert_eq!(replay.get(&INTENT_ID), Some(&1000));
        assert_eq!(sequences.get(&(sender_id, MISSION)), Some(&1));
        assert_eq!(envelope_replay.get(&envelope_id), Some(&1000));
    }

    #[test]
    fn admit_intent_refuses_a_replayed_envelope_for_a_new_intent() {
        let inputs = vec![[0xAAu8; 32]];
        let pce = non_aggregate_pce(&inputs);
        let envelope_id = pce.envelope.envelope_id;
        let pce_bytes = pce.to_canonical_dcs_bytes().unwrap();

        let mut pool = MempoolPool::with_defaults();
        let mut replay = ReplayCache::new();
        let mut sequences = SequenceTracker::new();
        let mut envelope_replay = ReplayCache::new();
        let registry = dom_registry(VerificationResult::Valid);
        let policy = dom_policy(MISSION);

        let (payload, intent) = encode_submission(
            INTENT_ID,
            ProofType::InferenceProof as u16,
            pce_bytes.clone(),
            &inputs,
        );
        assert!(matches!(
            admit_intent(
                &mut pool,
                intent,
                &payload,
                1000,
                &mut replay,
                &mut sequences,
                &default_config(),
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &policy,
                &registry,
                &mut envelope_replay,
            ),
            Ok(())
        ));
        assert_eq!(envelope_replay.get(&envelope_id), Some(&1000));

        // A new intent id, sequence 2, carrying the same PCE envelope.
        let second_intent_id = [0xABu8; 32];
        let attachment = IntentProofAttachment::new(
            second_intent_id,
            ProofType::InferenceProof as u16,
            pce_bytes,
            inputs,
        );
        let second_payload = attachment.to_canonical_dcs_bytes().unwrap();
        let second_intent = signed_proof_intent(second_intent_id, &second_payload, 2);
        let refused = admit_intent(
            &mut pool,
            second_intent,
            &second_payload,
            1000,
            &mut replay,
            &mut sequences,
            &default_config(),
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &policy,
            &registry,
            &mut envelope_replay,
        );
        assert_reason(refused, 0x000D);
        assert_eq!(pool.total_count(), 1);
        assert_eq!(replay.get(&INTENT_ID), Some(&1000));
        assert!(!replay.contains_key(&second_intent_id));
        assert_eq!(
            sequences.get(&(
                SigningKey::from_bytes(&[0xCCu8; 32])
                    .verifying_key()
                    .to_bytes(),
                MISSION
            )),
            Some(&1)
        );
        assert_eq!(envelope_replay.len(), 1);
    }
}
