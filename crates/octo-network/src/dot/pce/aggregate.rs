//! Recursive Proof Aggregation (RFC-0859 §7)

use crate::dot::pce::dcs::{push_field, push_vec32, serialize_blob, Cursor};
use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::proof_type::{ProofSystemId, VerificationResult};
use crate::dot::pce::registry::VerifierRegistry;
use crate::dot::pce::verify::{compute_merkle_root_domain, PCE_AGGREGATION_DOMAIN};
use crate::dot::pce::MAX_AGGREGATION_PROOFS;
use crate::dot::pce::MAX_PROOF_BLOB_SIZE;

/// Fixed domain-separated sentinel carried as the parent commitment of a
/// top-level aggregate PCE (RFC-0859 §7.1).
pub const PCE_TOP_LEVEL_AGGREGATE_PARENT: [u8; 32] = [
    0xc6, 0xca, 0x4a, 0x2e, 0xc5, 0x9a, 0xca, 0x37, 0xb7, 0x1b, 0x5a, 0x11, 0x18, 0x0b, 0x97, 0xa8,
    0xaa, 0x15, 0x76, 0x89, 0xc6, 0x8a, 0xb2, 0x00, 0x44, 0x54, 0xbf, 0x85, 0x50, 0x8c, 0x24, 0xc6,
];

