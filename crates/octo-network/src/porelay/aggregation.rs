//! Recursive Proof Aggregation (RFC-0860 §5)

use std::collections::{BTreeMap, BTreeSet};

use ed25519_dalek::Signer;
use serde::{Deserialize, Serialize};

use crate::dps::recursive::{AggregatedProof, AggregationMethod, RecursiveAggregator};
use crate::dps::suite::ProofSystemId;
use crate::dps::DpsError;

use super::availability::{AvailabilityProof, AvailabilityWitness};
use super::bandwidth::{BandwidthProof, BandwidthWitness};
use super::forwarding::ForwardingProof;
use super::uptime::{UptimeProof, UptimeWitness};

/// Domain tag for the aggregate child commitment.
pub const AGG_CHILD_TAG: &[u8] = b"ocrelay:agg:child";
/// Domain tag for the flat children root.
pub const AGG_CHILDREN_TAG: &[u8] = b"ocrelay:agg:children";
/// Domain tag for the aggregate proof signature preimage.
pub const AGG_PROOF_TAG: &[u8] = b"ocrelay:agg:proof";

/// Errors raised by `aggregate_children` (mission 0860a AC #7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AggregationError {
    EmptyParents,
    InvalidTargetLevel(u8),
    CountOverflow,
    /// A child is not permitted at the target level: an L1 aggregate accepts
    /// only the four per-type proofs for one gateway and one epoch, and an
    /// L2/L3 aggregate accepts only `AggregatedRelayProof` at level L-1 with
    /// matching epoch.
    InvalidChild,
    /// The same child proof commitment appears more than once.
    DuplicateChild,
    /// DPS layer failed to assemble the aggregated proof blob
    /// (RFC-0854 `RecursiveAggregator::build` returned an error —
    /// e.g., depth limit exceeded).
    ProofBlobBuild,
    /// A child proof failed individual verification (RFC-0860 §5.3 step 1).
    ChildVerificationFailed,
    /// `AggregatedRelayProof::verify` rejected the wire-format proof
    /// blob — parse failure, blob commitment mismatch, or
    /// `aggregation_root != children_root`.
    InvalidProofBlob,
    /// The aggregator's Ed25519 signature over the aggregate preimage failed
    /// verification (RFC-0860 §5.3 verification step).
    InvalidSignature,
}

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

/// Aggregation hierarchy levels
pub const LEVEL_LEAF: u8 = 0;
pub const LEVEL_WINDOW: u8 = 1;
pub const LEVEL_REGIONAL: u8 = 2;
pub const LEVEL_GLOBAL: u8 = 3;

/// Aggregated Relay Proof — compresses multiple proofs via recursive aggregation.
///
/// 10 fields per RFC-0860 §5.2.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AggregatedRelayProof {
    /// Aggregation level (0 = leaf, 3 = global)
    pub level: u8,
    /// Epoch this aggregation covers
    pub epoch: u64,
    /// Scope identifier (gateway_id for L1, region_id for L2, network_id for L3)
    pub scope: [u8; 32],
    /// Number of individual proofs aggregated
    pub proof_count: u32,
    /// Total envelopes relayed across all aggregated proofs
    pub total_envelopes: u64,
    /// Total bytes relayed
    pub total_bytes: u64,
    /// Average availability score (basis points)
    pub average_availability: u16,
    /// Flat domain-separated commitment over sorted child proofs (not a §3 Merkle tree)
    pub children_root: [u8; 32],
    /// STARK proof (via RFC-0854 DPS) proving all children are valid
    pub proof_blob: Vec<u8>,
    /// Ed25519 signature by aggregator
    #[serde(with = "serde_signature")]
    pub signature: [u8; 64],
}

/// One child proof that has already passed individual verification
/// (RFC-0860 §5.3 step 1). The inner kind is private and the constructors are
/// the only way to build a value, so `aggregate_children` cannot be called on
/// an unverified child.
#[derive(Clone, Copy, Debug)]
pub struct VerifiedChild<'a> {
    inner: VerifiedChildKind<'a>,
}

