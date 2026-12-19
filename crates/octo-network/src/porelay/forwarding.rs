//! Forwarding Proof (RFC-0860 §3.1)

use std::collections::BTreeSet;

#[allow(unused_imports)]
use serde::{Deserialize, Serialize};

/// Domain tag for the forwarding commitment preimage.
pub const FORWARD_COMMIT_TAG: &[u8] = b"ocrelay:forward:commit";
/// Domain tag for the destination receipt preimage.
pub const FORWARD_RECEIPT_TAG: &[u8] = b"ocrelay:forward:receipt";
/// Domain tag for the forwarding proof signature preimage.
pub const FORWARD_PROOF_TAG: &[u8] = b"ocrelay:forward:proof";

mod serde_sig {
    use serde::{Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(sig: &[u8; 64], s: S) -> Result<S::Ok, S::Error> {
        sig.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 64], D::Error> {
        let v: Vec<u8> = serde_bytes::deserialize(d)?;
        v.try_into()
            .map_err(|_| serde::de::Error::custom("expected exactly 64 bytes for signature"))
    }
}

/// Forwarding Proof — proves a gateway correctly forwarded an envelope.
///
/// Anchored to the next hop's receipt: a self-signed forwarding claim with
/// no destination receipt is not a valid proof and earns no reward.
///
/// Privacy: reveals only envelope_hash (not payload), destination and
/// source_peer (gateway IDs), and byte_count.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct ForwardingProof {
    /// Gateway that performed the relay
    pub relay_gateway: [u8; 32],
    /// BLAKE3-256 of the forwarded envelope (NOT the payload)
    pub envelope_hash: [u8; 32],
    /// Next-hop gateway identity
    pub destination: [u8; 32],
    /// Envelope source identity (RFC-0850 gateway identity)
    pub source_peer: [u8; 32],
    /// Canonical envelope byte length
    pub byte_count: u64,
    /// Epoch of the forwarding action (replay scope)
    pub epoch: u64,
    /// Timestamp of forwarding (logical, per RFC-0850)
    pub logical_timestamp: u64,
    /// Sequence number (monotonic per gateway)
    pub sequence: u64,
    /// BLAKE3-256("ocrelay:forward:commit" || destination || epoch_be ||
    /// logical_timestamp_be || sequence_be)
    pub commitment: [u8; 32],
    /// Ed25519 receipt by `destination` over
    /// BLAKE3-256("ocrelay:forward:receipt" || envelope_hash || relay_gateway ||
    /// byte_count_be || source_peer || epoch_be || logical_timestamp_be ||
    /// sequence_be)
    #[serde(with = "serde_sig")]
    pub destination_receipt: [u8; 64],
    /// Ed25519 signature by `relay_gateway` over
    /// BLAKE3-256("ocrelay:forward:proof" || canonical_bytes(all fields preceding signature))
    #[serde(with = "serde_sig")]
    pub signature: [u8; 64],
}

