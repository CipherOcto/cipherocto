//! Uptime Proof (RFC-0860 §3.4)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::availability::{AvailabilityProof, AvailabilityWitness};
use super::error::PoRelayError;
use super::merkle::merkle_root;

/// Domain tag for the uptime proof signature preimage.
pub const UPTIME_PROOF_TAG: &[u8] = b"ocrelay:uptime:proof";

mod serde_signature {
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(sig: &[u8; 64], s: S) -> Result<S::Ok, S::Error> {
        serde_bytes::serialize(sig.as_ref(), s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 64], D::Error> {
        let v: Vec<u8> = serde_bytes::deserialize(d)?;
        if v.len() != 64 {
            return Err(serde::de::Error::invalid_length(v.len(), &"64 bytes"));
        }
        let mut arr = [0u8; 64];
        arr.copy_from_slice(&v);
        Ok(arr)
    }
}

/// Uptime Proof — proves continuous gateway operation over an extended period.
///
/// 7 fields per RFC-0860 §3.4.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UptimeProof {
    /// Gateway being attested
    pub gateway_id: [u8; 32],
    /// Start of uptime period (epoch)
    pub start_epoch: u64,
    /// Current epoch (end of attested period)
    pub current_epoch: u64,
    /// Number of availability windows with availability_score >= 950
    pub compliant_windows: u32,
    /// Total number of windows in period
    pub total_windows: u32,
    /// Merkle root of valid AvailabilityProof commitments
    pub availability_root: [u8; 32],
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:uptime:proof" || canonical_bytes(all fields preceding signature))
    #[serde(with = "serde_signature")]
    pub signature: [u8; 64],
}

/// One availability window body plus its complete §3.2 witness.
#[derive(Clone, Debug)]
pub struct UptimeWindowWitness {
    /// AvailabilityProof committed by `availability_root`
    pub proof: AvailabilityProof,
    /// Complete §3.2 peer-attestation witness for that proof
    pub witness: AvailabilityWitness,
}

/// Complete §3.4 witness: exactly one leaf per expected window.
#[derive(Clone, Debug, Default)]
pub struct UptimeWitness {
    /// Availability proofs and their §3.2 witnesses
    pub windows: Vec<UptimeWindowWitness>,
}

/// Expected window count for the epoch span `[start_epoch, current_epoch]`:
/// `(current_epoch - start_epoch + 1) * (epoch_seconds / window_seconds)`.
pub fn expected_windows(
    start_epoch: u64,
    current_epoch: u64,
    epoch_seconds: u64,
    window_seconds: u64,
) -> Option<u32> {
    if start_epoch > current_epoch
        || epoch_seconds == 0
        || window_seconds < 3600
        || !window_seconds.is_multiple_of(3600)
        || !epoch_seconds.is_multiple_of(window_seconds)
    {
        return None;
    }
    let epochs = current_epoch.checked_sub(start_epoch)?.checked_add(1)?;
    let per_epoch = epoch_seconds / window_seconds;
    epochs.checked_mul(per_epoch)?.try_into().ok()
}

/// Expected half-open window spans for `[start_epoch, current_epoch]`.
pub fn expected_window_spans(
    start_epoch: u64,
    current_epoch: u64,
    epoch_seconds: u64,
    window_seconds: u64,
) -> Option<Vec<(u64, u64)>> {
    let total = expected_windows(start_epoch, current_epoch, epoch_seconds, window_seconds)?;
    let per_epoch = epoch_seconds / window_seconds;
    let first_index = start_epoch.checked_mul(per_epoch)?;
    let mut spans = Vec::with_capacity(total as usize);
    for i in 0..total as u64 {
        let k = first_index.checked_add(i)?;
        let start = k.checked_mul(window_seconds)?;
        let end = start.checked_add(window_seconds)?;
        spans.push((start, end));
    }
    Some(spans)
}

impl UptimeProof {
    /// Compute uptime score (basis points, 0-1000)
    /// uptime_score = min(compliant_windows * 1000 / total_windows, 1000)
    pub fn uptime_score(&self) -> u16 {
        if self.total_windows == 0 {
            return 0;
        }
        let score =
            (self.compliant_windows as u64).saturating_mul(1000) / (self.total_windows as u64);
        score.min(1000) as u16
    }