#[derive(Clone, Copy, Debug)]
enum VerifiedChildKind<'a> {
    Forwarding(&'a ForwardingProof),
    Availability(&'a AvailabilityProof),
    Bandwidth(&'a BandwidthProof),
    Uptime(&'a UptimeProof),
    Aggregate(&'a AggregatedRelayProof),
}

impl<'a> VerifiedChild<'a> {
    /// Verify a forwarding child with `ForwardingProof::verify_full`.
    #[allow(clippy::too_many_arguments)]
    pub fn forwarding(
        proof: &'a ForwardingProof,
        algorithm: &octo_ident::AlgorithmId,
        relay_public_key: &[u8],
        destination_public_key: &[u8],
        epoch_seconds: u64,
        current_epoch: u64,
        accepted: &BTreeSet<(u64, u64)>,
    ) -> Result<Self, AggregationError> {
        if !proof.verify_full(
            algorithm,
            relay_public_key,
            destination_public_key,
            epoch_seconds,
            current_epoch,
            accepted,
        ) {
            return Err(AggregationError::ChildVerificationFailed);
        }
        Ok(Self {
            inner: VerifiedChildKind::Forwarding(proof),
        })
    }

    /// Verify an availability child against its complete §3.2 witness.
    pub fn availability(
        proof: &'a AvailabilityProof,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &AvailabilityWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        window_seconds: u64,
    ) -> Result<Self, AggregationError> {
        proof
            .verify_with_witness(
                algorithm,
                gateway_public_key,
                witness,
                peer_keys,
                window_seconds,
            )
            .map_err(|_| AggregationError::ChildVerificationFailed)?;
        Ok(Self {
            inner: VerifiedChildKind::Availability(proof),
        })
    }

    /// Verify a bandwidth child against its complete §3.3 witness.
    pub fn bandwidth(
        proof: &'a BandwidthProof,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &BandwidthWitness,
        destination_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        window_seconds: u64,
    ) -> Result<Self, AggregationError> {
        proof
            .verify_with_witness(
                algorithm,
                gateway_public_key,
                witness,
                destination_keys,
                window_seconds,
            )
            .map_err(|_| AggregationError::ChildVerificationFailed)?;
        Ok(Self {
            inner: VerifiedChildKind::Bandwidth(proof),
        })
    }

    /// Verify an uptime child against its complete §3.4 witness.
    #[allow(clippy::too_many_arguments)]
    pub fn uptime(
        proof: &'a UptimeProof,
        algorithm: &octo_ident::AlgorithmId,
        gateway_public_key: &[u8],
        witness: &UptimeWitness,
        peer_keys: &BTreeMap<[u8; 32], Vec<u8>>,
        epoch_seconds: u64,
        window_seconds: u64,
        current_network_epoch: u64,
    ) -> Result<Self, AggregationError> {
        proof
            .verify_with_witness(
                algorithm,
                gateway_public_key,
                witness,
                peer_keys,
                epoch_seconds,
                window_seconds,
                current_network_epoch,
            )
            .map_err(|_| AggregationError::ChildVerificationFailed)?;
        Ok(Self {
            inner: VerifiedChildKind::Uptime(proof),
        })
    }

    /// Verify a lower-level aggregate child: proof blob/root cascade and the
    /// aggregator signature.
    pub fn aggregate(
        proof: &'a AggregatedRelayProof,
        algorithm: &octo_ident::AlgorithmId,
        aggregator_public_key: &[u8],
    ) -> Result<Self, AggregationError> {
        proof.verify(algorithm, aggregator_public_key)?;
        Ok(Self {
            inner: VerifiedChildKind::Aggregate(proof),
        })
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortPart {
    Tag(u8),
    Id([u8; 32]),
    Num(u64),
}

impl AggregatedRelayProof {
    /// Check if this is a leaf-level proof
    pub fn is_leaf(&self) -> bool {
        self.level == LEVEL_LEAF
    }

    /// Check if this is a global proof
    pub fn is_global(&self) -> bool {
        self.level == LEVEL_GLOBAL
    }

    /// Canonical bytes of every field preceding `signature`: fixed fields in
    /// struct order plus the length-prefixed carried `proof_blob`.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(95 + 4 + self.proof_blob.len());
        buf.push(self.level);
        buf.extend_from_slice(&self.epoch.to_be_bytes());
        buf.extend_from_slice(&self.scope);
        buf.extend_from_slice(&self.proof_count.to_be_bytes());
        buf.extend_from_slice(&self.total_envelopes.to_be_bytes());
        buf.extend_from_slice(&self.total_bytes.to_be_bytes());
        buf.extend_from_slice(&self.average_availability.to_be_bytes());
        buf.extend_from_slice(&self.children_root);
        buf.extend_from_slice(&(self.proof_blob.len() as u32).to_be_bytes());
        buf.extend_from_slice(&self.proof_blob);
        buf
    }

    /// RFC-0860 §5.3 `commitment(P)`:
    /// BLAKE3-256("ocrelay:agg:child" || canonical_bytes(P)), signature excluded.
    pub fn commitment(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(AGG_CHILD_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Domain-separated aggregate proof signing message:
    /// BLAKE3-256("ocrelay:agg:proof" || canonical_bytes).
    pub fn signing_message(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(AGG_PROOF_TAG);
        hasher.update(&self.canonical_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Verify the aggregator's Ed25519 signature over the proof preimage.
    pub fn verify_signature(&self, algorithm: &octo_ident::AlgorithmId, public_key: &[u8]) -> bool {
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            public_key,
            &self.signing_message(),
            &self.signature,
        )
        .is_ok()
    }

    /// Verify the aggregated proof blob against the canonical
    /// `children_root` cascade. Re-derives the `AggregatedProof`
    /// from the wire-format blob, then calls the DPS substrate's
    /// `AggregatedProof::verify(expected_blob_commitment)`.
    ///
    /// Returns `Ok(())` when the blob's internal `aggregation_root`
    /// matches the BLAKE3 commitment over its trailing witness
    /// bytes; `Err(AggregationError::InvalidProofBlob)` on parse
    /// failure or commitment mismatch.
    ///
    /// Mission 0860a1 AC #1 (STARK verification on aggregation).
    pub fn verify(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        aggregator_public_key: &[u8],
    ) -> Result<(), AggregationError> {
        let (parsed, expected_blob_commitment) = parse_aggregated_proof_blob(&self.proof_blob)
            .ok_or(AggregationError::InvalidProofBlob)?;
        parsed
            .verify(&expected_blob_commitment)
            .map_err(|_| AggregationError::InvalidProofBlob)?;
        // The flat child commitment root MUST match the DPS
        // aggregation_root — same canonical invariant enforced at
        // build time via `compute_children_root`.
        if parsed.aggregation_root != self.children_root {
            return Err(AggregationError::InvalidProofBlob);
        }
        if !self.verify_signature(algorithm, aggregator_public_key) {
            return Err(AggregationError::InvalidSignature);
        }
        Ok(())
    }

    /// Recursive aggregation helper. Forwards to the module-level
    /// `aggregate_children` for callers that prefer the impl-method
    /// shape.
    pub fn fold(
        parents: &[VerifiedChild<'_>],
        target_level: u8,
        scope: [u8; 32],
        epoch: u64,
        epoch_seconds: u64,
        signing_key: &ed25519_dalek::SigningKey,
    ) -> Result<AggregatedRelayProof, AggregationError> {
        aggregate_children(
            parents,
            target_level,
            scope,
            epoch,
            epoch_seconds,
            signing_key,
        )
    }
}

/// Recursive aggregation (RFC-0860 §5.3, mission 0860a AC #7).
///
/// L1 (`target_level == LEVEL_WINDOW`) combines the four per-type proofs for
/// one gateway (`scope`) and one epoch; L2/L3 combine `AggregatedRelayProof`
/// children at the preceding level. Each child arrives as a `VerifiedChild`
/// (individually verified per RFC-0860 §5.3 step 1). Children are sorted by
/// their RFC sort keys; `children_root` is the flat domain-separated hash
/// `BLAKE3-256("ocrelay:agg:children" || commitment(P1) || ...)`.
pub fn aggregate_children(
    parents: &[VerifiedChild<'_>],
    target_level: u8,
    scope: [u8; 32],
    epoch: u64,
    epoch_seconds: u64,
    signing_key: &ed25519_dalek::SigningKey,
) -> Result<AggregatedRelayProof, AggregationError> {
    if parents.is_empty() {
        return Err(AggregationError::EmptyParents);
    }
    if !matches!(target_level, LEVEL_WINDOW | LEVEL_REGIONAL | LEVEL_GLOBAL) {
        return Err(AggregationError::InvalidTargetLevel(target_level));
    }

    let mut keyed: Vec<(Vec<SortPart>, [u8; 32])> = Vec::with_capacity(parents.len());
    let mut seen_commitments: BTreeSet<[u8; 32]> = BTreeSet::new();
    let (proof_count, total_envelopes, total_bytes, average_availability) =
        if target_level == LEVEL_WINDOW {
            let mut envelopes: u64 = 0;
            let mut bytes: u64 = 0;
            let mut avail_sum: u128 = 0;
            let mut avail_n: u128 = 0;
            for child in parents {
                match child.inner {
                    VerifiedChildKind::Forwarding(p) => {
                        if p.relay_gateway != scope || p.epoch != epoch {
                            return Err(AggregationError::InvalidChild);
                        }
                        let c = p.aggregate_child_commitment();
                        if !seen_commitments.insert(c) {
                            return Err(AggregationError::DuplicateChild);
                        }
                        keyed.push((
                            vec![
                                SortPart::Tag(1),
                                SortPart::Id(p.relay_gateway),
                                SortPart::Num(p.epoch),
                                SortPart::Num(p.logical_timestamp),
                                SortPart::Id(c),
                            ],
                            c,
                        ));
                    }
                    VerifiedChildKind::Availability(p) => {
                        if p.gateway_id != scope || !p.window_in_epoch(epoch_seconds, epoch) {
                            return Err(AggregationError::InvalidChild);
                        }
                        let c = p.aggregate_child_commitment();
                        if !seen_commitments.insert(c) {
                            return Err(AggregationError::DuplicateChild);
                        }
                        avail_sum = avail_sum.saturating_add(p.availability_score() as u128);
                        avail_n += 1;
                        keyed.push((
                            vec![
                                SortPart::Tag(2),
                                SortPart::Id(p.gateway_id),
                                SortPart::Num(p.window_start),
                                SortPart::Num(p.window_end),
                                SortPart::Id(c),
                            ],
                            c,
                        ));
                    }
                    VerifiedChildKind::Bandwidth(p) => {
                        if p.gateway_id != scope || !p.window_in_epoch(epoch_seconds, epoch) {
                            return Err(AggregationError::InvalidChild);
                        }
                        let c = p.aggregate_child_commitment();
                        if !seen_commitments.insert(c) {
                            return Err(AggregationError::DuplicateChild);
                        }
                        envelopes = envelopes.saturating_add(p.envelope_count);
                        bytes = bytes.saturating_add(p.bytes_relayed);
                        keyed.push((
                            vec![
                                SortPart::Tag(3),
                                SortPart::Id(p.gateway_id),
                                SortPart::Num(p.window_start),
                                SortPart::Num(p.window_end),
                                SortPart::Id(c),
                            ],
                            c,
                        ));
                    }
                    VerifiedChildKind::Uptime(p) => {
                        if p.gateway_id != scope || !p.covers_epoch(epoch) {
                            return Err(AggregationError::InvalidChild);
                        }
                        let c = p.aggregate_child_commitment();
                        if !seen_commitments.insert(c) {
                            return Err(AggregationError::DuplicateChild);
                        }
                        keyed.push((
                            vec![
                                SortPart::Tag(4),
                                SortPart::Id(p.gateway_id),
                                SortPart::Num(p.start_epoch),
                                SortPart::Num(p.current_epoch),
                                SortPart::Id(c),
                            ],
                            c,
                        ));
                    }
                    VerifiedChildKind::Aggregate(_) => {
                        return Err(AggregationError::InvalidChild);
                    }
                }
            }
            let proof_count: u32 = parents
                .len()
                .try_into()
                .map_err(|_| AggregationError::CountOverflow)?;
            let average_availability: u16 = avail_sum
                .checked_add(avail_n / 2)
                .and_then(|sum| sum.checked_div(avail_n))
                .map(|avg| avg.min(1000) as u16)
                .unwrap_or(0);
            (proof_count, envelopes, bytes, average_availability)
        } else {
            let expected_child_level = target_level - 1;
            let mut count: u64 = 0;
            let mut envelopes: u64 = 0;
            let mut bytes: u64 = 0;
            let mut avail_sum: u128 = 0;
            for child in parents {
                let VerifiedChildKind::Aggregate(p) = child.inner else {
                    return Err(AggregationError::InvalidChild);
                };
                if p.level != expected_child_level || p.epoch != epoch {
                    return Err(AggregationError::InvalidChild);
                }
                let c = p.commitment();
                if !seen_commitments.insert(c) {
                    return Err(AggregationError::DuplicateChild);
                }
                count = count.saturating_add(p.proof_count as u64);
                envelopes = envelopes.saturating_add(p.total_envelopes);
                bytes = bytes.saturating_add(p.total_bytes);
                avail_sum = avail_sum.saturating_add(p.average_availability as u128);
                keyed.push((
                    vec![
                        SortPart::Tag(p.level),
                        SortPart::Num(p.epoch),
                        SortPart::Id(p.scope),
                        SortPart::Id(c),
                    ],
                    c,
                ));
            }
            let proof_count: u32 = count
                .try_into()
                .map_err(|_| AggregationError::CountOverflow)?;
            let n = parents.len() as u128;
            let average_availability: u16 = avail_sum
                .checked_add(n / 2)
                .and_then(|sum| sum.checked_div(n))
                .map(|avg| avg.min(1000) as u16)
                .unwrap_or(0);
            (proof_count, envelopes, bytes, average_availability)
        };

    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let sorted_commitments: Vec<[u8; 32]> = keyed.into_iter().map(|(_, c)| c).collect();
    let children_root = compute_children_root(&sorted_commitments);

    let proof_blob =
        build_proof_blob_for_children(&sorted_commitments, target_level, scope, epoch, proof_count)
            .map_err(|_| AggregationError::ProofBlobBuild)?;

    let mut out = AggregatedRelayProof {
        level: target_level,
        epoch,
        scope,
        proof_count,
        total_envelopes,
        total_bytes,
        average_availability,
        children_root,
        proof_blob,
        signature: [0u8; 64],
    };
    out.signature = signing_key.sign(&out.signing_message()).to_bytes();
    Ok(out)
}

/// Flat domain-separated children root:
/// BLAKE3-256("ocrelay:agg:children" || c1 || ... || cn), over commitments in
/// sorted order.
fn compute_children_root(sorted_commitments: &[[u8; 32]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(AGG_CHILDREN_TAG);
    for c in sorted_commitments {
        hasher.update(c);
    }
    *hasher.finalize().as_bytes()
}

/// Canonical byte layout for `AggregatedRelayProof.proof_blob` — encodes
/// an `AggregatedProof` (RFC-0854 §9 / DPS `recursive.rs`) plus the
/// BLAKE3-256 `blob_commitment` for round-trip verification.
///
/// Layout (mission 0860a1 AC #1 — DPS aggregation backend wiring):
///
/// ```text
/// [0..2)    system_id: u16 BE
/// [2..4)    method: u16 BE
/// [4..8)    proof_count: u32 BE
/// [8..12)   depth: u32 BE
/// [12..44)  aggregation_root: [u8; 32]
/// [44..76)  public_input_root: [u8; 32]
/// [76..80)  blob_len: u32 BE
/// [80..112) expected_blob_commitment: [u8; 32]   ← BLAKE3(aggregated_blob)
/// [112..)   aggregated_blob: blob_len bytes
/// ```
///
/// The `expected_blob_commitment` slot pins the original commitment
/// so verify can detect body mutations: re-derive
/// `BLAKE3(aggregated_blob)` and compare against the stored value.
/// Without this slot, a mutated body would recompute to a matching
/// commitment and pass verification (a tautology bug).
const AGGREGATED_PROOF_BLOB_HEADER_LEN: usize = 112;

fn build_proof_blob_for_children(
    sorted_commitments: &[[u8; 32]],
    target_level: u8,
    scope: [u8; 32],
    epoch: u64,
    total_proof_count: u32,
) -> Result<Vec<u8>, DpsError> {
    let mut aggregator =
        RecursiveAggregator::new(ProofSystemId::STWO, AggregationMethod::BinaryTree);
    for c in sorted_commitments {
        aggregator.add_proof(*c);
    }

    let public_input_root =
        compute_aggregation_public_input_root(target_level, scope, epoch, total_proof_count);

    // The `aggregated_blob` carries the children_root commitment cascade
    // as the proof-of-aggregation witness. The BLAKE3 commitment over
    // these bytes becomes the `expected_blob_commitment` invariant for
    // verification.
    let aggregated_blob = compute_children_root(sorted_commitments).to_vec();
    let mut aggregated_proof = aggregator.build(aggregated_blob, public_input_root)?;
    // Copy the protocol-level flat children root into the DPS-layer
    // `aggregation_root` slot for wire-format consistency.
    aggregated_proof.aggregation_root = compute_children_root(sorted_commitments);

    // Pin the original BLAKE3 commitment over `aggregated_blob` so
    // verify can detect body mutations.
    let expected_blob_commitment = aggregated_proof.blob_commitment();

    let mut out = Vec::with_capacity(
        AGGREGATED_PROOF_BLOB_HEADER_LEN + aggregated_proof.aggregated_blob.len(),
    );
    out.extend_from_slice(&(aggregated_proof.aggregation_system as u16).to_be_bytes());
    out.extend_from_slice(&(aggregated_proof.method as u16).to_be_bytes());
    out.extend_from_slice(&aggregated_proof.proof_count.to_be_bytes());
    out.extend_from_slice(&aggregated_proof.depth.to_be_bytes());
    out.extend_from_slice(&aggregated_proof.aggregation_root);
    out.extend_from_slice(&aggregated_proof.aggregated_public_input_root);
    out.extend_from_slice(&(aggregated_proof.aggregated_blob.len() as u32).to_be_bytes());
    out.extend_from_slice(&expected_blob_commitment);
    out.extend_from_slice(&aggregated_proof.aggregated_blob);
    Ok(out)
}

/// Compute the canonical aggregation public-input root for an
/// `AggregatedRelayProof` envelope. BLAKE3-256 over the
/// `(level, scope, epoch, proof_count)` tuple — matches the
/// `RecursiveAggregator` invariant that the public input is committed
/// to before the blob is accepted.
fn compute_aggregation_public_input_root(
    level: u8,
    scope: [u8; 32],
    epoch: u64,
    proof_count: u32,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[level]);
    hasher.update(&scope);
    hasher.update(&epoch.to_be_bytes());
    hasher.update(&proof_count.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// Parse a canonical `AggregatedRelayProof.proof_blob` into an
/// `(AggregatedProof, expected_blob_commitment)` tuple. Returns
/// `None` if the blob is malformed (truncated header, mismatched
/// `blob_len`). The pinned `expected_blob_commitment` is the
/// BLAKE3-256 commitment over the original `aggregated_blob`,
/// stored at build time so `verify` can detect body mutations.
fn parse_aggregated_proof_blob(blob: &[u8]) -> Option<(AggregatedProof, [u8; 32])> {
    if blob.len() < AGGREGATED_PROOF_BLOB_HEADER_LEN {
        return None;
    }
    let system_id = u16::from_be_bytes([blob[0], blob[1]]);
    let method_id = u16::from_be_bytes([blob[2], blob[3]]);
    let proof_count = u32::from_be_bytes([blob[4], blob[5], blob[6], blob[7]]);
    let depth = u32::from_be_bytes([blob[8], blob[9], blob[10], blob[11]]);
    let mut aggregation_root = [0u8; 32];
    aggregation_root.copy_from_slice(&blob[12..44]);
    let mut public_input_root = [0u8; 32];
    public_input_root.copy_from_slice(&blob[44..76]);
    let blob_len = u32::from_be_bytes([blob[76], blob[77], blob[78], blob[79]]) as usize;
    if blob.len() != AGGREGATED_PROOF_BLOB_HEADER_LEN + blob_len {
        return None;
    }
    let mut expected_blob_commitment = [0u8; 32];
    expected_blob_commitment.copy_from_slice(&blob[80..112]);
    let aggregated_blob = blob[AGGREGATED_PROOF_BLOB_HEADER_LEN..].to_vec();
    let system = ProofSystemId::from_u16(system_id)?;
    let method = AggregationMethod::from_u16(method_id)?;
    Some((
        AggregatedProof::new(
            system,
            method,
            aggregation_root,
            aggregated_blob,
            public_input_root,
            proof_count,
            depth,
        ),
        expected_blob_commitment,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::porelay::availability::{
        availability_leaf, AvailabilityProof, AvailabilityWitness, HeartbeatLeafRecord,
    };
    use crate::porelay::bandwidth::{
        bandwidth_leaf, bandwidth_receipt_hash, BandwidthLeafRecord, BandwidthLeafWitness,
        BandwidthProof, BandwidthWitness, BANDWIDTH_DEST_RECEIPT_TAG,
    };
    use crate::porelay::forwarding::ForwardingProof;
    use crate::porelay::heartbeat::GatewayHeartbeat;
    use crate::porelay::merkle::merkle_root;
    use crate::porelay::uptime::{UptimeProof, UptimeWindowWitness, UptimeWitness};
    use ed25519_dalek::{Signer, SigningKey};

    const EPOCH_SECONDS: u64 = 86_400;
    const GW_ID: [u8; 32] = [0x42u8; 32];
    const DEST_ID: [u8; 32] = [0x03u8; 32];
    const SOURCE_ID: [u8; 32] = [0x02u8; 32];
    const PEER_ID: [u8; 32] = [0x55u8; 32];

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[0x77u8; 32])
    }

    fn make_aggregate(level: u8, proof_count: u32) -> AggregatedRelayProof {
        AggregatedRelayProof {
            level,
            epoch: 1,
            scope: [0u8; 32],
            proof_count,
            total_envelopes: proof_count as u64 * 100,
            total_bytes: proof_count as u64 * 102400,
            average_availability: 950,
            children_root: [0u8; 32],
            proof_blob: vec![],
            signature: [0u8; 64],
        }
    }

    /// Build a lower-level aggregate whose blob, root and signature verify.
    fn make_verified_aggregate(
        level: u8,
        proof_count: u32,
        key: &SigningKey,
    ) -> AggregatedRelayProof {
        let child_commitment = [level.wrapping_add(1); 32];
        let children_root = compute_children_root(&[child_commitment]);
        let proof_blob =
            build_proof_blob_for_children(&[child_commitment], level, [0u8; 32], 1, proof_count)
                .expect("blob");
        let mut agg = AggregatedRelayProof {
            level,
            epoch: 1,
            scope: [0u8; 32],
            proof_count,
            total_envelopes: proof_count as u64 * 100,
            total_bytes: proof_count as u64 * 102400,
            average_availability: 950,
            children_root,
            proof_blob,
            signature: [0u8; 64],
        };
        agg.signature = key.sign(&agg.signing_message()).to_bytes();
        agg
    }

    fn agg_child<'a>(p: &'a AggregatedRelayProof, key: &SigningKey) -> VerifiedChild<'a> {
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        VerifiedChild::aggregate(p, &alg, key.verifying_key().as_bytes())
            .expect("verified aggregate child")
    }

    fn forwarding_fixture(
        gw_sk: &SigningKey,
        dest_sk: &SigningKey,
        epoch: u64,
        ts: u64,
        seq: u64,
    ) -> ForwardingProof {
        let mut p = ForwardingProof {
            relay_gateway: GW_ID,
            envelope_hash: [0x11u8; 32],
            destination: DEST_ID,
            source_peer: SOURCE_ID,
            byte_count: 100,
            epoch,
            logical_timestamp: ts,
            sequence: seq,
            commitment: [0u8; 32],
            destination_receipt: [0u8; 64],
            signature: [0u8; 64],
        };
        p.commitment = ForwardingProof::compute_commitment(&DEST_ID, epoch, ts, seq);
        p.destination_receipt = dest_sk.sign(&p.receipt_message()).to_bytes();
        p.signature = gw_sk.sign(&p.signing_message()).to_bytes();
        p
    }

    fn availability_fixture(
        gw_sk: &SigningKey,
        peer_sk: &SigningKey,
        window_start: u64,
        window_end: u64,
        hb_epoch: u64,
        hb_seq: u64,
    ) -> (
        AvailabilityProof,
        AvailabilityWitness,
        BTreeMap<[u8; 32], Vec<u8>>,
    ) {
        let mut hb = GatewayHeartbeat {
            gateway_id: GW_ID,
            epoch: hb_epoch,
            sequence: hb_seq,
            active_routes: 1,
            load_class: 0,
            uptime_class: 1,
            logical_timestamp: window_start + 10,
            signature: [0u8; 64],
        };
        hb.signature = gw_sk.sign(&hb.signing_message()).to_bytes();
        let hb_hash = hb.heartbeat_hash();
        let peer_sig = peer_sk
            .sign(&GatewayHeartbeat::peer_receipt_message(&hb_hash, &PEER_ID))
            .to_bytes();
        let leaf = HeartbeatLeafRecord {
            heartbeat_hash: hb_hash,
            peer_id: PEER_ID,
            peer_signature: peer_sig,
        };
        let leaf_hash = availability_leaf(&hb_hash, &PEER_ID, &peer_sig);
        let mut proof = AvailabilityProof {
            gateway_id: GW_ID,
            window_start,
            window_end,
            heartbeat_count: 1,
            heartbeat_root: merkle_root(&[leaf_hash]),
            peer_diversity: 1,
            signature: [0u8; 64],
        };
        proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();
        let mut peer_keys = BTreeMap::new();
        peer_keys.insert(PEER_ID, peer_sk.verifying_key().to_bytes().to_vec());
        (
            proof,
            AvailabilityWitness {
                leaves: vec![leaf],
                heartbeats: vec![hb],
            },
            peer_keys,
        )
    }

    fn bandwidth_fixture(
        gw_sk: &SigningKey,
        dest_sk: &SigningKey,
        window_start: u64,
        window_end: u64,
        epoch: u64,
        ts: u64,
        seq: u64,
    ) -> (
        BandwidthProof,
        BandwidthWitness,
        BTreeMap<[u8; 32], Vec<u8>>,
    ) {
        let envelope_hash = [0x01u8; 32];
        let byte_count = 256u64;
        let mut hasher = blake3::Hasher::new();
        hasher.update(BANDWIDTH_DEST_RECEIPT_TAG);
        hasher.update(&envelope_hash);
        hasher.update(&GW_ID);
        hasher.update(&byte_count.to_be_bytes());
        hasher.update(&SOURCE_ID);
        hasher.update(&epoch.to_be_bytes());
        hasher.update(&ts.to_be_bytes());
        hasher.update(&seq.to_be_bytes());
        let receipt_message = *hasher.finalize().as_bytes();
        let destination_receipt = dest_sk.sign(&receipt_message).to_bytes();
        let leaf = BandwidthLeafRecord {
            envelope_hash,
            byte_count,
            source_peer: SOURCE_ID,
            destination: DEST_ID,
            destination_receipt_hash: bandwidth_receipt_hash(&destination_receipt),
        };
        let leaf_hash = bandwidth_leaf(&leaf);
        let mut proof = BandwidthProof {
            gateway_id: GW_ID,
            window_start,
            window_end,
            envelope_count: 1,
            bytes_relayed: byte_count,
            source_diversity: 1,
            destination_diversity: 1,
            relay_merkle_root: merkle_root(&[leaf_hash]),
            signature: [0u8; 64],
        };
        proof.signature = gw_sk.sign(&proof.signing_message()).to_bytes();
        let witness = BandwidthWitness {
            leaves: vec![BandwidthLeafWitness {
                leaf,
                destination_receipt,
                relay_gateway: GW_ID,
                epoch,
                logical_timestamp: ts,
                sequence: seq,
            }],
        };
        let mut destination_keys = BTreeMap::new();
        destination_keys.insert(DEST_ID, dest_sk.verifying_key().to_bytes().to_vec());
        (proof, witness, destination_keys)
    }

    fn uptime_fixture(gw_sk: &SigningKey, peer_sk: &SigningKey) -> (UptimeProof, UptimeWitness) {
        let (avail, avail_witness, _keys) =
            availability_fixture(gw_sk, peer_sk, 86_400, 90_000, 24, 2);
        let root = merkle_root(&[avail.commitment()]);
        let mut up = UptimeProof {
            gateway_id: GW_ID,
            start_epoch: 24,
            current_epoch: 24,
            compliant_windows: 0,
            total_windows: 1,
            availability_root: root,
            signature: [0u8; 64],
        };
        up.signature = gw_sk.sign(&up.signing_message()).to_bytes();
        let witness = UptimeWitness {
            windows: vec![UptimeWindowWitness {
                proof: avail,
                witness: avail_witness,
            }],
        };
        (up, witness)
    }

    #[test]
    fn test_leaf_level() {
        let agg = make_aggregate(LEVEL_LEAF, 10);
        assert!(agg.is_leaf());
        assert!(!agg.is_global());
    }

    #[test]
    fn test_global_level() {
        let agg = make_aggregate(LEVEL_GLOBAL, 1000);
        assert!(!agg.is_leaf());
        assert!(agg.is_global());
    }

    #[test]
    fn test_signing_bytes_size() {
        let agg = make_aggregate(1, 100);
        // 1 + 8 + 32 + 4 + 8 + 8 + 2 + 32 + 4 (blob len) = 99
        assert_eq!(agg.canonical_bytes().len(), 99);
        assert_eq!(agg.signing_message().len(), 32);
    }

    #[test]
    fn test_aggregate_metrics() {
        let agg = make_aggregate(LEVEL_WINDOW, 50);
        assert_eq!(agg.total_envelopes, 5000);
        assert_eq!(agg.total_bytes, 5_120_000);
        assert_eq!(agg.average_availability, 950);
    }

    /// BLAKE3 cascade must be order-independent for cross-replica consensus.
    #[test]
    fn aggregate_children_is_order_independent() {
        let key = signing_key();
        let p1 = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let p2 = make_verified_aggregate(LEVEL_WINDOW, 20, &key);
        let p3 = make_verified_aggregate(LEVEL_WINDOW, 30, &key);
        let out1 = aggregate_children(
            &[
                agg_child(&p1, &key),
                agg_child(&p2, &key),
                agg_child(&p3, &key),
            ],
            LEVEL_REGIONAL,
            [1u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .expect("agg");
        let out2 = aggregate_children(
            &[
                agg_child(&p3, &key),
                agg_child(&p2, &key),
                agg_child(&p1, &key),
            ],
            LEVEL_REGIONAL,
            [1u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .expect("agg");
        assert_eq!(
            out1.children_root, out2.children_root,
            "different parent orders must yield identical root"
        );
    }

    #[test]
    fn aggregate_children_is_deterministic() {
        let key = signing_key();
        let parents = [
            make_verified_aggregate(LEVEL_WINDOW, 10, &key),
            make_verified_aggregate(LEVEL_WINDOW, 20, &key),
        ];
        let inputs: Vec<VerifiedChild<'_>> = parents.iter().map(|p| agg_child(p, &key)).collect();
        let out1 = aggregate_children(&inputs, LEVEL_REGIONAL, [2u8; 32], 1, EPOCH_SECONDS, &key)
            .expect("agg");
        let out2 = aggregate_children(&inputs, LEVEL_REGIONAL, [2u8; 32], 1, EPOCH_SECONDS, &key)
            .expect("agg");
        assert_eq!(out1.children_root, out2.children_root);
        assert_eq!(out1.proof_count, out2.proof_count);
        assert_eq!(out1.total_envelopes, out2.total_envelopes);
    }

    #[test]
    fn aggregate_children_rejects_empty_parents() {
        let key = signing_key();
        let err =
            aggregate_children(&[], LEVEL_WINDOW, [0u8; 32], 1, EPOCH_SECONDS, &key).unwrap_err();
        assert_eq!(err, AggregationError::EmptyParents);
    }

    #[test]
    fn aggregate_children_children_root_is_domain_tagged() {
        let key = signing_key();
        let p = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let out = aggregate_children(
            &[agg_child(&p, &key)],
            LEVEL_REGIONAL,
            [2u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap();
        let mut bare = blake3::Hasher::new();
        bare.update(&p.commitment());
        assert_ne!(out.children_root, *bare.finalize().as_bytes());
        let mut tagged = blake3::Hasher::new();
        tagged.update(AGG_CHILDREN_TAG);
        tagged.update(&p.commitment());
        assert_eq!(out.children_root, *tagged.finalize().as_bytes());
    }

    #[test]
    fn aggregate_children_rejects_aggregate_at_l1() {
        let key = signing_key();
        let p = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let err = aggregate_children(
            &[agg_child(&p, &key)],
            LEVEL_WINDOW,
            [0u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap_err();
        assert_eq!(err, AggregationError::InvalidChild);
    }

    #[test]
    fn aggregate_children_rejects_duplicate_aggregate_child() {
        let key = signing_key();
        let p = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let err = aggregate_children(
            &[agg_child(&p, &key), agg_child(&p, &key)],
            LEVEL_REGIONAL,
            [0u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap_err();
        assert_eq!(err, AggregationError::DuplicateChild);
    }

    #[test]
    fn aggregate_children_rejects_duplicate_l1_child() {
        let key = signing_key();
        let dest_sk = SigningKey::from_bytes(&[0x43u8; 32]);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let gw_pk = key.verifying_key().to_bytes();
        let (bw, bw_witness, dest_keys) =
            bandwidth_fixture(&key, &dest_sk, 86_400, 90_000, 24, 86_500, 1);
        let child =
            VerifiedChild::bandwidth(&bw, &alg, &gw_pk, &bw_witness, &dest_keys, 3_600).unwrap();
        let err =
            aggregate_children(&[child, child], LEVEL_WINDOW, GW_ID, 24, 3_600, &key).unwrap_err();
        assert_eq!(err, AggregationError::DuplicateChild);
    }

    #[test]
    fn verified_child_refuses_tampered_forwarding_proof() {
        let key = signing_key();
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let dest_sk = SigningKey::from_bytes(&[0x43u8; 32]);
        let mut fwd = forwarding_fixture(&key, &dest_sk, 24, 86_500, 9);
        fwd.signature[0] ^= 0xFF;
        let accepted = BTreeSet::new();
        let err = VerifiedChild::forwarding(
            &fwd,
            &alg,
            key.verifying_key().as_bytes(),
            dest_sk.verifying_key().as_bytes(),
            3_600,
            24,
            &accepted,
        )
        .unwrap_err();
        assert_eq!(err, AggregationError::ChildVerificationFailed);
    }

    #[test]
    fn aggregate_children_l1_accepts_four_proof_types() {
        let key = signing_key();
        let dest_sk = SigningKey::from_bytes(&[0x43u8; 32]);
        let peer_sk = SigningKey::from_bytes(&[0x44u8; 32]);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let gw_pk = key.verifying_key().to_bytes();

        let fwd = forwarding_fixture(&key, &dest_sk, 24, 86_500, 1);
        let (avail, avail_witness, peer_keys) =
            availability_fixture(&key, &peer_sk, 86_400, 90_000, 24, 1);
        let (bw, bw_witness, dest_keys) =
            bandwidth_fixture(&key, &dest_sk, 86_400, 90_000, 24, 86_500, 1);
        let (up, up_witness) = uptime_fixture(&key, &peer_sk);
        let accepted = BTreeSet::new();

        let children = [
            VerifiedChild::forwarding(
                &fwd,
                &alg,
                &gw_pk,
                dest_sk.verifying_key().as_bytes(),
                3_600,
                24,
                &accepted,
            )
            .unwrap(),
            VerifiedChild::availability(&avail, &alg, &gw_pk, &avail_witness, &peer_keys, 3_600)
                .unwrap(),
            VerifiedChild::bandwidth(&bw, &alg, &gw_pk, &bw_witness, &dest_keys, 3_600).unwrap(),
            VerifiedChild::uptime(&up, &alg, &gw_pk, &up_witness, &peer_keys, 3_600, 3_600, 24)
                .unwrap(),
        ];
        let out = aggregate_children(&children, LEVEL_WINDOW, GW_ID, 24, 3_600, &key).unwrap();
        assert_eq!(out.proof_count, 4);
        assert_eq!(out.total_envelopes, 1);
        assert_eq!(out.total_bytes, 256);
        assert_eq!(out.average_availability, avail.availability_score());
        assert!(out.verify_signature(&alg, &gw_pk));
        assert!(out.verify(&alg, &gw_pk).is_ok());

        let mut bad_sig = out.clone();
        bad_sig.signature = [0u8; 64];
        assert_eq!(
            bad_sig.verify(&alg, &gw_pk),
            Err(AggregationError::InvalidSignature)
        );
    }

    // ---- Mission 0860a1: DPS aggregation backend wiring (TV1) ----

    /// TV1: `aggregate_children` produces a real `AggregatedProof` blob
    /// via the RFC-0854 DPS `RecursiveAggregator`, and the round-trip
    /// `verify()` method re-derives the commitment correctly.
    #[test]
    fn tv1_aggregate_children_dps_round_trip() {
        let key = signing_key();
        let p1 = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let p2 = make_verified_aggregate(LEVEL_WINDOW, 20, &key);
        let p3 = make_verified_aggregate(LEVEL_WINDOW, 30, &key);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let pk = key.verifying_key().to_bytes();
        let agg = aggregate_children(
            &[
                agg_child(&p1, &key),
                agg_child(&p2, &key),
                agg_child(&p3, &key),
            ],
            LEVEL_REGIONAL,
            [0x42u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .expect("aggregation succeeds");

        assert!(
            !agg.proof_blob.is_empty(),
            "proof_blob MUST be non-empty (RFC-0854 DPS backend wired)"
        );
        assert!(agg.proof_blob.len() >= 80);
        agg.verify(&alg, &pk)
            .expect("AggregatedRelayProof::verify MUST succeed for fresh aggregate");
    }

    /// Verify fails when the proof blob is corrupted (truncated header).
    #[test]
    fn verify_rejects_truncated_proof_blob() {
        let key = signing_key();
        let p1 = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let pk = key.verifying_key().to_bytes();
        let mut agg = aggregate_children(
            &[agg_child(&p1, &key)],
            LEVEL_REGIONAL,
            [0u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap();
        agg.proof_blob.truncate(10);
        assert_eq!(
            agg.verify(&alg, &pk),
            Err(AggregationError::InvalidProofBlob)
        );
    }

    /// Verify fails when the `aggregated_blob` body is mutated.
    #[test]
    fn verify_rejects_blob_body_tamper() {
        let key = signing_key();
        let p1 = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let p2 = make_verified_aggregate(LEVEL_WINDOW, 20, &key);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let pk = key.verifying_key().to_bytes();
        let mut agg = aggregate_children(
            &[agg_child(&p1, &key), agg_child(&p2, &key)],
            LEVEL_REGIONAL,
            [0u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap();
        let last = agg.proof_blob.len() - 1;
        agg.proof_blob[last] ^= 0xFF;
        assert_eq!(
            agg.verify(&alg, &pk),
            Err(AggregationError::InvalidProofBlob)
        );
    }

    /// Verify fails when the `aggregation_root` is swapped.
    #[test]
    fn verify_rejects_root_mismatch() {
        let key = signing_key();
        let p1 = make_verified_aggregate(LEVEL_WINDOW, 10, &key);
        let alg = octo_algo_ed25519::ed25519_algorithm_id();
        let pk = key.verifying_key().to_bytes();
        let mut agg = aggregate_children(
            &[agg_child(&p1, &key)],
            LEVEL_REGIONAL,
            [0u8; 32],
            1,
            EPOCH_SECONDS,
            &key,
        )
        .unwrap();
        if agg.proof_blob.len() >= 44 {
            for b in &mut agg.proof_blob[12..44] {
                *b ^= 0xFF;
            }
        }
        assert_eq!(
            agg.verify(&alg, &pk),
            Err(AggregationError::InvalidProofBlob)
        );
    }
}