impl ForwardingProof {
    /// Compute commitment = BLAKE3-256("ocrelay:forward:commit" || destination ||
    /// epoch_be || logical_timestamp_be || sequence_be)
    pub fn compute_commitment(
        destination: &[u8; 32],
        epoch: u64,
        logical_timestamp: u64,
        sequence: u64,
    ) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FORWARD_COMMIT_TAG);
        hasher.update(destination);
        hasher.update(&epoch.to_be_bytes());
        hasher.update(&logical_timestamp.to_be_bytes());
        hasher.update(&sequence.to_be_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Canonical bytes of every field preceding `signature`, in struct order:
    /// 32+32+32+32+8+8+8+8+32+64 = 256 bytes.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(&self.relay_gateway);
        buf.extend_from_slice(&self.envelope_hash);
        buf.extend_from_slice(&self.destination);
        buf.extend_from_slice(&self.source_peer);
        buf.extend_from_slice(&self.byte_count.to_be_bytes());
        buf.extend_from_slice(&self.epoch.to_be_bytes());
        buf.extend_from_slice(&self.logical_timestamp.to_be_bytes());
        buf.extend_from_slice(&self.sequence.to_be_bytes());
        buf.extend_from_slice(&self.commitment);
        buf.extend_from_slice(&self.destination_receipt);
        buf
    }

    /// Domain-separated proof signing message:
    /// BLAKE3-256("ocrelay:forward:proof" || canonical_bytes).
    pub fn signing_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FORWARD_PROOF_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Destination receipt signing message:
    /// BLAKE3-256("ocrelay:forward:receipt" || envelope_hash || relay_gateway ||
    /// byte_count_be || source_peer || epoch_be || logical_timestamp_be || sequence_be)
    pub fn receipt_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FORWARD_RECEIPT_TAG);
        hasher.update(&self.envelope_hash);
        hasher.update(&self.relay_gateway);
        hasher.update(&self.byte_count.to_be_bytes());
        hasher.update(&self.source_peer);
        hasher.update(&self.epoch.to_be_bytes());
        hasher.update(&self.logical_timestamp.to_be_bytes());
        hasher.update(&self.sequence.to_be_bytes());
        *hasher.finalize().as_bytes()
    }

    /// RFC-0860 §5.3 `commitment(P)`:
    /// BLAKE3-256("ocrelay:agg:child" || canonical_bytes(P)), signature excluded.
    pub fn aggregate_child_commitment(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"ocrelay:agg:child");
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Verify the Ed25519 signature over the proof preimage.
    pub fn verify_signature(&self, algorithm: &octo_ident::AlgorithmId, public_key: &[u8]) -> bool {
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            public_key,
            &self.signing_message(),
            &self.signature,
        )
        .is_ok()
    }

    /// Verify the destination receipt signature over the receipt preimage.
    pub fn verify_destination_receipt(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        destination_public_key: &[u8],
    ) -> bool {
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            destination_public_key,
            &self.receipt_message(),
            &self.destination_receipt,
        )
        .is_ok()
    }

    /// Verify the stored commitment against recomputed value.
    pub fn verify_commitment(&self) -> bool {
        let expected = Self::compute_commitment(
            &self.destination,
            self.epoch,
            self.logical_timestamp,
            self.sequence,
        );
        self.commitment == expected
    }

    /// Full RFC-0860 §3.1 verification: destination receipt and proof
    /// signatures, commitment recomputation, epoch freshness (current or
    /// immediately preceding epoch), accepted-set replay membership and the
    /// logical-timestamp span `[epoch * epoch_seconds, (epoch + 1) * epoch_seconds)`.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_full(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        relay_public_key: &[u8],
        destination_public_key: &[u8],
        epoch_seconds: u64,
        current_epoch: u64,
        accepted: &BTreeSet<(u64, u64)>,
    ) -> bool {
        if epoch_seconds == 0 {
            return false;
        }
        let fresh = self.epoch == current_epoch || self.epoch.saturating_add(1) == current_epoch;
        let span_start = self.epoch.saturating_mul(epoch_seconds);
        let span_end = self.epoch.saturating_add(1).saturating_mul(epoch_seconds);
        fresh
            && !accepted.contains(&(self.epoch, self.sequence))
            && self.logical_timestamp >= span_start
            && self.logical_timestamp < span_end
            && self.verify_commitment()
            && self.verify_destination_receipt(algorithm, destination_public_key)
            && self.verify_signature(algorithm, relay_public_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ForwardingProof {
        let destination = [0xBBu8; 32];
        let epoch = 7;
        let logical_timestamp = 25500;
        let sequence = 42;
        ForwardingProof {
            relay_gateway: [0xAAu8; 32],
            envelope_hash: [0x11u8; 32],
            destination,
            source_peer: [0xCCu8; 32],
            byte_count: 512,
            epoch,
            logical_timestamp,
            sequence,
            commitment: ForwardingProof::compute_commitment(
                &destination,
                epoch,
                logical_timestamp,
                sequence,
            ),
            destination_receipt: [0u8; 64],
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_commitment_deterministic() {
        let dest = [0xAAu8; 32];
        let c1 = ForwardingProof::compute_commitment(&dest, 7, 100, 1);
        let c2 = ForwardingProof::compute_commitment(&dest, 7, 100, 1);
        assert_eq!(c1, c2);
    }

    #[test]
    fn test_commitment_different_inputs() {
        let dest = [0xAAu8; 32];
        let c1 = ForwardingProof::compute_commitment(&dest, 7, 100, 1);
        let c2 = ForwardingProof::compute_commitment(&dest, 7, 100, 2);
        let c3 = ForwardingProof::compute_commitment(&dest, 8, 100, 1);
        assert_ne!(c1, c2);
        assert_ne!(c1, c3);
    }

    #[test]
    fn test_commitment_is_domain_tagged() {
        let dest = [0xAAu8; 32];
        let mut bare = blake3::Hasher::new();
        bare.update(&dest);
        bare.update(&7u64.to_be_bytes());
        bare.update(&100u64.to_be_bytes());
        bare.update(&1u64.to_be_bytes());
        assert_ne!(
            ForwardingProof::compute_commitment(&dest, 7, 100, 1),
            *bare.finalize().as_bytes()
        );
    }

    #[test]
    fn test_signing_message_size() {
        let proof = sample();
        assert_eq!(proof.canonical_bytes().len(), 256);
        assert_eq!(proof.signing_message().len(), 32);
    }

    #[test]
    fn test_receipt_and_proof_signatures_verify() {
        use ed25519_dalek::{Signer, SigningKey};
        let mut proof = sample();
        let relay_sk = SigningKey::from_bytes(&[0x33u8; 32]);
        let dest_sk = SigningKey::from_bytes(&[0x44u8; 32]);
        proof.destination_receipt = dest_sk.sign(&proof.receipt_message()).to_bytes();
        proof.signature = relay_sk.sign(&proof.signing_message()).to_bytes();

        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        assert!(proof.verify_signature(&alg, relay_sk.verifying_key().as_bytes()));
        assert!(proof.verify_destination_receipt(&alg, dest_sk.verifying_key().as_bytes()));
        let epoch_seconds = 3600;
        let accepted = BTreeSet::new();
        assert!(proof.verify_full(
            &alg,
            relay_sk.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            epoch_seconds,
            7,
            &accepted
        ));

        // Wrong commitment fails full verification.
        let mut bad_commitment = proof.clone();
        bad_commitment.commitment[0] ^= 0xFF;
        assert!(!bad_commitment.verify_full(
            &alg,
            relay_sk.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            epoch_seconds,
            7,
            &accepted
        ));

        // Stale epoch and replay membership fail full verification.
        assert!(!proof.verify_full(
            &alg,
            relay_sk.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            epoch_seconds,
            9,
            &accepted
        ));
        let mut replayed = BTreeSet::new();
        replayed.insert((proof.epoch, proof.sequence));
        assert!(!proof.verify_full(
            &alg,
            relay_sk.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            epoch_seconds,
            7,
            &replayed
        ));

        // Timestamp outside the epoch span fails full verification.
        let mut out_of_span = proof.clone();
        out_of_span.logical_timestamp = 1;
        out_of_span.commitment = ForwardingProof::compute_commitment(
            &out_of_span.destination,
            out_of_span.epoch,
            out_of_span.logical_timestamp,
            out_of_span.sequence,
        );
        out_of_span.destination_receipt = dest_sk.sign(&out_of_span.receipt_message()).to_bytes();
        out_of_span.signature = relay_sk.sign(&out_of_span.signing_message()).to_bytes();
        assert!(!out_of_span.verify_full(
            &alg,
            relay_sk.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            epoch_seconds,
            7,
            &accepted
        ));

        let stranger = SigningKey::from_bytes(&[0x55u8; 32]);
        assert!(!proof.verify_destination_receipt(&alg, stranger.verifying_key().as_bytes()));
    }
}
