//! Bandwidth Proof (RFC-0860 §3.3)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::error::PoRelayError;
use super::merkle::merkle_root;

/// Domain tag for the bandwidth proof signature preimage.
pub const BANDWIDTH_PROOF_TAG: &[u8] = b"ocrelay:bandwidth:proof";
/// Domain tag for the bandwidth leaf.
pub const BANDWIDTH_LEAF_TAG: &[u8] = b"ocrelay:bw:leaf";
/// Domain tag for the destination receipt hash.
pub const BANDWIDTH_RECEIPT_TAG: &[u8] = b"ocrelay:bw:receipt";
/// Domain tag for the §3.1 destination receipt preimage.
pub const BANDWIDTH_DEST_RECEIPT_TAG: &[u8] = b"ocrelay:forward:receipt";

/// Bandwidth Proof — proves the volume of data a gateway relayed.
///
/// 9 fields per RFC-0860 §3.3. `relay_merkle_root` commits to canonical
/// anchored leaf records `(envelope_hash, byte_count, source_peer,
/// destination, destination_receipt_hash)`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct BandwidthProof {
    /// Gateway being attested
    pub gateway_id: [u8; 32],
    /// Time window start (logical seconds)
    pub window_start: u64,
    /// Time window end (logical seconds)
    pub window_end: u64,
    /// Number of envelopes relayed
    pub envelope_count: u64,
    /// Total bytes relayed (sum of canonical envelope sizes)
    pub bytes_relayed: u64,
    /// Number of distinct source peers in verified leaves
    pub source_diversity: u32,
    /// Number of distinct destinations in verified leaves
    pub destination_diversity: u32,
    /// Merkle root of canonical anchored leaf records
    pub relay_merkle_root: [u8; 32],
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:bandwidth:proof" || canonical_bytes(all fields preceding signature))
    #[serde(with = "serde_bytes")]
    pub signature: [u8; 64],
}

/// Canonical anchored bandwidth leaf record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandwidthLeafRecord {
    /// BLAKE3-256 of the relayed envelope
    pub envelope_hash: [u8; 32],
    /// Canonical envelope byte length
    pub byte_count: u64,
    /// Envelope source identity
    pub source_peer: [u8; 32],
    /// Destination gateway identity
    pub destination: [u8; 32],
    /// BLAKE3-256("ocrelay:bw:receipt" || destination_receipt)
    pub destination_receipt_hash: [u8; 32],
}

/// One witnessed leaf plus its anchoring destination receipt and preimage fields.
#[derive(Clone, Debug)]
pub struct BandwidthLeafWitness {
    /// Leaf record committed by `relay_merkle_root`
    pub leaf: BandwidthLeafRecord,
    /// Destination receipt signature bytes
    pub destination_receipt: [u8; 64],
    /// Relay gateway named by the receipt (must equal the proof's gateway_id)
    pub relay_gateway: [u8; 32],
    /// Receipt epoch field
    pub epoch: u64,
    /// Receipt logical timestamp field
    pub logical_timestamp: u64,
    /// Receipt sequence field
    pub sequence: u64,
}

/// Complete §3.3 witness: the anchored leaf records plus receipts and keys.
#[derive(Clone, Debug, Default)]
pub struct BandwidthWitness {
    /// Anchored leaves committed by `relay_merkle_root`
    pub leaves: Vec<BandwidthLeafWitness>,
}

/// Canonical anchored bandwidth leaf:
/// BLAKE3-256("ocrelay:bw:leaf" || envelope_hash || byte_count_be ||
/// source_peer || destination || destination_receipt_hash)
pub fn bandwidth_leaf(record: &BandwidthLeafRecord) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BANDWIDTH_LEAF_TAG);
    hasher.update(&record.envelope_hash);
    hasher.update(&record.byte_count.to_be_bytes());
    hasher.update(&record.source_peer);
    hasher.update(&record.destination);
    hasher.update(&record.destination_receipt_hash);
    *hasher.finalize().as_bytes()
}

/// Destination receipt hash:
/// BLAKE3-256("ocrelay:bw:receipt" || destination_receipt)
pub fn bandwidth_receipt_hash(destination_receipt: &[u8; 64]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BANDWIDTH_RECEIPT_TAG);
    hasher.update(destination_receipt);
    *hasher.finalize().as_bytes()
}

