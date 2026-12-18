//! The retained epoch record, its chain link, inclusion proof and anchor
//! surface (RFC-0985 §C7).
//!
//! An identity's retention ledger is a chain of [`EpochRetentionRecord`]s, one
//! per retained epoch. Each record commits to its predecessor with
//! [`record_link`], so rewriting an earlier record invalidates every later one.
//! A [`ConsistencyProof`] proves that one record is a leaf of a Merkle tree
//! whose root is carried in the proof, and a [`RetentionAnchor`] is a
//! witness-signed commitment to an identity's ledger head, record count and
//! Merkle root.
//!
//! # What this module does and does not close
//!
//! Chaining detects a rewrite of an earlier record — the later record's
//! `previous` names a hash that no longer exists. It does **not** detect
//! truncation: the genesis constant [`genesis_previous`] is a function of the
//! identity alone, so a writer who drops the oldest records and re-signs the
//! new earliest record against the same constant produces a chain that
//! verifies on its own.
//!
//! RFC-0985 §C7.1.1 specifies [`RetentionAnchor`] as the surface that closes
//! the truncation gap and §C7.5's [`RetentionGap::WholeChainRewrite`] gap.
//! Mission `0985-the-retention-anchor` (claimed 2026-12-17) chose the witness
//! set and publication cadence: the witness is the chain's governance authority
//! fixed at genesis, whose key is read from its DID document in the registry —
//! never the ledger holder — and an anchor is published at most once per
//! identity per chain epoch. With an anchor published by that witness and
//! presented with the ledger, truncation and whole-chain rewrite fail the rules
//! in [`verify_presented_ledger`]; a deployment that never publishes an anchor
//! has no anchor to verify against, so the gap stays open without one. The
//! ledger and anchor storage substrate lives in the registry implementations
//! (`InMemoryDidRegistry`, `StoolapDidRegistry`).
//!
//! # Pinned record-signature preimage (RFC-0985 leaves it unallocated)
//!
//! RFC-0985 §C7.4 says records are written through RFC-0983's authorized write
//! under the identity's root key, and [`SignedEpochRecord::signature`] says
//! "the root key's signature, per RFC-0983's authorized write". RFC-0985 does
//! **not** allocate a signature domain, purpose or preimage for the record
//! signature itself. This crate pins one construction and uses it in every
//! verification path here:
//!
//! ```text
//! signature_preimage = RETENTION_RECORD_SIGNATURE_DOMAIN
//!                      ‖ dcs(EpochRetentionRecord)
//! ```
//!
//! [`RETENTION_RECORD_SIGNATURE_DOMAIN`] is an implementation-pinned prefix
//! (`cipherocto/retention-record-signature/v1`), not an RFC-allocated domain.
//! It is distinct from [`RETENTION_CHAIN_DOMAIN`] and
//! [`RETENTION_LEAF_DOMAIN`], so the signed bytes can never be mistaken for the
//! link-hash or leaf-hash preimage (those are hashed with BLAKE3; the signature
//! is over this raw preimage under the caller-supplied root key). A future RFC
//! may allocate the preimage; until then [`epoch_record_signature_preimage`] is
//! the single source of truth here.
//!
//! # Layer and purity
//!
//! Layer B. Every verification function is pure (RFC-0008 class A): it reads
//! no storage, no clock and no randomness, and takes the root/witness public
//! key and the [`SignatureAlgorithm`] as caller-supplied values. The recording
//! keyholder resolves the key and algorithm through
//! [`crate::AlgorithmRegistry`] and the identity's DID document; this module
//! only verifies against what the caller supplies.
//!
//! [`RetentionGap::WholeChainRewrite`]: crate::retention::RetentionGap::WholeChainRewrite

use octo_determin::dcs::{
    dcs_serialize_bytes, dcs_serialize_string, dcs_serialize_struct, dcs_serialize_u64,
};
use thiserror::Error;

use crate::registry::DidRegistryError;
use crate::signature_algorithm::SignatureAlgorithm;

/// Domain prefix for a Merkle leaf: `BLAKE3(RETENTION_LEAF_DOMAIN ‖
/// dcs(record))` (RFC-0985 §C7.1.2, 28 bytes).
pub const RETENTION_LEAF_DOMAIN: &[u8] = b"cipherocto/retention-leaf/v1";

/// Domain prefix for a Merkle node: `BLAKE3(RETENTION_NODE_DOMAIN ‖ left ‖
/// right)` (RFC-0985 §C7.1.2, 28 bytes).
pub const RETENTION_NODE_DOMAIN: &[u8] = b"cipherocto/retention-node/v1";

/// Domain prefix for a chain link: `BLAKE3(RETENTION_CHAIN_DOMAIN ‖ dcs(record))`
/// or `BLAKE3(RETENTION_CHAIN_DOMAIN ‖ dcs_string(identity))` for genesis
/// (RFC-0985 §C7.1/§C7.1.2, 29 bytes).
pub const RETENTION_CHAIN_DOMAIN: &[u8] = b"cipherocto/retention-chain/v1";

/// Domain prefix for a [`RetentionAnchor`] witness signature (RFC-0985
/// §C7.1.1/§C7.1.2, 30 bytes).
pub const RETENTION_ANCHOR_DOMAIN: &[u8] = b"cipherocto/retention-anchor/v1";

/// Implementation-pinned domain prefix for a [`SignedEpochRecord`]'s signature
/// over the record.
///
/// **Not RFC-allocated.** RFC-0985 §C7.4 routes records through RFC-0983's
/// authorized write but allocates no record-signature domain or preimage; this
/// crate pins `RETENTION_RECORD_SIGNATURE_DOMAIN ‖ dcs(record)` (see the module
/// docs). It is a distinct prefix from the link, leaf, node and anchor domains.
pub const RETENTION_RECORD_SIGNATURE_DOMAIN: &[u8] = b"cipherocto/retention-record-signature/v1";

/// One retained fact about one identity at one epoch (RFC-0985 §C7).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct EpochRetentionRecord {
    /// The identity the record is about, in the RFC-0010 canonical DID form,
    /// carried verbatim with no further normalisation.
    pub identity: String,
    /// The epoch this record covers. Never `RESERVED_EPOCH`.
    pub epoch: u64,
    /// `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(predecessor))`, or
    /// [`genesis_previous`] when this identity has no lower-epoch record.
    pub previous: [u8; 32],
    /// The retained fact, DCS-encoded.
    pub body: Vec<u8>,
}

/// A record plus the root key's signature over it (RFC-0985 §C7).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct SignedEpochRecord {
    /// The record.
    pub record: EpochRetentionRecord,
    /// The root key's signature over the record under
    /// [`RETENTION_RECORD_SIGNATURE_DOMAIN`] — see the module docs; the RFC
    /// leaves this preimage unallocated.
    pub signature: Vec<u8>,
}

/// A Merkle **inclusion** proof: the record at `epoch` is a leaf of the tree
/// whose root is `root` (RFC-0985 §C7.1.2).
///
/// This is single-leaf inclusion only; it is not a prefix-consistency proof
/// (RFC-0985 §C7 explicitly withdraws that claim).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct ConsistencyProof {
    /// The epoch of the record this proof includes.
    pub epoch: u64,
    /// The root the leaf is proved against.
    pub root: [u8; 32],
    /// The leaf at `epoch`.
    pub leaf: [u8; 32],
    /// The sibling path from `leaf` to `root`, bottom level first.
    pub path: Vec<[u8; 32]>,
    /// One bit per path step, bottom level first: `false` means the sibling is
    /// on the **right** (the running hash is the left child), `true` means the
    /// sibling is on the **left**. The leaf's index is these bits read
    /// least-significant bit first.
    pub position_bits: Vec<bool>,
    /// The node-hash domain; it MUST be byte-equal to [`RETENTION_NODE_DOMAIN`].
    pub node_domain: Vec<u8>,
}

/// A witness-signed commitment to an identity's ledger head (RFC-0985 §C7.1.1).
///
/// The anchor commits to the **full written prefix**, including records a
/// retention policy has since pruned; pruning never changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct RetentionAnchor {
    /// The identity whose ledger this anchors, in the RFC-0010 canonical DID form.
    pub identity: String,
    /// The highest epoch the anchor commits to.
    pub head_epoch: u64,
    /// The [`record_link`] hash of the record at `head_epoch`.
    pub head_record_hash: [u8; 32],
    /// The number of records the full written prefix holds, including pruned ones.
    pub record_count: u64,
    /// The Merkle root over the full written prefix at original indices.
    pub root: [u8; 32],
    /// The witness's signature over `RETENTION_ANCHOR_DOMAIN ‖ dcs(anchor five
    /// fields)`.
    pub witness_signature: Vec<u8>,
}

