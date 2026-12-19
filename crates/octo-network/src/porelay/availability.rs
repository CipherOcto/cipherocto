//! Availability Proof (RFC-0860 §3.2)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::error::PoRelayError;
use super::heartbeat::GatewayHeartbeat;
use super::merkle::merkle_root;

/// Domain tag for the availability proof signature preimage.
pub const AVAILABILITY_PROOF_TAG: &[u8] = b"ocrelay:availability:proof";
/// Domain tag for the availability leaf.
pub const AVAILABILITY_LEAF_TAG: &[u8] = b"ocrelay:availability:leaf";
/// Domain tag for the uptime availability commitment.
pub const AVAILABILITY_COMMIT_TAG: &[u8] = b"ocrelay:availability:commit";

/// Availability Proof — proves gateway was online during a time window.
///
/// Heartbeats are self-signed, so `heartbeat_root` commits to peer-attested
/// heartbeat leaves `(heartbeat_hash, peer_id, peer_signature)`; the count
/// and peer diversity are recomputed from the verified leaves.
///
/// 7 fields per RFC-0860 §3.2.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct AvailabilityProof {
    /// Gateway being attested
    pub gateway_id: [u8; 32],
    /// Time window start (logical seconds, per RFC-0850)
    pub window_start: u64,
    /// Time window end (logical seconds, per RFC-0850)
    pub window_end: u64,
    /// Number of peer-attested heartbeats in this window
    pub heartbeat_count: u32,
    /// Merkle root of peer-attested heartbeat leaves
    pub heartbeat_root: [u8; 32],
    /// Number of distinct peers in verified heartbeat leaves
    pub peer_diversity: u16,
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:availability:proof" || canonical_bytes(all fields preceding signature))
    #[serde(with = "serde_bytes")]
    pub signature: [u8; 64],
}

/// Default heartbeat interval in logical seconds (network-configured, > 0)
pub const HEARTBEAT_INTERVAL: u64 = 30;

/// Availability threshold for "highly available" (basis points)
pub const HIGH_AVAILABILITY_THRESHOLD: u16 = 950;

/// Heartbeat leaf record committed by `heartbeat_root`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeartbeatLeafRecord {
    /// Hash of the signed heartbeat body
    pub heartbeat_hash: [u8; 32],
    /// Peer that attested the heartbeat
    pub peer_id: [u8; 32],
    /// Peer signature over
    /// BLAKE3-256("ocrelay:heartbeat:receipt" || heartbeat_hash || peer_id)
    pub peer_signature: [u8; 64],
}

/// Complete §3.2 witness: the peer-attested leaf records plus the underlying
/// signed heartbeat bodies.
#[derive(Clone, Debug, Default)]
pub struct AvailabilityWitness {
    /// Leaf records committed by `heartbeat_root`
    pub leaves: Vec<HeartbeatLeafRecord>,
    /// Heartbeat bodies hash-checked against each leaf's `heartbeat_hash`
    pub heartbeats: Vec<GatewayHeartbeat>,
}

/// Canonical availability leaf:
/// BLAKE3-256("ocrelay:availability:leaf" || heartbeat_hash || peer_id || peer_signature)
pub fn availability_leaf(
    heartbeat_hash: &[u8; 32],
    peer_id: &[u8; 32],
    peer_signature: &[u8; 64],
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(AVAILABILITY_LEAF_TAG);
    hasher.update(heartbeat_hash);
    hasher.update(peer_id);
    hasher.update(peer_signature);
    *hasher.finalize().as_bytes()
}

impl AvailabilityProof {
    /// Compute availability score (basis points, 0-1000)
    /// availability_score = min(heartbeat_count * 1000 / expected, 1000)
    /// expected = (window_end - window_start) / HEARTBEAT_INTERVAL
    pub fn availability_score(&self) -> u16 {
        if self.window_end <= self.window_start || HEARTBEAT_INTERVAL == 0 {
            return 0;
        }
        let expected = (self.window_end - self.window_start) / HEARTBEAT_INTERVAL;
        if expected == 0 {
            return 0;
        }
        let score = (self.heartbeat_count as u64).saturating_mul(1000) / expected;
        score.min(1000) as u16
    }

    /// Check if gateway is highly available (>= 950 basis points)
    pub fn is_highly_available(&self) -> bool {
        self.availability_score() >= HIGH_AVAILABILITY_THRESHOLD
    }

