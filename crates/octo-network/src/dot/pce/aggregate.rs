//! Recursive Proof Aggregation (RFC-0859 §7)

use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::proof_type::{ProofSystemId, VerificationResult};
use crate::dot::pce::registry::VerifierRegistry;
use crate::dot::pce::verify::{compute_merkle_root_domain, PCE_AGGREGATION_DOMAIN};
use crate::dot::pce::MAX_AGGREGATION_PROOFS;
use crate::dot::pce::MAX_PROOF_BLOB_SIZE;

/// An aggregated proof combining multiple envelope proofs (RFC-0859 §7.1).
///
/// This record carries no signature, mission id or network id and is not
/// independently authenticated. RFC-0859 v2.1.3 specifies the canonical DCS
/// encoding (§7.1.1) and aggregate admission path (§7.4), and routes a
/// `Recursive` PCE's `proof_blob` through
/// `AggregatedProof::from_canonical_dcs_bytes` and `verify_aggregate` in
/// `verify_pce` step 5; none of that is implemented in this crate yet. Until
/// the implementation mission lands it, this type has no canonical wire
/// encoding, `verify_pce` does not parse `proof_blob`, and an admitting
/// caller must decode the aggregate and run
/// [`AggregatedProof::verify_structure`] / `verify_aggregated` itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregatedProof {
    /// Commitments to the inner proofs being aggregated
    pub inner_proof_commitments: Vec<[u8; 32]>,
    /// The aggregated proof blob
    pub aggregated_blob: Vec<u8>,
    /// The aggregation proof system
    pub aggregation_system: u16,
    /// Merkle root of `inner_proof_commitments`
    pub aggregated_public_input_root: [u8; 32],
    /// Number of proofs aggregated
    pub proof_count: u32,
}

impl AggregatedProof {
    /// Verify the aggregated proof structure and root derivation.
    ///
    /// `aggregated_public_input_root` MUST equal the
    /// `cipherocto/pce/aggregation/v1`-domain Merkle root of
    /// `inner_proof_commitments` (§2.1 rules) so the verifier can recompute
    /// the root from the leaves the record carries (RFC-0859 §7.2). Structural
    /// checking is O(`proof_count`); it is not a signature or mission check.
    pub fn verify_structure(&self) -> Result<(), PceError> {
        if self.proof_count == 0 {
            return Err(PceError::AggregationError {
                reason: "zero proofs aggregated".into(),
            });
        }
        if self.proof_count as usize > MAX_AGGREGATION_PROOFS {
            return Err(PceError::AggregationError {
                reason: format!(
                    "proof_count {} exceeds MAX_AGGREGATION_PROOFS {}",
                    self.proof_count, MAX_AGGREGATION_PROOFS
                ),
            });
        }
        if self.inner_proof_commitments.len() != self.proof_count as usize {
            return Err(PceError::AggregationError {
                reason: format!(
                    "commitment count {} != proof_count {}",
                    self.inner_proof_commitments.len(),
                    self.proof_count
                ),
            });
        }
        if self.aggregated_blob.is_empty() {
            return Err(PceError::MalformedProof("empty aggregated_blob".into()));
        }
        if self.aggregated_blob.len() > MAX_PROOF_BLOB_SIZE {
            return Err(PceError::ProofBlobTooLarge {
                actual: self.aggregated_blob.len(),
                limit: MAX_PROOF_BLOB_SIZE,
            });
        }
        if ProofSystemId::from_u16(self.aggregation_system).is_none() {
            return Err(PceError::UnsupportedSystem(self.aggregation_system));
        }
        let expected_root =
            compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &self.inner_proof_commitments);
        if expected_root != self.aggregated_public_input_root {
            return Err(PceError::AggregationError {
                reason:
                    "aggregated_public_input_root does not match Merkle(inner_proof_commitments)"
                        .into(),
            });
        }
        Ok(())
    }
}

/// Aggregate multiple Proof-Carrying Envelopes into a single AggregatedProof.
///
/// Verifies each inner envelope's structure and commitment, bounds the
/// batch (`1..=MAX_AGGREGATION_PROOFS`), and then refuses at the recursive
/// proving step: inner proof verification and recursive proving require a
/// wired backend, and no proof-system backend lives in this crate
/// (RFC-0859 §7.2). It does not fabricate an aggregated blob.
pub fn aggregate_proofs(
    pces: &[ProofCarryingEnvelope],
    aggregation_system: ProofSystemId,
) -> Result<AggregatedProof, PceError> {
    if pces.is_empty() {
        return Err(PceError::AggregationError {
            reason: "no envelopes to aggregate".into(),
        });
    }
    if pces.len() > MAX_AGGREGATION_PROOFS {
        return Err(PceError::AggregationError {
            reason: format!(
                "{} envelopes exceed MAX_AGGREGATION_PROOFS {}",
                pces.len(),
                MAX_AGGREGATION_PROOFS
            ),
        });
    }
    for pce in pces {
        pce.validate()?;
    }
    // No recursive prover/verifier backend is wired in this crate.
    Err(PceError::NoVerifierWired(aggregation_system.as_u16()))
}