/// Why a retention record, proof, ledger or anchor was refused.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RetentionRecordError {
    /// `RESERVED_EPOCH` (zero) is not a valid retention epoch.
    #[error("epoch {epoch} is RESERVED_EPOCH and is not a valid retention epoch")]
    ReservedEpoch {
        /// The reserved epoch.
        epoch: u64,
    },
    /// The records do not share one identity.
    #[error("retention records do not share one identity: expected {expected}, found {found}")]
    IdentityMismatch {
        /// The identity the sequence requires.
        expected: String,
        /// The identity a record carried instead.
        found: String,
    },
    /// Epochs are not strictly ascending.
    #[error("retention epochs are not strictly ascending: {previous} then {current}")]
    EpochNotAscending {
        /// The previous epoch.
        previous: u64,
        /// The epoch below it.
        current: u64,
    },
    /// Two records carry the same epoch.
    #[error("duplicate retention epoch {epoch}")]
    DuplicateEpoch {
        /// The repeated epoch.
        epoch: u64,
    },
    /// A record's signature did not verify under the supplied root key.
    #[error("record signature at epoch {epoch} did not verify")]
    SignatureInvalid {
        /// The epoch of the refused record.
        epoch: u64,
    },
    /// A record's `previous` does not equal the link of its greatest lower-epoch
    /// predecessor (or the genesis constant when it has none).
    #[error("retention previous link mismatch at epoch {epoch}")]
    PreviousMismatch {
        /// The epoch of the refused record.
        epoch: u64,
        /// The required link.
        expected: [u8; 32],
        /// The link the record carried.
        found: [u8; 32],
    },
    /// `position_bits` and `path` have different lengths.
    #[error(
        "retention proof position_bits length {bits_len} does not equal path length {path_len}"
    )]
    PositionBitsLengthMismatch {
        /// `path.len()`.
        path_len: usize,
        /// `position_bits.len()`.
        bits_len: usize,
    },
    /// The proof's `node_domain` is not [`RETENTION_NODE_DOMAIN`].
    #[error("retention proof node_domain is not RETENTION_NODE_DOMAIN")]
    NodeDomainMismatch,
    /// The proof's epoch does not match the record it was handed.
    #[error("retention proof epoch {proof_epoch} does not match record epoch {record_epoch}")]
    ProofEpochMismatch {
        /// The epoch the proof names.
        proof_epoch: u64,
        /// The epoch the record carries.
        record_epoch: u64,
    },
    /// The proof's leaf does not match the leaf recomputed from the record.
    #[error("retention proof leaf does not match the recomputed record leaf")]
    ProofLeafMismatch,
    /// The folded path does not equal the proof's root.
    #[error("retention proof root does not match the computed root")]
    ProofRootMismatch,
    /// The proof's inclusion index overflows `u64`.
    #[error("retention proof inclusion index overflows u64")]
    ProofIndexOverflow,
    /// The proof's inclusion index is not below the anchor's `record_count`.
    #[error("retention proof inclusion index is out of range for record_count {record_count}")]
    ProofIndexOutOfRange {
        /// The anchor's `record_count`.
        record_count: u64,
    },
    /// No record exists at the requested epoch for the identity.
    #[error("no retention record at epoch {epoch} for identity {identity}")]
    RecordNotFound {
        /// The identity searched.
        identity: String,
        /// The epoch searched.
        epoch: u64,
    },
    /// The anchor's witness signature did not verify.
    #[error("witness signature over the retention anchor did not verify")]
    WitnessSignatureInvalid,
    /// The anchor's `head_epoch` does not match the presented head's epoch.
    #[error("anchor head epoch {anchor_epoch} does not match presented head epoch {head_epoch}")]
    AnchorHeadEpochMismatch {
        /// The anchor's committed head epoch.
        anchor_epoch: u64,
        /// The presented head's epoch.
        head_epoch: u64,
    },
    /// The anchor's `head_record_hash` does not match the presented head link.
    #[error("anchor head record hash does not match the presented head record link")]
    AnchorHeadHashMismatch,
    /// The inclusion proof's root does not equal the anchor's root.
    #[error("anchor root does not match the inclusion proof root")]
    AnchorRootMismatch,
    /// The presented ledger is empty.
    #[error("presented ledger is empty")]
    EmptyLedger,
    /// A presented record's `previous` names a predecessor the presented ledger
    /// does not hold, and no admissible inclusion proof was supplied.
    #[error(
        "presented record at epoch {epoch} names a predecessor the presented ledger does not hold"
    )]
    MissingPredecessor {
        /// The epoch of the record with the missing predecessor.
        epoch: u64,
    },
    /// The presented ledger holds fewer records than the anchor's `record_count`
    /// and no inclusion proof was supplied.
    #[error(
        "presented ledger holds {presented} records, fewer than the anchor record_count {record_count}, with no inclusion proof"
    )]
    LedgerShorterThanRecordCount {
        /// The number of presented records.
        presented: u64,
        /// The anchor's `record_count`.
        record_count: u64,
    },
    /// The presented ledger holds more records than the anchor's `record_count`.
    #[error(
        "presented ledger holds {presented} records, more than the anchor record_count {record_count}"
    )]
    LedgerExceedsRecordCount {
        /// The number of presented records.
        presented: u64,
        /// The anchor's `record_count`.
        record_count: u64,
    },
    /// The chain's governance authority is the identity whose ledger is being
    /// anchored: a ledger holder cannot witness its own ledger (RFC-0985
    /// §C7.1.1).
    #[error(
        "anchor witness for {identity} is the ledger holder and cannot witness its own ledger"
    )]
    WitnessIsLedgerHolder {
        /// The identity whose ledger was being anchored.
        identity: String,
    },
    /// The supplied witness authority is not the chain's governance authority.
    #[error("anchor witness {found} is not the chain's governance authority {expected}")]
    WitnessAuthorityMismatch {
        /// The authority DID fixed at genesis.
        expected: String,
        /// The DID the supplied witness named.
        found: String,
    },
    /// The anchor's head epoch is ahead of the current publication epoch.
    #[error("anchor head epoch {head_epoch} is ahead of the current epoch {current_epoch}")]
    AnchorHeadAheadOfCurrentEpoch {
        /// The anchor's head epoch.
        head_epoch: u64,
        /// The current publication epoch.
        current_epoch: u64,
    },
    /// An anchor was already published for this identity at this epoch.
    #[error("an anchor was already published at epoch {epoch}")]
    AnchorAlreadyPublishedAtEpoch {
        /// The publication epoch already recorded.
        epoch: u64,
    },
}

// -----------------------------------------------------------------------------
// DCS encoding helpers (RFC-0985 §C7.1.2 field-id tables)
// -----------------------------------------------------------------------------

fn dcs_bytes(data: &[u8]) -> Vec<u8> {
    dcs_serialize_bytes(data).unwrap_or_default()
}

fn dcs_string(s: &str) -> Vec<u8> {
    dcs_serialize_string(s).unwrap_or_default()
}

fn dcs_struct(fields: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    dcs_serialize_struct(&borrowed).unwrap_or_default()
}

fn hash_parts(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    let out = hasher.finalize();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(out.as_bytes());
    hash
}

fn node(domain: &[u8], left: [u8; 32], right: [u8; 32]) -> [u8; 32] {
    hash_parts(&[domain, &left, &right])
}

/// Encode an [`EpochRetentionRecord`] per RFC-0985 §C7.1.2's field-id table.
///
/// Field ids: `1` `identity` STRING, `2` `epoch` u64 big-endian, `3`
/// `previous` BYTES (`u32_be(32)` then the 32 bytes), `4` `body` BYTES.
#[must_use]
pub fn encode_epoch_retention_record_dcs(record: &EpochRetentionRecord) -> Vec<u8> {
    dcs_struct(vec![
        (1, dcs_string(&record.identity)),
        (2, dcs_serialize_u64(record.epoch)),
        (3, dcs_bytes(&record.previous)),
        (4, dcs_bytes(&record.body)),
    ])
}

/// Encode a [`RetentionAnchor`]'s five signed fields per RFC-0985 §C7.1.1's
/// field-id table.
///
/// Field ids: `1` `identity` STRING, `2` `head_epoch` u64 big-endian, `3`
/// `head_record_hash` BYTES, `4` `record_count` u64 big-endian, `5` `root`
/// BYTES. `witness_signature` is excluded — it is the signature over this
/// encoding.
#[must_use]
pub fn encode_retention_anchor_dcs(anchor: &RetentionAnchor) -> Vec<u8> {
    dcs_struct(vec![
        (1, dcs_string(&anchor.identity)),
        (2, dcs_serialize_u64(anchor.head_epoch)),
        (3, dcs_bytes(&anchor.head_record_hash)),
        (4, dcs_serialize_u64(anchor.record_count)),
        (5, dcs_bytes(&anchor.root)),
    ])
}

// -----------------------------------------------------------------------------
// Link and leaf constructions (RFC-0985 §C7.1, §C7.1.2)
// -----------------------------------------------------------------------------