/// An aggregated proof combining multiple envelope proofs (RFC-0859 §7.1).
///
/// This record carries no signature, mission id or network id and is not
/// independently authenticated. It is admitted only inside a signed
/// `ProofCarryingEnvelope` (`execution_model = Recursive`), whose
/// `proof_blob` is its canonical DCS encoding (§7.1.1); `verify_pce` step 5
/// decodes it and calls the backend's `verify_aggregate`.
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
        // Whole canonical encoding length is 66 + 32*proof_count +
        // aggregated_blob.len() (RFC-0859 §7.1.1); the effective blob limit is
        // MAX_PROOF_BLOB_SIZE - 66 - 32*proof_count.
        let effective_limit = MAX_PROOF_BLOB_SIZE
            .saturating_sub(66)
            .saturating_sub(32 * self.proof_count as usize);
        if self.aggregated_blob.len() > effective_limit {
            return Err(PceError::ProofBlobTooLarge {
                actual: self.aggregated_blob.len(),
                limit: effective_limit,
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

    /// Canonical DCS encoding of the aggregate (RFC-0859 §7.1.1).
    ///
    /// Calls [`Self::verify_structure`] first and refuses an invalid
    /// aggregate rather than encoding it. Field ids 1–5 in declared order:
    /// commitments (`DVEC<32-byte>`), `aggregated_blob` (RFC-0127 `Blob`),
    /// `aggregation_system` (u16), `aggregated_public_input_root` (32 raw
    /// bytes), `proof_count` (u32).
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, PceError> {
        self.verify_structure()?;
        let mut commitments = Vec::with_capacity(4 + 32 * self.inner_proof_commitments.len());
        push_vec32(&mut commitments, &self.inner_proof_commitments);
        let blob = serialize_blob(&self.aggregated_blob, MAX_PROOF_BLOB_SIZE)?;
        let mut out = Vec::new();
        push_field(&mut out, 1, &commitments);
        push_field(&mut out, 2, &blob);
        push_field(&mut out, 3, &self.aggregation_system.to_be_bytes());
        push_field(&mut out, 4, &self.aggregated_public_input_root);
        push_field(&mut out, 5, &self.proof_count.to_be_bytes());
        Ok(out)
    }

    /// Decode a canonical aggregate (RFC-0859 §7.1.1).
    ///
    /// Expects field ids 1–5 in order and then calls
    /// [`Self::verify_structure`]. Every failure (layout, bound, or structural)
    /// is returned as `Err(PceError::MalformedProof(...))` carrying the
    /// underlying reason, so a caller of the codec observes one error variant
    /// for every malformed aggregate.
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, PceError> {
        fn decode(bytes: &[u8]) -> Result<AggregatedProof, PceError> {
            let mut cursor = Cursor::new(bytes);
            cursor.field_id(1)?;
            let inner_proof_commitments = cursor.vec32(MAX_AGGREGATION_PROOFS)?;
            cursor.field_id(2)?;
            let aggregated_blob = cursor.blob(MAX_PROOF_BLOB_SIZE)?;
            if aggregated_blob.is_empty() {
                return Err(PceError::MalformedProof("empty aggregated_blob".into()));
            }
            cursor.field_id(3)?;
            let aggregation_system = cursor.u16()?;
            cursor.field_id(4)?;
            let aggregated_public_input_root = cursor.array32()?;
            cursor.field_id(5)?;
            let proof_count = cursor.u32()?;
            cursor.finish()?;
            Ok(AggregatedProof {
                inner_proof_commitments,
                aggregated_blob,
                aggregation_system,
                aggregated_public_input_root,
                proof_count,
            })
        }
        let aggregate = decode(bytes).map_err(|e| PceError::MalformedProof(e.to_string()))?;
        aggregate
            .verify_structure()
            .map_err(|e| PceError::MalformedProof(e.to_string()))?;
        Ok(aggregate)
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
/// Structural and root checks run first; the cryptographic verdict comes from
/// the registered backend. An absent entry or a `None` backend is
/// [`PceError::NoVerifierWired`].
pub fn verify_aggregated(
    agg: &AggregatedProof,
    registry: &VerifierRegistry,
) -> Result<VerificationResult, PceError> {
    agg.verify_structure()?;
    let entry = registry
        .lookup(agg.aggregation_system)
        .ok_or(PceError::NoVerifierWired(agg.aggregation_system))?;
    let backend = entry
        .backend
        .as_ref()
        .ok_or(PceError::NoVerifierWired(agg.aggregation_system))?;
    backend.verify_aggregate(&entry.verification_key, agg)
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
            backend: None,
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

    fn hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn vector_aggregate() -> AggregatedProof {
        let commitments = vec![[0x11u8; 32], [0x22u8; 32]];
        let root = compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &commitments);
        AggregatedProof {
            inner_proof_commitments: commitments,
            aggregated_blob: vec![0xAA, 0xBB, 0xCC],
            aggregation_system: 0x0001,
            aggregated_public_input_root: root,
            proof_count: 2,
        }
    }

    #[test]
    fn test_aggregated_proof_vector_encoding() {
        let agg = vector_aggregate();
        assert_eq!(
            hex_string(&agg.aggregated_public_input_root),
            "98bedc1bdcdee615ef55abb2de0f115872d60ed9322d4a32a1c18782c7c018bf"
        );
        let encoded = agg.to_canonical_dcs_bytes().unwrap();
        assert_eq!(encoded.len(), 133);
        assert_eq!(
            hex_string(&encoded),
            "0000000100000002111111111111111111111111111111111111111111111111111111111111111122222222222222222222222222222222222222222222222222222222222222220000000200000003aabbcc0000000300010000000498bedc1bdcdee615ef55abb2de0f115872d60ed9322d4a32a1c18782c7c018bf0000000500000002"
        );
        assert_eq!(
            AggregatedProof::from_canonical_dcs_bytes(&encoded).unwrap(),
            agg
        );
    }

    #[test]
    fn test_aggregated_proof_codec_refusals() {
        let agg = vector_aggregate();
        let encoded = agg.to_canonical_dcs_bytes().unwrap();

        // Trailing byte.
        let mut trailing = encoded.clone();
        trailing.push(0x00);
        assert!(matches!(
            AggregatedProof::from_canonical_dcs_bytes(&trailing),
            Err(PceError::MalformedProof(_))
        ));

        // Wrong field id: field 1's id -> 2.
        let mut wrong_id = encoded.clone();
        wrong_id[3] = 2;
        assert!(matches!(
            AggregatedProof::from_canonical_dcs_bytes(&wrong_id),
            Err(PceError::MalformedProof(_))
        ));

        // Zero blob length.
        let mut zero_blob = encoded.clone();
        // field 2 blob length is at offset 72 + 4 = 76.
        zero_blob[76..80].copy_from_slice(&0u32.to_be_bytes());
        assert!(matches!(
            AggregatedProof::from_canonical_dcs_bytes(&zero_blob),
            Err(PceError::MalformedProof(_))
        ));

        // Commitments count > MAX_AGGREGATION_PROOFS.
        let mut too_many = encoded;
        too_many[4..8].copy_from_slice(&((MAX_AGGREGATION_PROOFS as u32) + 1).to_be_bytes());
        assert!(matches!(
            AggregatedProof::from_canonical_dcs_bytes(&too_many),
            Err(PceError::MalformedProof(_))
        ));

        // A structurally invalid aggregate is wrapped as MalformedProof by
        // the decoder (wrong root).
        let mut bad_root = vector_aggregate();
        bad_root.aggregated_public_input_root = [0u8; 32];
        assert!(matches!(
            bad_root.to_canonical_dcs_bytes(),
            Err(PceError::AggregationError { .. })
        ));
        let mut tampered = agg.to_canonical_dcs_bytes().unwrap();
        let root_offset = 72 + 11 + 6 + 4;
        tampered[root_offset] ^= 0xFF;
        assert!(matches!(
            AggregatedProof::from_canonical_dcs_bytes(&tampered),
            Err(PceError::MalformedProof(_))
        ));
    }

    #[test]
    fn test_aggregated_proof_total_encoding_boundary() {
        // effective blob limit = 16_777_150 - 32*proof_count
        let proof_count = 1u32;
        let effective = 16_777_150usize - 32 * proof_count as usize;
        let commitments = vec![[0xA1u8; 32]];
        let root = compute_merkle_root_domain(PCE_AGGREGATION_DOMAIN, &commitments);

        let taken = AggregatedProof {
            inner_proof_commitments: commitments.clone(),
            aggregated_blob: vec![0u8; effective],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: root,
            proof_count,
        };
        assert_eq!(taken.verify_structure(), Ok(()));

        let refused = AggregatedProof {
            inner_proof_commitments: commitments,
            aggregated_blob: vec![0u8; effective + 1],
            aggregation_system: ProofSystemId::STWO.as_u16(),
            aggregated_public_input_root: root,
            proof_count,
        };
        assert_eq!(
            refused.verify_structure(),
            Err(PceError::ProofBlobTooLarge {
                actual: effective + 1,
                limit: effective,
            })
        );

        // Limit at the largest allowed proof_count: 16_744_382.
        assert_eq!(16_777_150usize - 32 * MAX_AGGREGATION_PROOFS, 16_744_382);
    }
}