    /// Canonical bytes of every field preceding `signature`:
    /// 32+8+8+4+32+2 = 86 bytes.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(86);
        buf.extend_from_slice(&self.gateway_id);
        buf.extend_from_slice(&self.window_start.to_be_bytes());
        buf.extend_from_slice(&self.window_end.to_be_bytes());
        buf.extend_from_slice(&self.heartbeat_count.to_be_bytes());
        buf.extend_from_slice(&self.heartbeat_root);
        buf.extend_from_slice(&self.peer_diversity.to_be_bytes());
        buf
    }

    /// Domain-separated proof signing message:
    /// BLAKE3-256("ocrelay:availability:proof" || canonical_bytes).
    pub fn signing_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(AVAILABILITY_PROOF_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// §3.4 uptime leaf commitment:
    /// BLAKE3-256("ocrelay:availability:commit" || canonical_bytes(AvailabilityProof)),
    /// using the §5.3 canonical_bytes convention (fields preceding `signature`;
    /// the signature is verified separately by §3.2 verification).
    pub fn commitment(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(AVAILABILITY_COMMIT_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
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

    /// Verify this proof against its complete §3.2 witness: root, leaf peer
    /// signatures, heartbeat bodies, distinct leaves, recomputed count and
    /// peer diversity, and the fixed window grid.
    pub fn verify_with_witness(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &AvailabilityWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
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

        let mut bodies: BTreeMap<[u8; 32], &GatewayHeartbeat> = BTreeMap::new();
        for hb in &witness.heartbeats {
            bodies.insert(hb.heartbeat_hash(), hb);
        }

        let mut seen_heartbeats = BTreeSet::new();
        let mut peers = BTreeSet::new();
        let mut leaves = Vec::with_capacity(witness.leaves.len());
        for leaf in &witness.leaves {
            if !seen_heartbeats.insert(leaf.heartbeat_hash) {
                return Err(PoRelayError::ReplayDetected {
                    gateway_id: self.gateway_id,
                });
            }
            let Some(hb) = bodies.get(&leaf.heartbeat_hash) else {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "heartbeat body missing for leaf",
                });
            };
            if hb.gateway_id != self.gateway_id {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "heartbeat gateway_id mismatch",
                });
            }
            if hb.logical_timestamp < self.window_start || hb.logical_timestamp >= self.window_end {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "heartbeat timestamp outside window",
                });
            }
            if !hb.verify_signature(algorithm, gateway_public_key) {
                return Err(PoRelayError::InvalidSignature);
            }
            let Some(peer_key) = peer_keys.get(&leaf.peer_id) else {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "peer public key missing",
                });
            };
            let receipt_message =
                GatewayHeartbeat::peer_receipt_message(&leaf.heartbeat_hash, &leaf.peer_id);
            if octo_algo_ed25519::verify_dispatch(
                algorithm,
                peer_key,
                &receipt_message,
                &leaf.peer_signature,
            )
            .is_err()
            {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "peer attestation signature invalid",
                });
            }
            peers.insert(leaf.peer_id);
            leaves.push(availability_leaf(
                &leaf.heartbeat_hash,
                &leaf.peer_id,
                &leaf.peer_signature,
            ));
        }

        if merkle_root(&leaves) != self.heartbeat_root {
            return Err(PoRelayError::InvalidAnchor {
                reason: "heartbeat_root mismatch",
            });
        }
        if leaves.len() as u32 != self.heartbeat_count {
            return Err(PoRelayError::InvalidAnchor {
                reason: "heartbeat_count mismatch",
            });
        }
        if peers.len() as u16 != self.peer_diversity {
            return Err(PoRelayError::DiversityViolation {
                reason: "peer_diversity mismatch",
            });
        }
        Ok(())
    }

    /// Full live verification: the structural witness check plus the §3.2
    /// epoch-freshness guard and the once-per-`(gateway_id, window_start,
    /// window_end)` replay set. `verify_with_witness` remains the structural
    /// check used for historical windows inside an uptime proof.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_live(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &AvailabilityWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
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
            peer_keys,
            window_seconds,
        )?;
        accepted_windows.insert(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::porelay::heartbeat::GatewayHeartbeat;
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_proof() -> AvailabilityProof {
        AvailabilityProof {
            gateway_id: [0x42u8; 32],
            window_start: 0,
            window_end: 3000,
            heartbeat_count: 100,
            heartbeat_root: [0u8; 32],
            peer_diversity: 10,
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_availability_score_full() {
        let proof = sample_proof();
        assert_eq!(proof.availability_score(), 1000);
        assert!(proof.is_highly_available());
    }

    #[test]
    fn test_availability_score_partial() {
        let mut proof = sample_proof();
        proof.heartbeat_count = 90;
        proof.peer_diversity = 5;
        assert_eq!(proof.availability_score(), 900);
        assert!(!proof.is_highly_available());
    }

    #[test]
    fn test_availability_score_zero_window() {
        let mut proof = sample_proof();
        proof.window_start = 100;
        proof.window_end = 100;
        proof.heartbeat_count = 0;
        assert_eq!(proof.availability_score(), 0);
        let mut reversed = sample_proof();
        reversed.window_start = 200;
        reversed.window_end = 100;
        assert_eq!(reversed.availability_score(), 0);
    }

    #[test]
    fn test_signing_bytes_size() {
        let proof = sample_proof();
        assert_eq!(proof.canonical_bytes().len(), 86);
        assert_eq!(proof.signing_message().len(), 32);
    }

    #[test]
    fn test_window_grid() {
        let mut proof = sample_proof();
        proof.window_start = 3600;
        proof.window_end = 7200;
        assert!(proof.is_on_grid(3600));
        assert!(!proof.is_on_grid(7200));
        proof.window_start = 1;
        proof.window_end = 3601;
        assert!(!proof.is_on_grid(3600));
    }

    #[test]
    fn test_window_is_fresh_requires_window_to_divide_epoch() {
        let proof = AvailabilityProof {
            gateway_id: [0x42u8; 32],
            window_start: 0,
            window_end: 7_200,
            heartbeat_count: 1,
            heartbeat_root: [0u8; 32],
            peer_diversity: 1,
            signature: [0u8; 64],
        };
        // 7200 is a multiple of 3600 but does not divide 10800.
        assert!(!proof.window_is_fresh(10_800, 7_200, 0));
        assert!(proof.window_is_fresh(7_200, 7_200, 0));
    }

    #[test]
    fn test_verify_with_witness_ok_and_tamper() {
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let gw_sk = SigningKey::from_bytes(&[0x11u8; 32]);
        let peer_sk = SigningKey::from_bytes(&[0x22u8; 32]);
        let peer_id = [0x33u8; 32];
        let peer_key = peer_sk.verifying_key().to_bytes();

        let mut hb = GatewayHeartbeat {
            gateway_id: [0x42u8; 32],
            epoch: 0,
            sequence: 1,
            active_routes: 2,
            load_class: 0,
            uptime_class: 1,
            logical_timestamp: 10,
            signature: [0u8; 64],
        };
        hb.signature = gw_sk.sign(&hb.signing_message()).to_bytes();
        let hb_hash = hb.heartbeat_hash();
        let peer_sig = peer_sk
            .sign(&GatewayHeartbeat::peer_receipt_message(&hb_hash, &peer_id))
            .to_bytes();
        let leaf = HeartbeatLeafRecord {
            heartbeat_hash: hb_hash,
            peer_id,
            peer_signature: peer_sig,
        };
        let leaf_hash = availability_leaf(&hb_hash, &peer_id, &peer_sig);

        let mut proof = AvailabilityProof {
            gateway_id: [0x42u8; 32],
            window_start: 0,
            window_end: 3600,
            heartbeat_count: 1,
            heartbeat_root: merkle_root(&[leaf_hash]),
            peer_diversity: 1,
            signature: [0u8; 64],
        };
        proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();

        let witness = AvailabilityWitness {
            leaves: vec![leaf],
            heartbeats: vec![hb],
        };
        let mut keys = BTreeMap::new();
        keys.insert(peer_id, peer_key.to_vec());
        assert_eq!(
            proof.verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &keys,
                3600
            ),
            Ok(())
        );

        let mut bad = proof.clone();
        bad.heartbeat_count = 2;
        assert!(bad
            .verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &keys,
                3600
            )
            .is_err());

        // Live verification adds accepted-window replay and epoch freshness.
        let mut accepted = BTreeSet::new();
        assert!(proof
            .verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &keys,
                3600,
                3600,
                0,
                &mut accepted,
            )
            .is_ok());
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &keys,
                3600,
                3600,
                0,
                &mut accepted,
            ),
            Err(PoRelayError::ReplayDetected { .. })
        ));
        let mut accepted2 = BTreeSet::new();
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &keys,
                3600,
                3600,
                5,
                &mut accepted2,
            ),
            Err(PoRelayError::InvalidEpoch { .. })
        ));
    }
}