/// The genesis predecessor link for an identity: `BLAKE3-256(RETENTION_CHAIN_DOMAIN
/// ‖ dcs_string(identity))` (RFC-0985 §C7.1).
///
/// It is a function of the identity alone; it distinguishes an absent
/// predecessor from a present one and does not detect truncation.
#[must_use]
pub fn genesis_previous(identity: &str) -> [u8; 32] {
    let encoded_identity = dcs_string(identity);
    hash_parts(&[RETENTION_CHAIN_DOMAIN, &encoded_identity])
}

/// A record's chain-link hash: `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖
/// dcs(record))` (RFC-0985 §C7.1).
///
/// Domain-separated from [`record_leaf`]: a leaf can never be substituted for a
/// link and a link can never be substituted for a leaf.
#[must_use]
pub fn record_link(record: &EpochRetentionRecord) -> [u8; 32] {
    let encoded_record = encode_epoch_retention_record_dcs(record);
    hash_parts(&[RETENTION_CHAIN_DOMAIN, &encoded_record])
}

/// A record's Merkle leaf: `BLAKE3-256(RETENTION_LEAF_DOMAIN ‖ dcs(record))`
/// (RFC-0985 §C7.1.2).
#[must_use]
pub fn record_leaf(record: &EpochRetentionRecord) -> [u8; 32] {
    let encoded_record = encode_epoch_retention_record_dcs(record);
    hash_parts(&[RETENTION_LEAF_DOMAIN, &encoded_record])
}

/// The empty leaf: `BLAKE3-256(RETENTION_LEAF_DOMAIN)` (RFC-0985 §C7.1.2).
///
/// A record's DCS encoding is never empty, so no record can produce this
/// preimage. It pads the leaf array to the next power of two.
#[must_use]
pub fn empty_leaf() -> [u8; 32] {
    hash_parts(&[RETENTION_LEAF_DOMAIN])
}

// -----------------------------------------------------------------------------
// Signatures (see module docs for the pinned preimage)
// -----------------------------------------------------------------------------

/// The pinned preimage a [`SignedEpochRecord::signature`] signs:
/// `RETENTION_RECORD_SIGNATURE_DOMAIN ‖ dcs(record)`.
///
/// RFC-0985 does not allocate this preimage; see the module docs. It is
/// domain-separated from the link and leaf constructions by its own prefix.
#[must_use]
pub fn epoch_record_signature_preimage(record: &EpochRetentionRecord) -> Vec<u8> {
    let encoded_record = encode_epoch_retention_record_dcs(record);
    let mut out =
        Vec::with_capacity(RETENTION_RECORD_SIGNATURE_DOMAIN.len() + encoded_record.len());
    out.extend_from_slice(RETENTION_RECORD_SIGNATURE_DOMAIN);
    out.extend_from_slice(&encoded_record);
    out
}

/// The preimage a [`RetentionAnchor::witness_signature`] signs:
/// `RETENTION_ANCHOR_DOMAIN ‖ dcs(anchor five fields)` (RFC-0985 §C7.1.1).
#[must_use]
pub fn anchor_signature_preimage(anchor: &RetentionAnchor) -> Vec<u8> {
    let encoded = encode_retention_anchor_dcs(anchor);
    let mut out = Vec::with_capacity(RETENTION_ANCHOR_DOMAIN.len() + encoded.len());
    out.extend_from_slice(RETENTION_ANCHOR_DOMAIN);
    out.extend_from_slice(&encoded);
    out
}

/// Verify one signed record's signature under the caller-supplied root public
/// key and algorithm (RFC-0985 §C7.2, first half; RFC-0008 class A).
///
/// # Errors
/// [`RetentionRecordError::SignatureInvalid`] when the signature does not
/// verify under `algorithm` and `root_public_key`.
pub fn verify_signed_epoch_record(
    signed: &SignedEpochRecord,
    root_public_key: &[u8],
    algorithm: &dyn SignatureAlgorithm,
) -> Result<(), RetentionRecordError> {
    let preimage = epoch_record_signature_preimage(&signed.record);
    algorithm
        .verify(root_public_key, &preimage, &signed.signature)
        .map_err(|_| RetentionRecordError::SignatureInvalid {
            epoch: signed.record.epoch,
        })
}

// -----------------------------------------------------------------------------
// Ledger linkage helpers and verification (RFC-0985 §C7.1, §C7.2, §C7.3)
// -----------------------------------------------------------------------------

/// Compute the `previous` a new record at `epoch` must carry from an ordered
/// ledger (RFC-0985 §C7.1).
///
/// The predecessor is the record with the greatest `epoch` strictly less than
/// `epoch` — not `epoch - 1`, which need not exist for non-contiguous
/// retention. When no lower-epoch record exists the result is
/// [`genesis_previous`].
///
/// # Errors
/// - [`RetentionRecordError::ReservedEpoch`] when `epoch` is `RESERVED_EPOCH`.
/// - [`RetentionRecordError::IdentityMismatch`] when a ledger record belongs to
///   a different identity.
/// - [`RetentionRecordError::DuplicateEpoch`] when the ledger already holds
///   `epoch`.
pub fn expected_previous(
    ledger: &[EpochRetentionRecord],
    identity: &str,
    epoch: u64,
) -> Result<[u8; 32], RetentionRecordError> {
    if epoch == octo_time::epoch::RESERVED_EPOCH {
        return Err(RetentionRecordError::ReservedEpoch { epoch });
    }
    let mut predecessor: Option<&EpochRetentionRecord> = None;
    for record in ledger {
        if record.identity != identity {
            return Err(RetentionRecordError::IdentityMismatch {
                expected: identity.to_string(),
                found: record.identity.clone(),
            });
        }
        if record.epoch == epoch {
            return Err(RetentionRecordError::DuplicateEpoch { epoch });
        }
        if record.epoch < epoch {
            let replace = match predecessor {
                None => true,
                Some(current) => record.epoch > current.epoch,
            };
            if replace {
                predecessor = Some(record);
            }
        }
    }
    Ok(match predecessor {
        Some(record) => record_link(record),
        None => genesis_previous(identity),
    })
}

/// Build a new [`EpochRetentionRecord`] whose `previous` is computed from the
/// ordered ledger per [`expected_previous`] (RFC-0985 §C7.1 / Determinism 5).
///
/// # Errors
/// The same refusals as [`expected_previous`].
pub fn append_epoch_record(
    ledger: &[EpochRetentionRecord],
    identity: &str,
    epoch: u64,
    body: Vec<u8>,
) -> Result<EpochRetentionRecord, RetentionRecordError> {
    let previous = expected_previous(ledger, identity, epoch)?;
    Ok(EpochRetentionRecord {
        identity: identity.to_string(),
        epoch,
        previous,
        body,
    })
}