impl BandwidthProof {
    /// Canonical bytes of every field preceding `signature`:
    /// 32+8+8+8+8+4+4+32 = 104 bytes.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(104);
        buf.extend_from_slice(&self.gateway_id);
        buf.extend_from_slice(&self.window_start.to_be_bytes());
        buf.extend_from_slice(&self.window_end.to_be_bytes());
        buf.extend_from_slice(&self.envelope_count.to_be_bytes());
        buf.extend_from_slice(&self.bytes_relayed.to_be_bytes());
        buf.extend_from_slice(&self.source_diversity.to_be_bytes());
        buf.extend_from_slice(&self.destination_diversity.to_be_bytes());
        buf.extend_from_slice(&self.relay_merkle_root);
        buf
    }

    /// Domain-separated proof signing message:
    /// BLAKE3-256("ocrelay:bandwidth:proof" || canonical_bytes).
    pub fn signing_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(BANDWIDTH_PROOF_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// RFC-0860 §5.3 `commitment(P)` for L1 aggregation:
    /// BLAKE3-256("ocrelay:agg:child" || canonical_bytes(P)), signature excluded.
    pub fn aggregate_child_commitment(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"ocrelay:agg:child");
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Whether this proof's window lies wholly inside epoch `epoch`.
    pub fn window_in_epoch(&self, epoch_seconds: u64, epoch: u64) -> bool {
        if epoch_seconds == 0 {
            return false;
        }
        let start = epoch.saturating_mul(epoch_seconds);
        let end = start.saturating_add(epoch_seconds);
        self.window_start >= start && self.window_end <= end
    }

    /// Whether this proof's window is one window of the fixed grid
    /// `[k * window_seconds, (k + 1) * window_seconds)`.
    pub fn is_on_grid(&self, window_seconds: u64) -> bool {
        window_seconds >= 3600
            && window_seconds.is_multiple_of(3600)
            && self.window_start.is_multiple_of(window_seconds)
            && self.window_end.saturating_sub(self.window_start) == window_seconds
    }

    /// Compute bandwidth efficiency score (bytes per envelope, 0-1000 scale)
    pub fn efficiency_score(&self) -> u16 {
        if self.envelope_count == 0 {
            return 0;
        }
        let avg_size = self.bytes_relayed / self.envelope_count;
        // Normalize: 1KB per envelope = 1000
        let score = avg_size.saturating_mul(1000) / 1024;
        score.min(1000) as u16
    }

    /// Verify the Ed25519 signature over the domain-separated preimage.
    pub fn verify_signature(&self, algorithm: &octo_ident::AlgorithmId, public_key: &[u8]) -> bool {
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            public_key,
            &self.signing_message(),
            &self.signature,
        )
        .is_ok()
    }

    /// Whether this grid window lies wholly inside the current epoch or the
    /// immediately preceding epoch. `window_seconds` must be a multiple of
    /// 3600 and divide `epoch_seconds` (RFC-0860 §3.4 parameter invariant).
    pub fn window_is_fresh(
        &self,
        epoch_seconds: u64,
        window_seconds: u64,
        current_epoch: u64,
    ) -> bool {
        if window_seconds < 3600
            || !window_seconds.is_multiple_of(3600)
            || epoch_seconds == 0
            || !epoch_seconds.is_multiple_of(window_seconds)
        {
            return false;
        }
        self.window_in_epoch(epoch_seconds, current_epoch)
            || (current_epoch > 0
                && self.window_in_epoch(epoch_seconds, current_epoch.saturating_sub(1)))
    }

    /// Replay key for the once-per-window acceptance rule.
    pub fn replay_key(&self) -> ([u8; 32], u64, u64) {
        (self.gateway_id, self.window_start, self.window_end)
    }

    /// Verify this proof against its complete §3.3 witness: proof signature,
    /// grid window, receipt hashes and signatures bound to the leaf's
    /// destination identity, distinct leaves, Merkle root, recomputed envelope
    /// count, bytes, source and destination diversity.
    pub fn verify_with_witness(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &BandwidthWitness,
        destination_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        window_seconds: u64,
    ) -> Result<(), PoRelayError> {
        if !self.verify_signature(algorithm, gateway_public_key) {
            return Err(PoRelayError::InvalidSignature);
        }
        if !self.is_on_grid(window_seconds) {
            return Err(PoRelayError::InvalidEpoch {
                got: self.window_start,
                min: 0,
                max: window_seconds,
            });
        }

        let mut leaf_hashes = Vec::with_capacity(witness.leaves.len());
        let mut seen_receipts = BTreeSet::new();
        let mut sources = BTreeSet::new();
        let mut destinations = BTreeSet::new();
        let mut total_bytes: u64 = 0;
        for leaf_witness in &witness.leaves {
            let record = &leaf_witness.leaf;
            if leaf_witness.relay_gateway != self.gateway_id {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "receipt relay_gateway mismatch",
                });
            }
            if leaf_witness.logical_timestamp < self.window_start
                || leaf_witness.logical_timestamp >= self.window_end
            {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "receipt timestamp outside window",
                });
            }
            let receipt_hash = bandwidth_receipt_hash(&leaf_witness.destination_receipt);
            if receipt_hash != record.destination_receipt_hash {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "destination_receipt_hash mismatch",
                });
            }
            let mut hasher = blake3::Hasher::new();
            hasher.update(BANDWIDTH_DEST_RECEIPT_TAG);
            hasher.update(&record.envelope_hash);
            hasher.update(&leaf_witness.relay_gateway);
            hasher.update(&record.byte_count.to_be_bytes());
            hasher.update(&record.source_peer);
            hasher.update(&leaf_witness.epoch.to_be_bytes());
            hasher.update(&leaf_witness.logical_timestamp.to_be_bytes());
            hasher.update(&leaf_witness.sequence.to_be_bytes());
            let receipt_message = *hasher.finalize().as_bytes();
            let Some(destination_key) = destination_keys.get(&record.destination) else {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "destination public key missing",
                });
            };
            if octo_algo_ed25519::verify_dispatch(
                algorithm,
                destination_key,
                &receipt_message,
                &leaf_witness.destination_receipt,
            )
            .is_err()
            {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "destination receipt signature invalid",
                });
            }
            if !seen_receipts.insert((record.envelope_hash, leaf_witness.destination_receipt)) {
                return Err(PoRelayError::ReplayDetected {
                    gateway_id: self.gateway_id,
                });
            }
            total_bytes =
                total_bytes
                    .checked_add(record.byte_count)
                    .ok_or(PoRelayError::InvalidAnchor {
                        reason: "bytes_relayed overflow",
                    })?;
            sources.insert(record.source_peer);
            destinations.insert(record.destination);
            leaf_hashes.push(bandwidth_leaf(record));
        }

        if merkle_root(&leaf_hashes) != self.relay_merkle_root {
            return Err(PoRelayError::InvalidAnchor {
                reason: "relay_merkle_root mismatch",
            });
        }
        if leaf_hashes.len() as u64 != self.envelope_count {
            return Err(PoRelayError::InvalidAnchor {
                reason: "envelope_count mismatch",
            });
        }
        if total_bytes != self.bytes_relayed {
            return Err(PoRelayError::InvalidAnchor {
                reason: "bytes_relayed mismatch",
            });
        }
        if sources.len() as u32 != self.source_diversity {
            return Err(PoRelayError::DiversityViolation {
                reason: "source_diversity mismatch",
            });
        }
        if destinations.len() as u32 != self.destination_diversity {
            return Err(PoRelayError::DiversityViolation {
                reason: "destination_diversity mismatch",
            });
        }
        Ok(())
    }

    /// Full live verification: the structural witness check plus the §3.3
    /// epoch-freshness guard and the once-per-`(gateway_id, window_start,
    /// window_end)` replay set.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_live(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &BandwidthWitness,
        destination_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        window_seconds: u64,
        epoch_seconds: u64,
        current_epoch: u64,
        accepted_windows: &mut BTreeSet<([u8; 32], u64, u64)>,
    ) -> Result<(), PoRelayError> {
        if !self.window_is_fresh(epoch_seconds, window_seconds, current_epoch) {
            return Err(PoRelayError::InvalidEpoch {
                got: self.window_start,
                min: current_epoch
                    .saturating_sub(1)
                    .saturating_mul(epoch_seconds),
                max: current_epoch
                    .saturating_add(1)
                    .saturating_mul(epoch_seconds),
            });
        }
        let key = self.replay_key();
        if accepted_windows.contains(&key) {
            return Err(PoRelayError::ReplayDetected {
                gateway_id: self.gateway_id,
            });
        }
        self.verify_with_witness(
            algorithm,
            gateway_public_key,
            witness,
            destination_keys,
            window_seconds,
        )?;
        accepted_windows.insert(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_proof() -> BandwidthProof {
        BandwidthProof {
            gateway_id: [0u8; 32],
            window_start: 0,
            window_end: 100,
            envelope_count: 50,
            bytes_relayed: 51200,
            source_diversity: 5,
            destination_diversity: 3,
            relay_merkle_root: [0u8; 32],
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_signing_bytes_size() {
        let proof = sample_proof();
        assert_eq!(proof.canonical_bytes().len(), 104);
        assert_eq!(proof.signing_message().len(), 32);
    }

    #[test]
    fn test_window_grid() {
        let mut proof = sample_proof();
        proof.window_start = 3600;
        proof.window_end = 7200;
        assert!(proof.is_on_grid(3600));
        assert!(!proof.is_on_grid(7200));
    }

    #[test]
    fn test_leaf_is_domain_tagged_and_covers_anchor_fields() {
        let record = BandwidthLeafRecord {
            envelope_hash: [0x01u8; 32],
            byte_count: 512,
            source_peer: [0x02u8; 32],
            destination: [0x03u8; 32],
            destination_receipt_hash: [0x04u8; 32],
        };
        let leaf = bandwidth_leaf(&record);
        let mut changed = record.clone();
        changed.destination = [0x05u8; 32];
        assert_ne!(leaf, bandwidth_leaf(&changed));
        let mut changed = record.clone();
        changed.source_peer = [0x06u8; 32];
        assert_ne!(leaf, bandwidth_leaf(&changed));
    }

    #[test]
    fn test_window_is_fresh_requires_window_to_divide_epoch() {
        let mut proof = sample_proof();
        proof.window_start = 0;
        proof.window_end = 7_200;
        // 7200 is a multiple of 3600 but does not divide 10800.
        assert!(!proof.window_is_fresh(10_800, 7_200, 0));
        assert!(proof.window_is_fresh(7_200, 7_200, 0));
    }

    #[test]
    fn test_verify_with_witness_ok() {
        use ed25519_dalek::{Signer, SigningKey};
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let gw_sk = SigningKey::from_bytes(&[0x11u8; 32]);
        let dest_sk = SigningKey::from_bytes(&[0x22u8; 32]);

        let leaf = BandwidthLeafRecord {
            envelope_hash: [0x01u8; 32],
            byte_count: 256,
            source_peer: [0x02u8; 32],
            destination: [0x03u8; 32],
            destination_receipt_hash: [0u8; 32],
        };
        let mut hasher = blake3::Hasher::new();
        hasher.update(BANDWIDTH_DEST_RECEIPT_TAG);
        hasher.update(&leaf.envelope_hash);
        hasher.update(&[0x42u8; 32]);
        hasher.update(&leaf.byte_count.to_be_bytes());
        hasher.update(&leaf.source_peer);
        hasher.update(&0u64.to_be_bytes());
        hasher.update(&3700u64.to_be_bytes());
        hasher.update(&1u64.to_be_bytes());
        let receipt_message = *hasher.finalize().as_bytes();
        let destination_receipt = dest_sk.sign(&receipt_message).to_bytes();

        let leaf_witness = BandwidthLeafWitness {
            leaf: BandwidthLeafRecord {
                destination_receipt_hash: bandwidth_receipt_hash(&destination_receipt),
                ..leaf
            },
            destination_receipt,
            relay_gateway: [0x42u8; 32],
            epoch: 0,
            logical_timestamp: 3700,
            sequence: 1,
        };
        let leaf_hash = bandwidth_leaf(&leaf_witness.leaf);
        let mut proof = BandwidthProof {
            gateway_id: [0x42u8; 32],
            window_start: 3600,
            window_end: 7200,
            envelope_count: 1,
            bytes_relayed: 256,
            source_diversity: 1,
            destination_diversity: 1,
            relay_merkle_root: merkle_root(&[leaf_hash]),
            signature: [0u8; 64],
        };
        proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();

        let witness = BandwidthWitness {
            leaves: vec![leaf_witness],
        };
        let mut destination_keys = BTreeMap::new();
        destination_keys.insert([0x03u8; 32], dest_sk.verifying_key().to_bytes().to_vec());
        assert_eq!(
            proof.verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &destination_keys,
                3600
            ),
            Ok(())
        );
        // A key that does not resolve from the leaf destination is refused.
        let mut wrong_keys = BTreeMap::new();
        wrong_keys.insert([0x09u8; 32], dest_sk.verifying_key().to_bytes().to_vec());
        assert!(proof
            .verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &wrong_keys,
                3600
            )
            .is_err());

        // Live verification: the window must lie in the current or preceding
        // epoch, and acceptance is once per (gateway_id, window_start, window_end).
        let mut accepted = BTreeSet::new();
        assert!(proof
            .verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &destination_keys,
                3600,
                3600,
                1,
                &mut accepted,
            )
            .is_ok());
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &destination_keys,
                3600,
                3600,
                1,
                &mut accepted,
            ),
            Err(PoRelayError::ReplayDetected { .. })
        ));
        // Stale window is refused as InvalidEpoch.
        let mut stale_accepted = BTreeSet::new();
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &destination_keys,
                3600,
                3600,
                10,
                &mut stale_accepted,
            ),
            Err(PoRelayError::InvalidEpoch { .. })
        ));
        // Live verification without the leaf destination key fails.
        let mut empty_accepted = BTreeSet::new();
        let empty_keys = BTreeMap::new();
        assert!(proof
            .verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &empty_keys,
                3600,
                3600,
                1,
                &mut empty_accepted,
            )
            .is_err());
    }
}