/// Verify an aggregated proof (RFC-0859 §7.3).
///
/// Structural and root checks run first; the cryptographic verdict requires a
/// wired verifier backend, so an unwired system returns
/// [`PceError::NoVerifierWired`].
pub fn verify_aggregated(
    agg: &AggregatedProof,
    registry: &VerifierRegistry,
) -> Result<VerificationResult, PceError> {
    agg.verify_structure()?;
    let entry = registry
        .lookup(agg.aggregation_system)
        .ok_or(PceError::NoVerifierWired(agg.aggregation_system))?;
    let _verification_key: &[u8] = &entry.verification_key;
    Err(PceError::NoVerifierWired(agg.aggregation_system))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot::envelope::{DeterministicEnvelope, MessageType};
    use crate::dot::pce::proof_type::ProofCircuitModel;
    use crate::dot::pce::registry::VerifierEntry;

    fn make_pce(proof_data: &[u8], input_root: [u8; 32]) -> ProofCarryingEnvelope {
        let envelope = DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [0u8; 32],
            mission_id: [0u8; 32],
            source_peer: [0u8; 32],
            origin_gateway: [0u8; 32],
            logical_timestamp: 0,
            ttl_hops: 10,
            payload_hash: [0u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        };
        ProofCarryingEnvelope::new(
            envelope,
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            proof_data.to_vec(),
        )
        .unwrap()
        .with_public_input_root(input_root)
    }

    fn make_agg(commitments: Vec<[u8; 32]>) -> AggregatedProof {
        let root = compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &commitments);
        AggregatedProof {
            proof_count: commitments.len() as u32,
            inner_proof_commitments: commitments,
            aggregated_blob: vec![1, 2, 3],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: root,
        }
    }

    #[test]
    fn test_aggregate_valid_inputs_refuses_without_backend() {
        let pces = vec![
            make_pce(&[1, 2], [0xAAu8; 32]),
            make_pce(&[3, 4], [0xBBu8; 32]),
            make_pce(&[5, 6], [0xCCu8; 32]),
        ];
        assert!(matches!(
            aggregate_proofs(&pces, ProofSystemId::STWO),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
    }

    #[test]
    fn test_aggregate_empty_fails() {
        let result = aggregate_proofs(&[], ProofSystemId::STWO);
        assert!(matches!(result, Err(PceError::AggregationError { .. })));
    }

    #[test]
    fn test_aggregate_invalid_inner_commitment_fails() {
        let mut pce = make_pce(&[1, 2], [0xAAu8; 32]);
        pce.proof_commitment = [0xFFu8; 32];
        assert!(matches!(
            aggregate_proofs(&[pce], ProofSystemId::STWO),
            Err(PceError::CommitmentMismatch)
        ));
    }

    #[test]
    fn test_aggregate_count_bound() {
        let pce = make_pce(&[1, 2], [0xAAu8; 32]);
        let pces = vec![pce; MAX_AGGREGATION_PROOFS + 1];
        assert!(matches!(
            aggregate_proofs(&pces, ProofSystemId::STWO),
            Err(PceError::AggregationError { .. })
        ));
    }

    #[test]
    fn test_aggregated_proof_verify_structure_valid() {
        let agg = make_agg(vec![[0xA1u8; 32], [0xB2u8; 32]]);
        assert!(agg.verify_structure().is_ok());
    }

    #[test]
    fn test_aggregated_proof_verify_structure_wrong_root() {
        let mut agg = make_agg(vec![[0xA1u8; 32], [0xB2u8; 32]]);
        agg.aggregated_public_input_root = [0u8; 32];
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::AggregationError { .. })
        ));
    }

    #[test]
    fn test_aggregated_proof_verify_structure_zero_proofs() {
        let agg = AggregatedProof {
            inner_proof_commitments: vec![],
            aggregated_blob: vec![1, 2, 3],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &[]),
            proof_count: 0,
        };
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::AggregationError { .. })
        ));
    }

    #[test]
    fn test_aggregated_proof_verify_structure_count_mismatch() {
        let agg = AggregatedProof {
            inner_proof_commitments: vec![[0u8; 32]], // 1 commitment
            aggregated_blob: vec![1, 2, 3],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: compute_merkle_root_domain(
                PCE_AGGREGATION_DOMAIN,
                &[[0u8; 32]],
            ),
            proof_count: 2, // claims 2
        };
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::AggregationError { .. })
        ));
    }

    #[test]
    fn test_aggregated_proof_verify_empty_blob() {
        let agg = AggregatedProof {
            inner_proof_commitments: vec![[0xA1u8; 32]],
            aggregated_blob: vec![],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: compute_merkle_root_domain(
                PCE_AGGREGATION_DOMAIN,
                &[[0xA1u8; 32]],
            ),
            proof_count: 1,
        };
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_aggregated_proof_verify_unsupported_system() {
        let mut agg = make_agg(vec![[0xA1u8; 32]]);
        agg.aggregation_system = 0x0099;
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::UnsupportedSystem(0x0099))
        ));
    }

    #[test]
    fn test_aggregated_root_rejects_public_inputs_domain() {
        let commitments = vec![[0xA1u8; 32], [0xB2u8; 32]];
        let mut agg = make_agg(commitments.clone());
        // A root computed under the public-inputs domain must not verify as
        // an aggregation root.
        agg.aggregated_public_input_root =
            crate::dot::pce::verify::compute_merkle_root(&commitments);
        assert!(matches!(
            agg.verify_structure(),
            Err(PceError::AggregationError { .. })
        ));
    }

    #[test]
    fn test_verify_aggregated_refuses_without_backend() {
        let agg = make_agg(vec![[0xA1u8; 32], [0xB2u8; 32]]);
        let mut reg = VerifierRegistry::new();
        reg.register(VerifierEntry {
            proof_system: ProofSystemId::STWO,
            verification_key: vec![0xAA; 32],
            registered_at: 100,
            expires_at: None,
        });
        assert!(matches!(
            verify_aggregated(&agg, &reg),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
        assert!(matches!(
            verify_aggregated(&agg, &VerifierRegistry::new()),
            Err(PceError::NoVerifierWired(id)) if id == ProofSystemId::STWO.as_u16()
        ));
    }
}