/// Verify a signed retention ledger: signatures first, then identity, epoch
/// order and linkage (RFC-0985 §C7.2).
///
/// An empty ledger verifies (the lifecycle's "no record" state). A non-empty
/// ledger must share one identity, be strictly ascending by epoch, exclude
/// `RESERVED_EPOCH`, start at [`genesis_previous`] and have each later
/// record's `previous` equal to [`record_link`] of its predecessor. Because the
/// epochs are ascending, the predecessor is the greatest lower epoch; a rewrite
/// of an earlier record changes its link and fails the next record's
/// `previous`.
///
/// The signature check runs over **every** record before any linkage check, so
/// a record with an invalid signature is always refused as a signature failure
/// rather than being accepted for having valid linkage.
///
/// # Errors
/// - [`RetentionRecordError::SignatureInvalid`] for the first record whose
///   signature does not verify.
/// - [`RetentionRecordError::ReservedEpoch`],
///   [`RetentionRecordError::IdentityMismatch`],
///   [`RetentionRecordError::DuplicateEpoch`],
///   [`RetentionRecordError::EpochNotAscending`] for a malformed sequence.
/// - [`RetentionRecordError::PreviousMismatch`] for a broken chain link.
pub fn verify_retention_ledger(
    ledger: &[SignedEpochRecord],
    root_public_key: &[u8],
    algorithm: &dyn SignatureAlgorithm,
) -> Result<(), RetentionRecordError> {
    // C7.2: signature first.
    for signed in ledger {
        verify_signed_epoch_record(signed, root_public_key, algorithm)?;
    }

    let mut first_identity: Option<&str> = None;
    let mut previous_epoch: Option<u64> = None;
    for (index, signed) in ledger.iter().enumerate() {
        let record = &signed.record;
        if record.epoch == octo_time::epoch::RESERVED_EPOCH {
            return Err(RetentionRecordError::ReservedEpoch {
                epoch: record.epoch,
            });
        }
        if let Some(expected) = first_identity {
            if record.identity != expected {
                return Err(RetentionRecordError::IdentityMismatch {
                    expected: expected.to_string(),
                    found: record.identity.clone(),
                });
            }
        } else {
            first_identity = Some(&record.identity);
        }
        if let Some(prev) = previous_epoch {
            if record.epoch == prev {
                return Err(RetentionRecordError::DuplicateEpoch {
                    epoch: record.epoch,
                });
            }
            if record.epoch < prev {
                return Err(RetentionRecordError::EpochNotAscending {
                    previous: prev,
                    current: record.epoch,
                });
            }
        }
        previous_epoch = Some(record.epoch);

        let expected_previous = if index == 0 {
            genesis_previous(&record.identity)
        } else {
            record_link(&ledger[index - 1].record)
        };
        if record.previous != expected_previous {
            return Err(RetentionRecordError::PreviousMismatch {
                epoch: record.epoch,
                expected: expected_previous,
                found: record.previous,
            });
        }
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// Merkle tree and inclusion proofs (RFC-0985 §C7.1.2, §C7.3)
// -----------------------------------------------------------------------------

fn build_tree_levels(
    records: &[EpochRetentionRecord],
    identity: &str,
) -> Result<Vec<Vec<[u8; 32]>>, RetentionRecordError> {
    if records.is_empty() {
        return Err(RetentionRecordError::EmptyLedger);
    }
    let mut previous_epoch: Option<u64> = None;
    let mut leaves = Vec::with_capacity(records.len());
    for record in records {
        if record.identity != identity {
            return Err(RetentionRecordError::IdentityMismatch {
                expected: identity.to_string(),
                found: record.identity.clone(),
            });
        }
        if record.epoch == octo_time::epoch::RESERVED_EPOCH {
            return Err(RetentionRecordError::ReservedEpoch {
                epoch: record.epoch,
            });
        }
        if let Some(prev) = previous_epoch {
            if record.epoch == prev {
                return Err(RetentionRecordError::DuplicateEpoch {
                    epoch: record.epoch,
                });
            }
            if record.epoch < prev {
                return Err(RetentionRecordError::EpochNotAscending {
                    previous: prev,
                    current: record.epoch,
                });
            }
        }
        previous_epoch = Some(record.epoch);
        leaves.push(record_leaf(record));
    }

    let padded = leaves.len().next_power_of_two();
    leaves.resize(padded, empty_leaf());
    let mut levels = vec![leaves];
    while levels.last().map_or(0, Vec::len) > 1 {
        let current = levels.last().expect("levels is never empty");
        let next: Vec<[u8; 32]> = current
            .chunks_exact(2)
            .map(|pair| node(RETENTION_NODE_DOMAIN, pair[0], pair[1]))
            .collect();
        levels.push(next);
    }
    Ok(levels)
}

/// Compute the Merkle root over an identity's records in ascending epoch order
/// (RFC-0985 §C7.1.2).
///
/// Leaves are padded with [`empty_leaf`] to the next power of two. The records
/// must be non-empty, share `identity`, be strictly ascending by epoch, and
/// exclude `RESERVED_EPOCH`.
///
/// # Errors
/// The sequence refusals of [`build_proof`].
pub fn retention_merkle_root(
    records: &[EpochRetentionRecord],
    identity: &str,
) -> Result<[u8; 32], RetentionRecordError> {
    let levels = build_tree_levels(records, identity)?;
    let root = levels
        .last()
        .and_then(|level| level.first())
        .copied()
        .ok_or(RetentionRecordError::EmptyLedger)?;
    Ok(root)
}

/// Build the inclusion proof for the record at `epoch` for `identity`
/// (RFC-0985 §C7.1.2).
///
/// `records` are that identity's records ascending by epoch at indices
/// `0..n-1`; the leaf array is padded to the next power of two with
/// [`empty_leaf`]. `path` and `position_bits` are bottom-level first, and
/// `position_bits` is the leaf index read least-significant bit first.
///
/// For a one-leaf tree the path and bits are empty and `root == leaf`
/// (TV-0985-2, RFC-0985 §C7.3).
///
/// # Errors
/// - [`RetentionRecordError::EmptyLedger`] if `records` is empty.
/// - [`RetentionRecordError::IdentityMismatch`] if a record's identity differs
///   from `identity`.
/// - [`RetentionRecordError::ReservedEpoch`],
///   [`RetentionRecordError::DuplicateEpoch`],
///   [`RetentionRecordError::EpochNotAscending`] for a malformed sequence.
/// - [`RetentionRecordError::RecordNotFound`] if no record carries `epoch`.
pub fn build_proof(
    records: &[EpochRetentionRecord],
    identity: &str,
    epoch: u64,
) -> Result<ConsistencyProof, RetentionRecordError> {
    let levels = build_tree_levels(records, identity)?;
    let index = records
        .iter()
        .position(|record| record.epoch == epoch)
        .ok_or_else(|| RetentionRecordError::RecordNotFound {
            identity: identity.to_string(),
            epoch,
        })?;

    let leaf = levels[0][index];
    let mut running = leaf;
    let mut current_index = index;
    let mut path = Vec::new();
    let mut position_bits = Vec::new();
    for level in &levels[..levels.len() - 1] {
        let sibling = level[current_index ^ 1];
        let sibling_is_left = current_index & 1 == 1;
        path.push(sibling);
        position_bits.push(sibling_is_left);
        running = if sibling_is_left {
            node(RETENTION_NODE_DOMAIN, sibling, running)
        } else {
            node(RETENTION_NODE_DOMAIN, running, sibling)
        };
        current_index >>= 1;
    }
    let root = levels
        .last()
        .and_then(|level| level.first())
        .copied()
        .ok_or(RetentionRecordError::EmptyLedger)?;
    debug_assert_eq!(running, root);

    Ok(ConsistencyProof {
        epoch,
        root,
        leaf,
        path,
        position_bits,
        node_domain: RETENTION_NODE_DOMAIN.to_vec(),
    })
}

/// Verify a [`ConsistencyProof`] for `record` (RFC-0985 §C7.1.2).
///
/// The verifier refuses a proof whose `position_bits.len() != path.len()`
/// (rather than truncating), whose `node_domain` is not byte-equal to
/// [`RETENTION_NODE_DOMAIN`], whose epoch does not match the record's, whose
/// leaf does not equal the leaf recomputed from the record, and whose folded
/// result does not equal `root`. An empty path is valid for a single-leaf tree
/// (TV-0985-2).
///
/// # Errors
/// One of [`RetentionRecordError::PositionBitsLengthMismatch`],
/// [`RetentionRecordError::NodeDomainMismatch`],
/// [`RetentionRecordError::ReservedEpoch`],
/// [`RetentionRecordError::ProofEpochMismatch`],
/// [`RetentionRecordError::ProofLeafMismatch`],
/// [`RetentionRecordError::ProofRootMismatch`].
pub fn verify_consistency_proof(
    record: &EpochRetentionRecord,
    proof: &ConsistencyProof,
) -> Result<(), RetentionRecordError> {
    if proof.position_bits.len() != proof.path.len() {
        return Err(RetentionRecordError::PositionBitsLengthMismatch {
            path_len: proof.path.len(),
            bits_len: proof.position_bits.len(),
        });
    }
    if proof.node_domain.as_slice() != RETENTION_NODE_DOMAIN {
        return Err(RetentionRecordError::NodeDomainMismatch);
    }
    if record.epoch == octo_time::epoch::RESERVED_EPOCH {
        return Err(RetentionRecordError::ReservedEpoch {
            epoch: record.epoch,
        });
    }
    if record.epoch != proof.epoch {
        return Err(RetentionRecordError::ProofEpochMismatch {
            proof_epoch: proof.epoch,
            record_epoch: record.epoch,
        });
    }
    let leaf = record_leaf(record);
    if leaf != proof.leaf {
        return Err(RetentionRecordError::ProofLeafMismatch);
    }
    let mut running = leaf;
    for (sibling, sibling_is_left) in proof.path.iter().zip(proof.position_bits.iter()) {
        running = if *sibling_is_left {
            node(RETENTION_NODE_DOMAIN, *sibling, running)
        } else {
            node(RETENTION_NODE_DOMAIN, running, *sibling)
        };
    }
    if running != proof.root {
        return Err(RetentionRecordError::ProofRootMismatch);
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// Anchor verification (RFC-0985 §C7.1.1)
// -----------------------------------------------------------------------------

/// Verify a [`RetentionAnchor`]'s witness signature against the caller-supplied
/// witness public key and algorithm (RFC-0985 §C7.1.1; RFC-0008 class A).
///
/// # Errors
/// [`RetentionRecordError::WitnessSignatureInvalid`] when the signature does
/// not verify over `RETENTION_ANCHOR_DOMAIN ‖ dcs(anchor five fields)`.
pub fn verify_retention_anchor(
    anchor: &RetentionAnchor,
    witness_public_key: &[u8],
    algorithm: &dyn SignatureAlgorithm,
) -> Result<(), RetentionRecordError> {
    let preimage = anchor_signature_preimage(anchor);
    algorithm
        .verify(witness_public_key, &preimage, &anchor.witness_signature)
        .map_err(|_| RetentionRecordError::WitnessSignatureInvalid)
}

fn inclusion_index(proof: &ConsistencyProof) -> Result<u64, RetentionRecordError> {
    let mut index: u64 = 0;
    for (bit_index, bit) in proof.position_bits.iter().enumerate() {
        if *bit {
            let shift =
                u32::try_from(bit_index).map_err(|_| RetentionRecordError::ProofIndexOverflow)?;
            let contribution = 1u64
                .checked_shl(shift)
                .ok_or(RetentionRecordError::ProofIndexOverflow)?;
            index = index
                .checked_add(contribution)
                .ok_or(RetentionRecordError::ProofIndexOverflow)?;
        }
    }
    Ok(index)
}

/// Verify a presented ledger against a [`RetentionAnchor`] (RFC-0985
/// §C7.1.1).
///
/// The witness signature is verified first, before any ledger check. Then the
/// presented records' signatures, identity (equal to the anchor's), ascending
/// order and links are checked, followed by the RFC's three anchor rules:
///
/// - refuse unless the presented head's [`record_link`] equals
///   `head_record_hash` and its `epoch` equals `head_epoch`;
/// - refuse a presented record whose `previous` names an absent predecessor,
///   unless that record is the earliest presented one and `inclusion_proof`
///   is a [`ConsistencyProof`] showing it included in the anchor's `root` at
///   its original index;
/// - refuse a presented ledger holding fewer records than `record_count` when
///   no inclusion proof is supplied.
///
/// Truncation removes records from the newest end and changes the head, so it
/// fails `head_epoch`/`head_record_hash`. A policy prune removes from the
/// oldest end and leaves the head intact, so an inclusion proof against the
/// anchor root still verifies.
///
/// `inclusion_proof`, when supplied, must prove the earliest presented record
/// and its root must equal the anchor's root.
///
/// # Errors
/// [`RetentionRecordError::WitnessSignatureInvalid`] when the witness
/// signature fails; the record-sequence errors from
/// [`verify_retention_ledger`]; [`RetentionRecordError::EmptyLedger`];
/// [`RetentionRecordError::AnchorHeadEpochMismatch`],
/// [`RetentionRecordError::AnchorHeadHashMismatch`],
/// [`RetentionRecordError::AnchorRootMismatch`],
/// [`RetentionRecordError::MissingPredecessor`],
/// [`RetentionRecordError::LedgerShorterThanRecordCount`],
/// [`RetentionRecordError::LedgerExceedsRecordCount`]; and the proof errors of
/// [`verify_consistency_proof`].
#[allow(clippy::too_many_arguments)]
pub fn verify_presented_ledger(
    anchor: &RetentionAnchor,
    presented: &[SignedEpochRecord],
    inclusion_proof: Option<&ConsistencyProof>,
    root_public_key: &[u8],
    root_algorithm: &dyn SignatureAlgorithm,
    witness_public_key: &[u8],
    witness_algorithm: &dyn SignatureAlgorithm,
) -> Result<(), RetentionRecordError> {
    // Anchor signature first: before any ledger check.
    verify_retention_anchor(anchor, witness_public_key, witness_algorithm)?;

    if presented.is_empty() {
        return Err(RetentionRecordError::EmptyLedger);
    }

    // C7.2: record signatures before linkage.
    for signed in presented {
        verify_signed_epoch_record(signed, root_public_key, root_algorithm)?;
    }

    // Sequence: anchor identity, non-reserved, strictly ascending.
    let mut previous_epoch: Option<u64> = None;
    for signed in presented {
        let record = &signed.record;
        if record.epoch == octo_time::epoch::RESERVED_EPOCH {
            return Err(RetentionRecordError::ReservedEpoch {
                epoch: record.epoch,
            });
        }
        if record.identity != anchor.identity {
            return Err(RetentionRecordError::IdentityMismatch {
                expected: anchor.identity.clone(),
                found: record.identity.clone(),
            });
        }
        if let Some(prev) = previous_epoch {
            if record.epoch == prev {
                return Err(RetentionRecordError::DuplicateEpoch {
                    epoch: record.epoch,
                });
            }
            if record.epoch < prev {
                return Err(RetentionRecordError::EpochNotAscending {
                    previous: prev,
                    current: record.epoch,
                });
            }
        }
        previous_epoch = Some(record.epoch);
    }

    // Every presented record after the earliest must link to its present
    // predecessor; a gap or rewrite in the middle is always refused.
    for pair in presented.windows(2) {
        let previous = &pair[0].record;
        let current = &pair[1].record;
        let expected = record_link(previous);
        if current.previous != expected {
            return Err(RetentionRecordError::PreviousMismatch {
                epoch: current.epoch,
                expected,
                found: current.previous,
            });
        }
    }

    let earliest = &presented[0].record;

    // Rule (a): the presented head matches the anchor head.
    let head = &presented[presented.len() - 1].record;
    if head.epoch != anchor.head_epoch {
        return Err(RetentionRecordError::AnchorHeadEpochMismatch {
            anchor_epoch: anchor.head_epoch,
            head_epoch: head.epoch,
        });
    }
    if record_link(head) != anchor.head_record_hash {
        return Err(RetentionRecordError::AnchorHeadHashMismatch);
    }

    let presented_count = u64::try_from(presented.len()).unwrap_or(u64::MAX);
    if presented_count > anchor.record_count {
        return Err(RetentionRecordError::LedgerExceedsRecordCount {
            presented: presented_count,
            record_count: anchor.record_count,
        });
    }

    let earliest_has_genesis_link = earliest.previous == genesis_previous(&earliest.identity);

    // Rule (b): the earliest presented record may name an absent predecessor
    // only when an inclusion proof shows it is in the anchor's root.
    if !earliest_has_genesis_link && inclusion_proof.is_none() {
        return Err(RetentionRecordError::MissingPredecessor {
            epoch: earliest.epoch,
        });
    }

    if let Some(proof) = inclusion_proof {
        verify_consistency_proof(earliest, proof)?;
        if proof.root != anchor.root {
            return Err(RetentionRecordError::AnchorRootMismatch);
        }
        let index = inclusion_index(proof)?;
        if index >= anchor.record_count {
            return Err(RetentionRecordError::ProofIndexOutOfRange {
                record_count: anchor.record_count,
            });
        }
    }

    // Rule (c): fewer records than the full written prefix needs the inclusion
    // proof that establishes the presented prefix was pruned, not lost.
    if presented_count < anchor.record_count && inclusion_proof.is_none() {
        return Err(RetentionRecordError::LedgerShorterThanRecordCount {
            presented: presented_count,
            record_count: anchor.record_count,
        });
    }

    Ok(())
}

// -----------------------------------------------------------------------------
// Ledger storage contracts and anchor production
// (missions 0985-retention-ledger-storage, 0985-the-retention-anchor)
// -----------------------------------------------------------------------------

/// Verify a candidate signed record for append to an existing ledger
/// (RFC-0985 §C7.2, §C7.4).
///
/// The order is fixed: the root key's signature over the record first, then
/// the identity, the `RESERVED_EPOCH` refusal, the strictly-ascending epoch
/// rule (a new record's epoch must exceed every retained epoch) and the
/// `previous` link computed with [`expected_previous`] — the greatest retained
/// epoch strictly lower than the new one, or [`genesis_previous`] when none
/// exists. `ledger` may hold the full written prefix or the presented set; a
/// record whose epoch is already present is refused as
/// [`RetentionRecordError::DuplicateEpoch`] and a lower epoch as
/// [`RetentionRecordError::EpochNotAscending`].
///
/// # Errors
/// [`RetentionRecordError::SignatureInvalid`] first; then
/// [`RetentionRecordError::IdentityMismatch`],
/// [`RetentionRecordError::ReservedEpoch`],
/// [`RetentionRecordError::DuplicateEpoch`],
/// [`RetentionRecordError::EpochNotAscending`] and
/// [`RetentionRecordError::PreviousMismatch`].
pub fn verify_append_record(
    ledger: &[EpochRetentionRecord],
    signed: &SignedEpochRecord,
    identity: &str,
    root_public_key: &[u8],
    algorithm: &dyn SignatureAlgorithm,
) -> Result<(), RetentionRecordError> {
    verify_signed_epoch_record(signed, root_public_key, algorithm)?;
    let record = &signed.record;
    if record.identity != identity {
        return Err(RetentionRecordError::IdentityMismatch {
            expected: identity.to_string(),
            found: record.identity.clone(),
        });
    }
    if record.epoch == octo_time::epoch::RESERVED_EPOCH {
        return Err(RetentionRecordError::ReservedEpoch {
            epoch: record.epoch,
        });
    }
    for existing in ledger {
        if existing.identity != identity {
            return Err(RetentionRecordError::IdentityMismatch {
                expected: identity.to_string(),
                found: existing.identity.clone(),
            });
        }
        if record.epoch < existing.epoch {
            return Err(RetentionRecordError::EpochNotAscending {
                previous: existing.epoch,
                current: record.epoch,
            });
        }
    }
    let expected = expected_previous(ledger, identity, record.epoch)?;
    if record.previous != expected {
        return Err(RetentionRecordError::PreviousMismatch {
            epoch: record.epoch,
            expected,
            found: record.previous,
        });
    }
    Ok(())
}

/// Build the five-field part of a [`RetentionAnchor`] over the full written
/// prefix of an identity's ledger (RFC-0985 §C7.1.1), leaving
/// `witness_signature` empty.
///
/// The prefix is every record ever written for the identity in ascending
/// epoch order — including records a retention policy has since pruned from
/// the presented ledger. `root` and `record_count` are computed over this
/// prefix, so pruning never changes the anchor.
///
/// # Errors
/// [`RetentionRecordError::EmptyLedger`] when the prefix is empty; the
/// sequence refusals of [`retention_merkle_root`] otherwise.
pub fn unsigned_retention_anchor(
    identity: &str,
    prefix: &[EpochRetentionRecord],
) -> Result<RetentionAnchor, RetentionRecordError> {
    let head = prefix.last().ok_or(RetentionRecordError::EmptyLedger)?;
    let root = retention_merkle_root(prefix, identity)?;
    Ok(RetentionAnchor {
        identity: identity.to_string(),
        head_epoch: head.epoch,
        head_record_hash: record_link(head),
        record_count: u64::try_from(prefix.len()).unwrap_or(u64::MAX),
        root,
        witness_signature: Vec::new(),
    })
}

/// The witness authority that signs a [`RetentionAnchor`] (RFC-0985 §C7.1.1;
/// mission 0985-the-retention-anchor).
///
/// The witness is the chain's governance authority fixed at genesis — never
/// the ledger holder. Implementations sign [`anchor_signature_preimage`] with
/// the authority's root key; the public key is resolved from agreed state and
/// the signature is verified before an anchor is accepted.
pub trait AnchorWitness: Send + Sync {
    /// The witness identity's DID.
    fn witness_did(&self) -> &str;
    /// Sign `preimage` with the witness key.
    fn sign_anchor(&self, preimage: &[u8]) -> Vec<u8>;
}

/// A persisted [`RetentionAnchor`] and the epoch it was published at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedRetentionAnchor {
    /// The witness-signed anchor.
    pub anchor: RetentionAnchor,
    /// The chain epoch at which the anchor was published. An identity has at
    /// most one published anchor per epoch.
    pub published_at_epoch: u64,
}

/// Storage-neutral contract for an identity's persistent retention ledger
/// (RFC-0985 §C7; mission 0985-retention-ledger-storage).
///
/// A record is verified before it is persisted (see [`verify_append_record`]);
/// a refused record is not stored. Both the presented ledger and the full
/// written prefix are read back in ascending epoch order.
pub trait RetentionLedger: Send + Sync {
    /// Verify `signed` and append it to `canonical_hash`'s ledger.
    ///
    /// # Errors
    /// [`DidRegistryError::RetentionLedger`] carrying the
    /// [`RetentionRecordError`] refusal, [`DidRegistryError::HashMismatch`]
    /// when the root key does not name `canonical_hash`, or
    /// [`DidRegistryError::Storage`].
    fn append_signed_record(
        &self,
        canonical_hash: &[u8; 32],
        signed: &SignedEpochRecord,
        root_public_key: &[u8; 32],
        algorithm: &dyn SignatureAlgorithm,
    ) -> Result<(), DidRegistryError>;

    /// The presented ledger: records not pruned from the oldest end, ascending
    /// by epoch.
    ///
    /// # Errors
    /// [`DidRegistryError::Storage`] on a storage failure.
    fn signed_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError>;

    /// The full written prefix, including records a retention policy has since
    /// pruned, ascending by epoch.
    ///
    /// # Errors
    /// [`DidRegistryError::Storage`] on a storage failure.
    fn full_prefix_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError>;

    /// Mark every record with `epoch < cutoff` as pruned from the presented
    /// ledger. The records stay in the full written prefix, so an anchor over
    /// it never changes.
    ///
    /// # Errors
    /// [`DidRegistryError::Storage`] on a storage failure.
    fn prune_before(&self, canonical_hash: &[u8; 32], cutoff: u64) -> Result<(), DidRegistryError>;
}

/// Storage-neutral contract for published retention anchors (RFC-0985
/// §C7.1.1; mission 0985-the-retention-anchor).
pub trait RetentionAnchorStore: Send + Sync {
    /// Persist `anchor` as published at `published_at_epoch`. At most one
    /// anchor is stored per identity per publication epoch.
    ///
    /// # Errors
    /// [`DidRegistryError::RetentionLedger`] with
    /// [`RetentionRecordError::AnchorAlreadyPublishedAtEpoch`] when an anchor
    /// already exists for `canonical_hash` at `published_at_epoch`, or
    /// [`DidRegistryError::Storage`].
    fn publish_anchor(
        &self,
        canonical_hash: &[u8; 32],
        anchor: &RetentionAnchor,
        published_at_epoch: u64,
    ) -> Result<(), DidRegistryError>;

    /// The most recently published anchor for `canonical_hash`, by
    /// `published_at_epoch` descending.
    ///
    /// # Errors
    /// [`DidRegistryError::Storage`] on a storage failure.
    fn latest_anchor(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<PublishedRetentionAnchor>, DidRegistryError>;
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

    use crate::signature_algorithm::{AlgorithmId, SignatureAlgorithm, SignatureError, ZkSupport};

    use super::*;

    const TEST_ALG_NAME: &str = "retention-record-test-ed25519";

    struct TestEd25519;

    impl SignatureAlgorithm for TestEd25519 {
        fn id(&self) -> AlgorithmId {
            AlgorithmId::derive(TEST_ALG_NAME)
        }

        fn name(&self) -> &'static str {
            TEST_ALG_NAME
        }

        fn public_key_len(&self) -> usize {
            32
        }

        fn signature_len(&self) -> usize {
            64
        }

        fn zk_support(&self) -> ZkSupport {
            ZkSupport::None
        }

        fn verify(
            &self,
            public_key: &[u8],
            message: &[u8],
            signature: &[u8],
        ) -> Result<(), SignatureError> {
            if public_key.len() != 32 {
                return Err(SignatureError::BadKeyLength {
                    alg: TEST_ALG_NAME,
                    got: public_key.len(),
                    expected: 32,
                });
            }
            if signature.len() != 64 {
                return Err(SignatureError::BadSignatureLength {
                    alg: TEST_ALG_NAME,
                    got: signature.len(),
                    expected: 64,
                });
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(public_key);
            let verifying = VerifyingKey::from_bytes(&key)
                .map_err(|_| SignatureError::Invalid(TEST_ALG_NAME))?;
            let mut sig = [0u8; 64];
            sig.copy_from_slice(signature);
            verifying
                .verify_strict(message, &Signature::from_bytes(&sig))
                .map_err(|_| SignatureError::Invalid(TEST_ALG_NAME))
        }
    }

    fn signing_key(seed: u8) -> SigningKey {
        let mut bytes = [0u8; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = seed.wrapping_add(i as u8);
        }
        SigningKey::from_bytes(&bytes)
    }

    fn sign_record(record: EpochRetentionRecord, key: &SigningKey) -> SignedEpochRecord {
        let preimage = epoch_record_signature_preimage(&record);
        SignedEpochRecord {
            record,
            signature: key.sign(&preimage).to_bytes().to_vec(),
        }
    }

    fn identity() -> &'static str {
        "did:octo:zRetentionTestIdentity"
    }

    fn ledger_of(epochs: &[u64], key: &SigningKey) -> Vec<SignedEpochRecord> {
        let mut records: Vec<EpochRetentionRecord> = Vec::new();
        let mut signed = Vec::new();
        for epoch in epochs {
            let record = append_epoch_record(
                &records,
                identity(),
                *epoch,
                format!("fact-{epoch}").into_bytes(),
            )
            .expect("append");
            let signed_record = sign_record(record.clone(), key);
            records.push(record);
            signed.push(signed_record);
        }
        signed
    }

    fn anchor_for(records: &[EpochRetentionRecord], key: &SigningKey) -> RetentionAnchor {
        let head = records.last().expect("non-empty");
        let mut anchor = RetentionAnchor {
            identity: identity().to_string(),
            head_epoch: head.epoch,
            head_record_hash: record_link(head),
            record_count: u64::try_from(records.len()).unwrap(),
            root: retention_merkle_root(records, identity()).unwrap(),
            witness_signature: Vec::new(),
        };
        let preimage = anchor_signature_preimage(&anchor);
        anchor.witness_signature = key.sign(&preimage).to_bytes().to_vec();
        anchor
    }

    fn records_of(signed: &[SignedEpochRecord]) -> Vec<EpochRetentionRecord> {
        signed.iter().map(|s| s.record.clone()).collect()
    }

    #[test]
    fn domain_constants_have_rfc_lengths() {
        assert_eq!(RETENTION_LEAF_DOMAIN.len(), 28);
        assert_eq!(RETENTION_NODE_DOMAIN.len(), 28);
        assert_eq!(RETENTION_CHAIN_DOMAIN.len(), 29);
        assert_eq!(RETENTION_ANCHOR_DOMAIN.len(), 30);
        assert_eq!(RETENTION_LEAF_DOMAIN, b"cipherocto/retention-leaf/v1");
        assert_eq!(RETENTION_NODE_DOMAIN, b"cipherocto/retention-node/v1");
        assert_eq!(RETENTION_CHAIN_DOMAIN, b"cipherocto/retention-chain/v1");
        assert_eq!(RETENTION_ANCHOR_DOMAIN, b"cipherocto/retention-anchor/v1");
    }

    #[test]
    fn genesis_previous_is_pinned_construction() {
        let id = identity();
        let mut hasher = blake3::Hasher::new();
        hasher.update(RETENTION_CHAIN_DOMAIN);
        hasher.update(&(id.len() as u32).to_be_bytes());
        hasher.update(id.as_bytes());
        let expected = *hasher.finalize().as_bytes();
        assert_eq!(genesis_previous(id), expected);
        // The preimage is the field's own STRING encoding, not bare UTF-8.
        let mut bare = blake3::Hasher::new();
        bare.update(RETENTION_CHAIN_DOMAIN);
        bare.update(id.as_bytes());
        assert_ne!(genesis_previous(id), *bare.finalize().as_bytes());
    }

    #[test]
    fn record_encoding_field_layout_is_pinned() {
        let record = EpochRetentionRecord {
            identity: "did:octo:zabc".to_string(),
            epoch: 7,
            previous: [0x11; 32],
            body: vec![0xaa, 0xbb],
        };
        let mut expected = Vec::new();
        expected.extend_from_slice(&1u32.to_be_bytes());
        expected.extend_from_slice(&13u32.to_be_bytes());
        expected.extend_from_slice(b"did:octo:zabc");
        expected.extend_from_slice(&2u32.to_be_bytes());
        expected.extend_from_slice(&7u64.to_be_bytes());
        expected.extend_from_slice(&3u32.to_be_bytes());
        expected.extend_from_slice(&32u32.to_be_bytes());
        expected.extend_from_slice(&[0x11; 32]);
        expected.extend_from_slice(&4u32.to_be_bytes());
        expected.extend_from_slice(&2u32.to_be_bytes());
        expected.extend_from_slice(&[0xaa, 0xbb]);
        assert_eq!(encode_epoch_retention_record_dcs(&record), expected);
    }

    #[test]
    fn tv_0985_2_single_record_proof_has_empty_path_and_root_equals_leaf() {
        let key = signing_key(1);
        let signed = ledger_of(&[1], &key);
        let records = records_of(&signed);
        let proof = build_proof(&records, identity(), 1).unwrap();
        assert!(proof.path.is_empty());
        assert!(proof.position_bits.is_empty());
        assert_eq!(proof.root, proof.leaf);
        assert_eq!(proof.leaf, record_leaf(&records[0]));
        assert_eq!(proof.node_domain, RETENTION_NODE_DOMAIN);
        verify_consistency_proof(&records[0], &proof).unwrap();
    }

    #[test]
    fn multi_leaf_inclusion_verifies_for_every_leaf() {
        let key = signing_key(2);
        let signed = ledger_of(&[1, 4, 9], &key);
        let records = records_of(&signed);
        let root = retention_merkle_root(&records, identity()).unwrap();
        assert_eq!(build_proof(&records, identity(), 1).unwrap().path.len(), 2);
        for record in &records {
            let proof = build_proof(&records, identity(), record.epoch).unwrap();
            assert_eq!(proof.root, root);
            assert_eq!(proof.path.len(), 2);
            assert_eq!(proof.position_bits.len(), 2);
            verify_consistency_proof(record, &proof).unwrap();
        }
    }

    #[test]
    fn proof_rejects_tampering() {
        let key = signing_key(3);
        let signed = ledger_of(&[1, 2, 3], &key);
        let records = records_of(&signed);
        let proof = build_proof(&records, identity(), 2).unwrap();
        verify_consistency_proof(&records[1], &proof).unwrap();

        // Tampered leaf.
        let mut bad = proof.clone();
        bad.leaf[0] ^= 1;
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::ProofLeafMismatch)
        );

        // Tampered path.
        let mut bad = proof.clone();
        bad.path[0][0] ^= 1;
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::ProofRootMismatch)
        );

        // Tampered root.
        let mut bad = proof.clone();
        bad.root[0] ^= 1;
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::ProofRootMismatch)
        );

        // Tampered position bits.
        let mut bad = proof.clone();
        bad.position_bits[0] = !bad.position_bits[0];
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::ProofRootMismatch)
        );

        // Wrong node domain.
        let mut bad = proof.clone();
        bad.node_domain = b"cipherocto/other-node/v1".to_vec();
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::NodeDomainMismatch)
        );

        // Mismatched position_bits length is refused, not truncated.
        let mut bad = proof.clone();
        bad.position_bits.pop();
        assert_eq!(
            verify_consistency_proof(&records[1], &bad),
            Err(RetentionRecordError::PositionBitsLengthMismatch {
                path_len: bad.path.len(),
                bits_len: bad.position_bits.len(),
            })
        );

        // Wrong epoch.
        assert_eq!(
            verify_consistency_proof(&records[0], &proof),
            Err(RetentionRecordError::ProofEpochMismatch {
                proof_epoch: 2,
                record_epoch: 1,
            })
        );

        // Leaf recomputed from a changed record (identity/encoding mismatch).
        let mut changed = records[1].clone();
        changed.identity = "did:octo:zchanged".to_string();
        assert_eq!(
            verify_consistency_proof(&changed, &proof),
            Err(RetentionRecordError::ProofLeafMismatch)
        );
    }

    #[test]
    fn non_contiguous_epochs_link_to_greatest_lower_epoch() {
        let key = signing_key(4);
        let signed = ledger_of(&[2, 5, 9], &key);
        let records = records_of(&signed);
        assert_eq!(records[0].previous, genesis_previous(identity()));
        assert_eq!(records[1].previous, record_link(&records[0]));
        assert_ne!(
            records[1].previous,
            genesis_previous(identity()),
            "non-first record must not use genesis link"
        );
        assert_eq!(records[2].previous, record_link(&records[1]));
        verify_retention_ledger(
            &signed,
            &signing_key(4).verifying_key().to_bytes(),
            &TestEd25519,
        )
        .unwrap();
    }

    #[test]
    fn rewriting_an_earlier_record_breaks_the_next_previous() {
        let key = signing_key(5);
        let signed = ledger_of(&[1, 2, 3], &key);
        let public = key.verifying_key().to_bytes();
        verify_retention_ledger(&signed, &public, &TestEd25519).unwrap();

        let mut rewritten = signed.clone();
        rewritten[1].record.identity = "did:octo:zrewritten".to_string();
        // Re-sign the rewritten record so only the chain link is broken.
        let rewritten_record = rewritten[1].record.clone();
        rewritten[1] = sign_record(rewritten_record, &key);
        let err = verify_retention_ledger(&rewritten, &public, &TestEd25519).unwrap_err();
        assert!(matches!(err, RetentionRecordError::IdentityMismatch { .. }));

        // Rewrite preserving identity: change body and re-sign.
        let mut rewritten = signed.clone();
        rewritten[1].record.body = b"rewritten".to_vec();
        let rewritten_record = rewritten[1].record.clone();
        rewritten[1] = sign_record(rewritten_record, &key);
        let err = verify_retention_ledger(&rewritten, &public, &TestEd25519).unwrap_err();
        assert!(matches!(
            err,
            RetentionRecordError::PreviousMismatch { epoch: 3, .. }
        ));
    }

    #[test]
    fn signature_is_checked_before_linkage() {
        let key = signing_key(6);
        let public = key.verifying_key().to_bytes();

        // Valid linkage, invalid signature.
        let mut signed = ledger_of(&[1, 2], &key);
        signed[0].signature[0] ^= 1;
        assert_eq!(
            verify_retention_ledger(&signed, &public, &TestEd25519),
            Err(RetentionRecordError::SignatureInvalid { epoch: 1 })
        );

        // Invalid linkage AND invalid signature: signature is reported first.
        let mut signed = ledger_of(&[1], &key);
        signed[0].record.previous = [0xee; 32];
        signed[0].signature[0] ^= 1;
        assert_eq!(
            verify_retention_ledger(&signed, &public, &TestEd25519),
            Err(RetentionRecordError::SignatureInvalid { epoch: 1 })
        );
    }

    #[test]
    fn reserved_epoch_is_refused() {
        let mut record = append_epoch_record(&[], identity(), 1, Vec::new()).unwrap();
        record.epoch = 0;
        assert_eq!(
            expected_previous(&[], identity(), 0),
            Err(RetentionRecordError::ReservedEpoch { epoch: 0 })
        );
        let signed = sign_record(record, &signing_key(7));
        let public = signing_key(7).verifying_key().to_bytes();
        assert_eq!(
            verify_retention_ledger(&[signed], &public, &TestEd25519),
            Err(RetentionRecordError::ReservedEpoch { epoch: 0 })
        );
    }

    #[test]
    fn anchor_five_field_layout_and_signature_are_pinned() {
        let anchor = RetentionAnchor {
            identity: "did:octo:zabc".to_string(),
            head_epoch: 9,
            head_record_hash: [0x22; 32],
            record_count: 4,
            root: [0x33; 32],
            witness_signature: vec![0x44],
        };
        let mut expected = Vec::new();
        expected.extend_from_slice(&1u32.to_be_bytes());
        expected.extend_from_slice(&13u32.to_be_bytes());
        expected.extend_from_slice(b"did:octo:zabc");
        expected.extend_from_slice(&2u32.to_be_bytes());
        expected.extend_from_slice(&9u64.to_be_bytes());
        expected.extend_from_slice(&3u32.to_be_bytes());
        expected.extend_from_slice(&32u32.to_be_bytes());
        expected.extend_from_slice(&[0x22; 32]);
        expected.extend_from_slice(&4u32.to_be_bytes());
        expected.extend_from_slice(&4u64.to_be_bytes());
        expected.extend_from_slice(&5u32.to_be_bytes());
        expected.extend_from_slice(&32u32.to_be_bytes());
        expected.extend_from_slice(&[0x33; 32]);
        assert_eq!(encode_retention_anchor_dcs(&anchor), expected);
        assert_eq!(
            anchor_signature_preimage(&anchor),
            [RETENTION_ANCHOR_DOMAIN, expected.as_slice()].concat()
        );

        let key = signing_key(8);
        let public = key.verifying_key().to_bytes();
        let signed = ledger_of(&[1], &key);
        let good = anchor_for(&records_of(&signed), &key);
        verify_retention_anchor(&good, &public, &TestEd25519).unwrap();

        let mut bad = good.clone();
        bad.witness_signature[0] ^= 1;
        assert_eq!(
            verify_retention_anchor(&bad, &public, &TestEd25519),
            Err(RetentionRecordError::WitnessSignatureInvalid)
        );
    }

    #[test]
    fn anchor_refuses_head_mismatch_and_truncation() {
        let key = signing_key(9);
        let witness = signing_key(10);
        let signed = ledger_of(&[1, 2, 3], &key);
        let records = records_of(&signed);
        let anchor = anchor_for(&records, &witness);
        let root_public = key.verifying_key().to_bytes();
        let witness_public = witness.verifying_key().to_bytes();

        // Full ledger is accepted.
        verify_presented_ledger(
            &anchor,
            &signed,
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        )
        .unwrap();

        // Truncation removes from the newest end: head epoch differs.
        let truncated = &signed[..2];
        assert_eq!(
            verify_presented_ledger(
                &anchor,
                truncated,
                None,
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::AnchorHeadEpochMismatch {
                anchor_epoch: 3,
                head_epoch: 2,
            })
        );

        // Head hash mismatch.
        let mut wrong_hash = anchor.clone();
        wrong_hash.head_record_hash[0] ^= 1;
        let preimage = anchor_signature_preimage(&wrong_hash);
        wrong_hash.witness_signature = witness.sign(&preimage).to_bytes().to_vec();
        assert_eq!(
            verify_presented_ledger(
                &wrong_hash,
                &signed,
                None,
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::AnchorHeadHashMismatch)
        );

        // Bad witness signature is reported before any ledger check.
        let mut bad_witness = anchor.clone();
        bad_witness.head_epoch = 99;
        bad_witness.witness_signature[0] ^= 1;
        assert_eq!(
            verify_presented_ledger(
                &bad_witness,
                &signed,
                None,
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::WitnessSignatureInvalid)
        );
    }

    #[test]
    fn pruned_presented_ledger_needs_inclusion_proof_against_anchor_root() {
        let key = signing_key(11);
        let witness = signing_key(12);
        let signed = ledger_of(&[1, 2, 3], &key);
        let records = records_of(&signed);
        let anchor = anchor_for(&records, &witness);
        let root_public = key.verifying_key().to_bytes();
        let witness_public = witness.verifying_key().to_bytes();

        // Policy prune removes the oldest record; head stays intact.
        let pruned = &signed[1..];
        // Include the earliest presented record (epoch 2) at its original index.
        let proof = build_proof(&records, identity(), 2).unwrap();

        verify_presented_ledger(
            &anchor,
            pruned,
            Some(&proof),
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        )
        .unwrap();

        // Without the inclusion proof the pruned ledger is refused.
        assert_eq!(
            verify_presented_ledger(
                &anchor,
                pruned,
                None,
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::MissingPredecessor { epoch: 2 })
        );

        // A proof against a different root is refused.
        let mut wrong_root = proof.clone();
        wrong_root.root[0] ^= 1;
        assert!(matches!(
            verify_presented_ledger(
                &anchor,
                pruned,
                Some(&wrong_root),
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::ProofRootMismatch)
                | Err(RetentionRecordError::AnchorRootMismatch)
        ));
    }

    #[test]
    fn presented_ledger_shorter_than_record_count_is_refused_without_inclusion_proof() {
        let key = signing_key(13);
        let witness = signing_key(14);
        let signed = ledger_of(&[1, 2], &key);
        let records = records_of(&signed);
        let root_public = key.verifying_key().to_bytes();
        let witness_public = witness.verifying_key().to_bytes();

        // Anchor whose head is the earliest presented record (epoch 1) but whose
        // record_count claims a two-record full prefix. Rule (a) passes and
        // rule (b) passes (genesis link), leaving rule (c) to refuse.
        let mut anchor = RetentionAnchor {
            identity: identity().to_string(),
            head_epoch: records[0].epoch,
            head_record_hash: record_link(&records[0]),
            record_count: 2,
            root: retention_merkle_root(&records, identity()).unwrap(),
            witness_signature: Vec::new(),
        };
        let preimage = anchor_signature_preimage(&anchor);
        anchor.witness_signature = witness.sign(&preimage).to_bytes().to_vec();

        assert_eq!(
            verify_presented_ledger(
                &anchor,
                &signed[..1],
                None,
                &root_public,
                &TestEd25519,
                &witness_public,
                &TestEd25519,
            ),
            Err(RetentionRecordError::LedgerShorterThanRecordCount {
                presented: 1,
                record_count: 2,
            })
        );

        // The presence of a valid inclusion proof for the earliest record in
        // the anchor root satisfies the lower-bound rule.
        let proof = build_proof(&records, identity(), 1).unwrap();
        verify_presented_ledger(
            &anchor,
            &signed[..1],
            Some(&proof),
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        )
        .unwrap();
    }

    #[test]
    fn append_helpers_compute_previous_and_refuse_bad_input() {
        let empty: Vec<EpochRetentionRecord> = Vec::new();
        let first = append_epoch_record(&empty, identity(), 3, b"a".to_vec()).unwrap();
        assert_eq!(first.previous, genesis_previous(identity()));
        let ledger = vec![first.clone()];
        let second = append_epoch_record(&ledger, identity(), 10, b"b".to_vec()).unwrap();
        assert_eq!(second.previous, record_link(&first));
        assert_eq!(
            expected_previous(&ledger, identity(), 10),
            Ok(record_link(&first))
        );
        assert_eq!(
            expected_previous(&ledger, identity(), 3),
            Err(RetentionRecordError::DuplicateEpoch { epoch: 3 })
        );
        assert_eq!(
            expected_previous(&ledger, "did:octo:zother", 4),
            Err(RetentionRecordError::IdentityMismatch {
                expected: "did:octo:zother".to_string(),
                found: identity().to_string(),
            })
        );
    }

    #[test]
    fn algorithm_registry_can_supply_the_verifier() {
        // The caller-supplied trait object is the registry's value; a registry
        // populated with the same algorithm verifies the same record.
        let registry = crate::AlgorithmRegistry::new();
        registry
            .populate(vec![Arc::new(TestEd25519)])
            .expect("populate");
        let algorithm = registry.get(AlgorithmId::derive(TEST_ALG_NAME)).unwrap();
        let key = signing_key(15);
        let signed = ledger_of(&[1], &key);
        let public = key.verifying_key().to_bytes();
        verify_retention_ledger(&signed, &public, algorithm.as_ref()).unwrap();
    }
}