    /// Canonical bytes of every field preceding `signature`:
    /// 32+8+8+4+4+32 = 88 bytes.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(88);
        buf.extend_from_slice(&self.gateway_id);
        buf.extend_from_slice(&self.start_epoch.to_be_bytes());
        buf.extend_from_slice(&self.current_epoch.to_be_bytes());
        buf.extend_from_slice(&self.compliant_windows.to_be_bytes());
        buf.extend_from_slice(&self.total_windows.to_be_bytes());
        buf.extend_from_slice(&self.availability_root);
        buf
    }

    /// Domain-separated proof signing message:
    /// BLAKE3-256("ocrelay:uptime:proof" || canonical_bytes).
    pub fn signing_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(UPTIME_PROOF_TAG);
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

    /// Whether the uptime span contains epoch `epoch`.
    pub fn covers_epoch(&self, epoch: u64) -> bool {
        self.start_epoch <= epoch && epoch <= self.current_epoch
    }

    /// Acceptance key for the once-per-span rule:
    /// `(gateway_id, start_epoch, current_epoch)`.
    pub fn replay_key(&self) -> ([u8; 32], u64, u64) {
        (self.gateway_id, self.start_epoch, self.current_epoch)
    }

    /// Live verification: the structural §3.4 witness check plus the
    /// accepted-span rules. An `UptimeProof` is accepted at most once per
    /// `(gateway_id, start_epoch, current_epoch)` and its leaf windows must be
    /// disjoint from every previously accepted availability window.
    /// `verify_with_witness` remains the stateless structural check used to
    /// re-verify historical windows without mutating verifier state.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_live(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &UptimeWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        epoch_seconds: u64,
        window_seconds: u64,
        current_network_epoch: u64,
        accepted_proofs: &mut BTreeSet<([u8; 32], u64, u64)>,
        accepted_windows: &mut BTreeSet<([u8; 32], u64, u64)>,
    ) -> Result<(), PoRelayError> {
        let proof_key = self.replay_key();
        if accepted_proofs.contains(&proof_key) {
            return Err(PoRelayError::ReplayDetected {
                gateway_id: self.gateway_id,
            });
        }
        self.verify_with_witness(
            algorithm,
            gateway_public_key,
            witness,
            peer_keys,
            epoch_seconds,
            window_seconds,
            current_network_epoch,
        )?;
        let mut leaf_keys = Vec::with_capacity(witness.windows.len());
        for win in &witness.windows {
            let key = (
                win.proof.gateway_id,
                win.proof.window_start,
                win.proof.window_end,
            );
            if accepted_windows.contains(&key) {
                return Err(PoRelayError::ReplayDetected {
                    gateway_id: self.gateway_id,
                });
            }
            leaf_keys.push(key);
        }
        for key in leaf_keys {
            accepted_windows.insert(key);
        }
        accepted_proofs.insert(proof_key);
        Ok(())
    }

    /// Verify this proof against its complete §3.4 witness: proof signature,
    /// epoch freshness, contiguous expected-window coverage, inner §3.2
    /// availability proofs with their complete peer-attestation witnesses,
    /// Merkle root and recomputed compliant window count.
    ///
    /// Re-verification is stateless: it does not insert into the live
    /// heartbeat accepted set, so an already-accepted window verifies in any
    /// order. Use `verify_live` for the accepted-span and disjoint-span rules.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_with_witness(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &UptimeWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        epoch_seconds: u64,
        window_seconds: u64,
        current_network_epoch: u64,
    ) -> Result<(), PoRelayError> {
        if !self.verify_signature(algorithm, gateway_public_key) {
            return Err(PoRelayError::InvalidSignature);
        }
        if self.start_epoch > self.current_epoch {
            return Err(PoRelayError::InvalidEpoch {
                got: self.start_epoch,
                min: 0,
                max: self.current_epoch,
            });
        }
        let fresh = self.current_epoch == current_network_epoch
            || self.current_epoch.saturating_add(1) == current_network_epoch;
        if !fresh {
            return Err(PoRelayError::InvalidEpoch {
                got: self.current_epoch,
                min: current_network_epoch.saturating_sub(1),
                max: current_network_epoch,
            });
        }

        let Some(expected) = expected_windows(
            self.start_epoch,
            self.current_epoch,
            epoch_seconds,
            window_seconds,
        ) else {
            return Err(PoRelayError::InvalidEpoch {
                got: window_seconds,
                min: 3600,
                max: epoch_seconds,
            });
        };
        if self.total_windows != expected || witness.windows.len() != expected as usize {
            return Err(PoRelayError::InvalidAnchor {
                reason: "total_windows does not match expected span",
            });
        }

        let mut by_start: BTreeMap<u64, &UptimeWindowWitness> = BTreeMap::new();
        for win in &witness.windows {
            if by_start.insert(win.proof.window_start, win).is_some() {
                return Err(PoRelayError::ReplayDetected {
                    gateway_id: self.gateway_id,
                });
            }
        }

        let spans = expected_window_spans(
            self.start_epoch,
            self.current_epoch,
            epoch_seconds,
            window_seconds,
        )
        .ok_or(PoRelayError::InvalidEpoch {
            got: self.start_epoch,
            min: 0,
            max: self.current_epoch,
        })?;

        let mut seen_hashes = BTreeSet::new();
        let mut commitments = Vec::with_capacity(spans.len());
        let mut compliant: u32 = 0;
        for (start, end) in spans {
            let Some(win) = by_start.get(&start) else {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "expected window missing",
                });
            };
            if win.proof.window_end != end {
                return Err(PoRelayError::InvalidEpoch {
                    got: win.proof.window_end,
                    min: start,
                    max: end,
                });
            }
            if win.proof.gateway_id != self.gateway_id {
                return Err(PoRelayError::InvalidAnchor {
                    reason: "availability proof gateway_id mismatch",
                });
            }
            if !seen_hashes.insert(win.proof.commitment()) {
                return Err(PoRelayError::ReplayDetected {
                    gateway_id: self.gateway_id,
                });
            }
            win.proof.verify_with_witness(
                algorithm,
                gateway_public_key,
                &win.witness,
                peer_keys,
                window_seconds,
            )?;
            if win.proof.is_highly_available() {
                compliant = compliant.saturating_add(1);
            }
            commitments.push(win.proof.commitment());
        }

        if merkle_root(&commitments) != self.availability_root {
            return Err(PoRelayError::InvalidAnchor {
                reason: "availability_root mismatch",
            });
        }
        if compliant != self.compliant_windows {
            return Err(PoRelayError::InvalidAnchor {
                reason: "compliant_windows mismatch",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UptimeProof {
        UptimeProof {
            gateway_id: [0u8; 32],
            start_epoch: 0,
            current_epoch: 100,
            compliant_windows: 100,
            total_windows: 100,
            availability_root: [0u8; 32],
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_uptime_score_perfect() {
        let proof = sample();
        assert_eq!(proof.uptime_score(), 1000);
    }

    #[test]
    fn test_uptime_score_partial() {
        let mut proof = sample();
        proof.compliant_windows = 95;
        assert_eq!(proof.uptime_score(), 950);
    }

    #[test]
    fn test_uptime_score_zero_windows() {
        let mut proof = sample();
        proof.current_epoch = 0;
        proof.compliant_windows = 0;
        proof.total_windows = 0;
        assert_eq!(proof.uptime_score(), 0);
    }

    #[test]
    fn test_signing_bytes_size() {
        let proof = sample();
        assert_eq!(proof.canonical_bytes().len(), 88);
        assert_eq!(proof.signing_message().len(), 32);
    }

    #[test]
    fn test_expected_windows() {
        // 10 epochs, 1-hour windows in a 24-hour epoch = 240 windows
        assert_eq!(expected_windows(0, 9, 86_400, 3600), Some(240));
        assert_eq!(expected_windows(5, 4, 86_400, 3600), None);
        // window_seconds must be >= 3600 and a multiple of 3600
        assert_eq!(expected_windows(0, 1, 86_400, 1800), None);
        assert_eq!(expected_windows(0, 1, 86_400, 5400), None);
        assert_eq!(expected_windows(0, 1, 43_200, 3600), Some(24));
    }

    #[test]
    fn test_expected_window_spans_are_contiguous() {
        let spans = expected_window_spans(1, 1, 7200, 3600).unwrap();
        assert_eq!(spans, vec![(7_200, 10_800), (10_800, 14_400)]);
    }

    #[test]
    fn test_verify_with_witness_ok_and_tamper() {
        use super::super::availability::{
            availability_leaf, AvailabilityProof, AvailabilityWitness, HeartbeatLeafRecord,
        };
        use super::super::heartbeat::GatewayHeartbeat;
        use super::super::merkle::merkle_root;
        use ed25519_dalek::{Signer, SigningKey};

        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let gateway_id = [0x42u8; 32];
        let gw_sk = SigningKey::from_bytes(&[0x11u8; 32]);
        let peer_sk = SigningKey::from_bytes(&[0x22u8; 32]);
        let peer_id = [0x33u8; 32];
        let mut peer_keys = BTreeMap::new();
        peer_keys.insert(peer_id, peer_sk.verifying_key().to_bytes().to_vec());

        let mut windows = Vec::new();
        let mut commitments = Vec::new();
        for (i, (start, end)) in [(7_200u64, 10_800u64), (10_800, 14_400)]
            .into_iter()
            .enumerate()
        {
            let mut hb = GatewayHeartbeat {
                gateway_id,
                epoch: 1,
                sequence: i as u64 + 1,
                active_routes: 2,
                load_class: 0,
                uptime_class: 1,
                logical_timestamp: start + 10,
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
                gateway_id,
                window_start: start,
                window_end: end,
                heartbeat_count: 1,
                heartbeat_root: merkle_root(&[leaf_hash]),
                peer_diversity: 1,
                signature: [0u8; 64],
            };
            proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();
            commitments.push(proof.commitment());
            windows.push(UptimeWindowWitness {
                proof,
                witness: AvailabilityWitness {
                    leaves: vec![leaf],
                    heartbeats: vec![hb],
                },
            });
        }

        let mut proof = UptimeProof {
            gateway_id,
            start_epoch: 1,
            current_epoch: 1,
            compliant_windows: 0,
            total_windows: 2,
            availability_root: merkle_root(&commitments),
            signature: [0u8; 64],
        };
        proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();
        let witness = UptimeWitness { windows };

        assert_eq!(
            proof.verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &peer_keys,
                7_200,
                3_600,
                1,
            ),
            Ok(())
        );

        let mut tampered = proof.clone();
        tampered.availability_root[0] ^= 0xFF;
        tampered.signature = gw_sk.sign(&tampered.signing_message()).to_bytes();
        assert!(tampered
            .verify_with_witness(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &peer_keys,
                7_200,
                3_600,
                1,
            )
            .is_err());

        // Live verification accepts once per span, refuses a replay, and
        // refuses leaf windows already accepted by an earlier uptime proof.
        let mut accepted_proofs = BTreeSet::new();
        let mut accepted_windows = BTreeSet::new();
        assert_eq!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &peer_keys,
                7_200,
                3_600,
                1,
                &mut accepted_proofs,
                &mut accepted_windows,
            ),
            Ok(())
        );
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &peer_keys,
                7_200,
                3_600,
                1,
                &mut accepted_proofs,
                &mut accepted_windows,
            ),
            Err(PoRelayError::ReplayDetected { .. })
        ));

        let mut fresh_proofs = BTreeSet::new();
        let mut reused_windows = BTreeSet::new();
        reused_windows.insert((gateway_id, 7_200, 10_800));
        assert!(matches!(
            proof.verify_live(
                &alg,
                gw_sk.verifying_key().as_bytes(),
                &witness,
                &peer_keys,
                7_200,
                3_600,
                1,
                &mut fresh_proofs,
                &mut reused_windows,
            ),
            Err(PoRelayError::ReplayDetected { .. })
        ));
    }
}
