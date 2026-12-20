//! The ORR's wire types and route types (RFC-0858 §2.1, §2.2, §2.6, §2.7).
//!
//! This module owns three things that are one thing: **the shapes the ORR
//! puts on the wire and the shapes it keeps locally**. The outer header
//! (§2.7.1), the hop record (§2.7.2), the next-hop instruction block
//! (§2.7.3) and the destination descriptor (§2.7.4) are the wire forms; the
//! route, the hop and the commitment are the source's local records.
//!
//! **Two of these are not the wire.** [`OnionRoute`] is the source's local
//! record (§2.1), and [`OnionHop`] is the in-memory hop type (§2.2): §2.2
//! says it **MUST NOT** be serialised field-by-field, because its field order
//! is not the wire order — §2.7.2 is the only place that order is defined.

use crate::orr::error::OrrError;

/// The protocol version this implementation speaks: major 1, minor 6.
///
/// `0x0106` is the version RFC-0858's §Per-Hop Outer Headers (F19) assigns.
/// F17 had specified the same number and was never implemented — no code, no
/// constants, no test — and the tree is pre-production, so the number is
/// reused rather than burned.
pub const PROTOCOL_VERSION: u16 = 0x0106;

/// The outer header's size in bytes.
pub const OUTER_HEADER_LEN: usize = 172;
/// The hop record's size in bytes.
pub const HOP_RECORD_LEN: usize = 354;
/// The next-hop instruction block's size in bytes.
pub const INSTRUCTION_BLOCK_LEN: usize = 96;
/// The destination descriptor's fixed part, before the payload.
pub const DESTINATION_DESCRIPTOR_FIXED_LEN: usize = 132;
/// The `encrypted_next_hop` field's size in bytes: the instruction
/// ciphertext, its tag, and sixteen zero padding bytes.
pub const ENCRYPTED_NEXT_HOP_LEN: usize = 128;
/// The zero padding at the end of the `encrypted_next_hop` field.
pub const ENCRYPTED_NEXT_HOP_PADDING: usize = 16;
/// The inclusion path's fixed size: three slots of thirty-two bytes.
pub const INCLUSION_PATH_LEN: usize = 96;
/// The number of inclusion-path slots on the wire.
pub const INCLUSION_PATH_SLOTS: usize = 3;
/// The minimum hop count a route may have.
pub const MIN_HOP_COUNT: u16 = 2;
/// The maximum hop count a route may have.
pub const MAX_HOP_COUNT: u16 = 8;
/// The protocol's maximum payload, in bytes.
pub const MAX_PAYLOAD: usize = 65536;
/// An AEAD authentication tag's size in bytes.
pub const AEAD_TAG_LEN: usize = 16;

/// The onion's fixed overhead, independent of hop count: the source's outer
/// header, the destination descriptor's fixed part, and the descriptor's tag.
///
/// `172 + 132 + 16 = 320`.
pub const ONION_FIXED_OVERHEAD: usize =
    OUTER_HEADER_LEN + DESTINATION_DESCRIPTOR_FIXED_LEN + AEAD_TAG_LEN;

/// The onion's per-hop overhead: the hop record, its blob's tag, and — since
/// F19 — the next hop's outer header travelling inside this hop's blob.
///
/// `354 + 16 + 172 = 542`. Pre-F19 this term was `354 + 16 = 370`.
///
/// This is the single source for the per-hop term. [`super::route::onion_overhead`]
/// derives the carrier-ceiling arithmetic from it, because the two were
/// previously written out separately and drifted: `max_envelope_len` below was
/// updated for F19 and the route-selection arithmetic was not.
pub const ONION_PER_HOP_OVERHEAD: usize = HOP_RECORD_LEN + AEAD_TAG_LEN + OUTER_HEADER_LEN;

/// The largest envelope a route of `hop_count` hops can have, in bytes.
///
/// §2.7.5's sizes, with the F19 amendment applied. Before F19 the bound was
/// `320 + 370 * hop_count + payload_length`:
///
/// - `320` = the 172-byte outer header + the 132-byte destination descriptor's
///   fixed part + its 16-byte AEAD tag ([`ONION_FIXED_OVERHEAD`]).
/// - `370` per hop = the 354-byte hop record + that hop's 16-byte blob tag.
///
/// Under F19 each relay hop's inner plaintext additionally carries the **next
/// hop's** 172-byte outer header, and the exit's carries the destination's —
/// `hop_count` more headers in total, since headers `1..hop_count-1` travel
/// inside blobs and the destination's travels in the exit's. So the per-hop
/// term becomes `370 + 172 = 542` ([`ONION_PER_HOP_OVERHEAD`]):
///
/// ```text
/// 320 + 542 * hop_count + payload_length
/// ```
///
/// At the maximum route of 8 hops and the maximum payload that is **70192**
/// bytes. (An earlier revision of this comment said 74304, which no
/// combination of these terms produces.)
///
/// This is the bound a peer applies to an envelope it receives, **before any
/// decryption**: §3.4 says "a relay MUST reject an envelope whose declared
/// or measured size exceeds the bounds above, or the carrier ceiling of the
/// transport it arrived on, before any decryption". It is the bound that
/// keeps a peer's work proportional to the protocol's own maximum rather than
/// to anything the peer controls.
pub const fn max_envelope_len(hop_count: u16) -> usize {
    ONION_FIXED_OVERHEAD + ONION_PER_HOP_OVERHEAD * hop_count as usize + MAX_PAYLOAD
}

/// The **per-hop** layered route root (RFC-0858 §Per-Hop Outer Headers, F19):
///
/// ```text
/// root_i = BLAKE3(root || hop_index_i)
/// ```
///
/// Before F19 the header carried the same Merkle root at every hop, so it was
/// a third hop-invariant field an entry+exit adversary could join. This is the
/// one field whose per-hop form needed a scheme change rather than a
/// re-derivation: §3.2 step 13 recomputes the root from the hop's own leaf and
/// inclusion path, and that recomputation yields the **canonical** root, so the
/// comparison has to become `per_hop_root(recomputed, hop_index)`.
///
/// The scheme change is why this is a distinct function and not an inline
/// hash: the relay calls it on the root it recomputed, the source calls it on
/// the root it built, and the two MUST agree byte for byte. `hop_index` is
/// big-endian, matching every other integer on the wire, and for the
/// destination it is [`crate::orr::session::DESTINATION_HOP_INDEX`].
pub fn per_hop_root(root: &[u8; 32], hop_index: u16) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(root);
    hasher.update(&hop_index.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// The outer header (RFC-0858 §2.7.1). Every field is cleartext.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OuterHeader {
    /// The route's identifier (§2.1).
    pub route_id: [u8; 32],
    /// This message's identifier (§10.1).
    pub message_id: [u8; 32],
    /// The Merkle root of the ordered hop leaves (§2.6).
    pub layered_route_root: [u8; 32],
    /// The onion protocol version. `0x0106` for this revision.
    pub protocol_version: u16,
    /// The number of relay hops in the route, 2 to 8.
    pub hop_count: u16,
    /// The destination layer's ephemeral public key (§3.1 step 1b).
    pub dest_ephemeral_public: [u8; 32],
    /// The source's per-route-instance nonce (§2.1). Binds the route id to
    /// this source. **It never travels:** `to_bytes` writes the wire slot as
    /// zero, because the field is hop-invariant cleartext that an entry+exit
    /// adversary joins with no timing analysis (§Future Work F19).
    pub route_nonce: [u8; 32],
    /// This message's per-route counter (§10.1).
    pub freshness_witness: u64,
}

impl OuterHeader {
    /// The header's serialised size.
    pub const LEN: usize = OUTER_HEADER_LEN;

    /// Serialise the header into its 172 bytes.
    ///
    /// **The `route_nonce` slot is always zero on the wire.** RFC-0858's
    /// §Future Work F19 records that `route_nonce` is hop-invariant cleartext
    /// re-emitted byte-for-byte by every relay, so it is one of the two fields
    /// that let an adversary at the entry and at the exit join their two
    /// observations with no timing analysis at all. No code path reads it and
    /// `hop_mac_preimage` does not cover it, so zeroing it needs **no wire
    /// change and no version byte**: this lands on `0x0105`.
    ///
    /// Zeroing here rather than at the construction site is deliberate: it is
    /// the single point every emitter passes through, so no future constructor
    /// can leak the nonce by forgetting. The struct field is retained — the
    /// source still needs it for the route id's preimage (§2.1) and for the
    /// cover-traffic disjointness check (§6.1) — it simply never travels.
    pub fn to_bytes(&self) -> [u8; OUTER_HEADER_LEN] {
        let mut out = [0u8; OUTER_HEADER_LEN];
        out[0..32].copy_from_slice(&self.route_id);
        out[32..64].copy_from_slice(&self.message_id);
        out[64..96].copy_from_slice(&self.layered_route_root);
        out[96..98].copy_from_slice(&self.protocol_version.to_be_bytes());
        out[98..100].copy_from_slice(&self.hop_count.to_be_bytes());
        out[100..132].copy_from_slice(&self.dest_ephemeral_public);
        // `out[132..164]` stays zero: see the doc comment above.
        out[164..172].copy_from_slice(&self.freshness_witness.to_be_bytes());
        out
    }

    /// Parse a header from the first 172 bytes of an envelope.
    ///
    /// This is a **cleartext** read and it validates nothing beyond the
    /// length: the version gate and the bounds checks are the relay's, and
    /// they run in the order §3.2 fixes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, OrrError> {
        if bytes.len() < OUTER_HEADER_LEN {
            return Err(OrrError::MalformedEnvelope {
                expected_min: OUTER_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        let mut route_id = [0u8; 32];
        route_id.copy_from_slice(&bytes[0..32]);
        let mut message_id = [0u8; 32];
        message_id.copy_from_slice(&bytes[32..64]);
        let mut layered_route_root = [0u8; 32];
        layered_route_root.copy_from_slice(&bytes[64..96]);
        let protocol_version = u16::from_be_bytes([bytes[96], bytes[97]]);
        let hop_count = u16::from_be_bytes([bytes[98], bytes[99]]);
        let mut dest_ephemeral_public = [0u8; 32];
        dest_ephemeral_public.copy_from_slice(&bytes[100..132]);
        let mut route_nonce = [0u8; 32];
        route_nonce.copy_from_slice(&bytes[132..164]);
        let mut witness = [0u8; 8];
        witness.copy_from_slice(&bytes[164..172]);
        Ok(Self {
            route_id,
            message_id,
            layered_route_root,
            protocol_version,
            hop_count,
            dest_ephemeral_public,
            route_nonce,
            freshness_witness: u64::from_be_bytes(witness),
        })
    }

    /// Read the protocol version from an envelope without parsing the rest.
    ///
    /// §3.2 step 2: a peer that does not implement the version MUST drop the
    /// envelope and MUST NOT parse the rest, so this is the **only** read a
    /// version gate may perform.
    pub fn peek_version(bytes: &[u8]) -> Result<u16, OrrError> {
        if bytes.len() < 100 {
            return Err(OrrError::MalformedEnvelope {
                expected_min: 100,
                actual: bytes.len(),
            });
        }
        Ok(u16::from_be_bytes([bytes[96], bytes[97]]))
    }
}

/// A hop's record (RFC-0858 §2.7.2). Cleartext, and addressed to one hop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HopRecord {
    /// This hop's index in the route.
    pub hop_index: u16,
    /// The gateway id of this hop.
    pub relay_gateway: [u8; 32],
    /// The root of this hop's transport vector (§2.7.2).
    pub transport_vector_root: [u8; 32],
    /// The source's ephemeral public key for this hop.
    pub ephemeral_public_key: [u8; 32],
    /// The Merkle inclusion path from this hop's leaf to the route root.
    pub inclusion_path: [[u8; 32]; INCLUSION_PATH_SLOTS],
    /// The encrypted next-hop instructions: the ciphertext, its tag, and
    /// sixteen zero padding bytes.
    pub encrypted_next_hop: [u8; ENCRYPTED_NEXT_HOP_LEN],
    /// This hop's MAC over its record and its payload blob.
    pub hop_mac: [u8; 32],
}

impl HopRecord {
    /// The record's serialised size.
    pub const LEN: usize = HOP_RECORD_LEN;

    /// Serialise the record into its 354 bytes.
    pub fn to_bytes(&self) -> [u8; HOP_RECORD_LEN] {
        let mut out = [0u8; HOP_RECORD_LEN];
        out[0..2].copy_from_slice(&self.hop_index.to_be_bytes());
        out[2..34].copy_from_slice(&self.relay_gateway);
        out[34..66].copy_from_slice(&self.transport_vector_root);
        out[66..98].copy_from_slice(&self.ephemeral_public_key);
        for (slot, path) in self.inclusion_path.iter().enumerate() {
            let start = 98 + slot * 32;
            out[start..start + 32].copy_from_slice(path);
        }
        out[194..322].copy_from_slice(&self.encrypted_next_hop);
        out[322..354].copy_from_slice(&self.hop_mac);
        out
    }

    /// Parse a record from its 354 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, OrrError> {
        if bytes.len() < HOP_RECORD_LEN {
            return Err(OrrError::MalformedEnvelope {
                expected_min: HOP_RECORD_LEN,
                actual: bytes.len(),
            });
        }
        let mut relay_gateway = [0u8; 32];
        relay_gateway.copy_from_slice(&bytes[2..34]);
        let mut transport_vector_root = [0u8; 32];
        transport_vector_root.copy_from_slice(&bytes[34..66]);
        let mut ephemeral_public_key = [0u8; 32];
        ephemeral_public_key.copy_from_slice(&bytes[66..98]);
        let mut inclusion_path = [[0u8; 32]; INCLUSION_PATH_SLOTS];
        for (slot, path) in inclusion_path.iter_mut().enumerate() {
            let start = 98 + slot * 32;
            path.copy_from_slice(&bytes[start..start + 32]);
        }
        let mut encrypted_next_hop = [0u8; ENCRYPTED_NEXT_HOP_LEN];
        encrypted_next_hop.copy_from_slice(&bytes[194..322]);
        let mut hop_mac = [0u8; 32];
        hop_mac.copy_from_slice(&bytes[322..354]);
        Ok(Self {
            hop_index: u16::from_be_bytes([bytes[0], bytes[1]]),
            relay_gateway,
            transport_vector_root,
            ephemeral_public_key,
            inclusion_path,
            encrypted_next_hop,
            hop_mac,
        })
    }
}

/// The next-hop instruction block (RFC-0858 §2.7.3). It is carried **inside**
/// the encrypted `encrypted_next_hop` field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextHopInstructions {
    /// The next hop's gateway id.
    pub next_gateway: [u8; 32],
    /// The transport type to use for the next hop.
    pub transport_type: u16,
    /// The broadcast domain for the next hop.
    pub domain_id: [u8; 32],
    /// The priority within the transport class.
    pub priority: u16,
    /// The bandwidth class, 0 to 255.
    pub bandwidth_class: u8,
    /// The censorship-resistance score, 0 to 255.
    pub censorship_score: u8,
}

impl NextHopInstructions {
    /// The block's serialised size.
    pub const LEN: usize = INSTRUCTION_BLOCK_LEN;

    /// Serialise the block into its 96 bytes, with the 26 reserved bytes
    /// zero.
    pub fn to_bytes(&self) -> [u8; INSTRUCTION_BLOCK_LEN] {
        let mut out = [0u8; INSTRUCTION_BLOCK_LEN];
        out[0..32].copy_from_slice(&self.next_gateway);
        out[32..34].copy_from_slice(&self.transport_type.to_be_bytes());
        out[34..66].copy_from_slice(&self.domain_id);
        out[66..68].copy_from_slice(&self.priority.to_be_bytes());
        out[68] = self.bandwidth_class;
        out[69] = self.censorship_score;
        // bytes 70..96 are the reserved field, and stay zero.
        out
    }

    /// Parse a block from its 96 bytes.
    ///
    /// The 26 reserved bytes MUST be zero, and a block whose reserved bytes
    /// are not is a protocol violation by the sender, not a cryptographic
    /// failure (§3.2 step 11).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, OrrError> {
        if bytes.len() < INSTRUCTION_BLOCK_LEN {
            return Err(OrrError::MalformedEnvelope {
                expected_min: INSTRUCTION_BLOCK_LEN,
                actual: bytes.len(),
            });
        }
        if bytes[70..96].iter().any(|b| *b != 0) {
            return Err(OrrError::InvalidInstructionBlock { hop_index: 0 });
        }
        let mut next_gateway = [0u8; 32];
        next_gateway.copy_from_slice(&bytes[0..32]);
        let mut domain_id = [0u8; 32];
        domain_id.copy_from_slice(&bytes[34..66]);
        Ok(Self {
            next_gateway,
            transport_type: u16::from_be_bytes([bytes[32], bytes[33]]),
            domain_id,
            priority: u16::from_be_bytes([bytes[66], bytes[67]]),
            bandwidth_class: bytes[68],
            censorship_score: bytes[69],
        })
    }
}

/// The destination descriptor (RFC-0858 §2.7.4). It is the plaintext the
/// destination layer seals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DestinationDescriptor {
    /// The route's identifier, which the destination checks against the
    /// header's.
    pub route_id: [u8; 32],
    /// The message's identifier, which the destination checks against the
    /// header's.
    pub message_id: [u8; 32],
    /// The destination layer's ephemeral public key.
    pub dest_ephemeral_public: [u8; 32],
    /// The route's Merkle root.
    pub layered_route_root: [u8; 32],
    /// The payload's length in bytes.
    pub payload_length: u32,
}

impl DestinationDescriptor {
    /// The descriptor's fixed part's size, before the payload.
    pub const FIXED_LEN: usize = DESTINATION_DESCRIPTOR_FIXED_LEN;

    /// Serialise the descriptor and its payload.
    pub fn to_bytes(&self, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::FIXED_LEN + payload.len());
        out.extend_from_slice(&self.route_id);
        out.extend_from_slice(&self.message_id);
        out.extend_from_slice(&self.dest_ephemeral_public);
        out.extend_from_slice(&self.layered_route_root);
        out.extend_from_slice(&self.payload_length.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    /// Parse a descriptor from the destination layer's plaintext.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, OrrError> {
        if bytes.len() < Self::FIXED_LEN {
            return Err(OrrError::DescriptorFailure { check: 4 });
        }
        let mut route_id = [0u8; 32];
        route_id.copy_from_slice(&bytes[0..32]);
        let mut message_id = [0u8; 32];
        message_id.copy_from_slice(&bytes[32..64]);
        let mut dest_ephemeral_public = [0u8; 32];
        dest_ephemeral_public.copy_from_slice(&bytes[64..96]);
        let mut layered_route_root = [0u8; 32];
        layered_route_root.copy_from_slice(&bytes[96..128]);
        let payload_length = u32::from_be_bytes([bytes[128], bytes[129], bytes[130], bytes[131]]);
        Ok(Self {
            route_id,
            message_id,
            dest_ephemeral_public,
            layered_route_root,
            payload_length,
        })
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn the_header_round_trips() {
        let header = OuterHeader {
            route_id: [1u8; 32],
            message_id: [2u8; 32],
            layered_route_root: [3u8; 32],
            protocol_version: PROTOCOL_VERSION,
            hop_count: 3,
            dest_ephemeral_public: [4u8; 32],
            route_nonce: [5u8; 32],
            freshness_witness: 7,
        };
        let bytes = header.to_bytes();
        assert_eq!(bytes.len(), 172);
        // Every field round-trips except `route_nonce`, which is zeroed on
        // the wire by construction.
        let parsed = OuterHeader::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.route_id, header.route_id);
        assert_eq!(parsed.message_id, header.message_id);
        assert_eq!(parsed.layered_route_root, header.layered_route_root);
        assert_eq!(parsed.protocol_version, header.protocol_version);
        assert_eq!(parsed.hop_count, header.hop_count);
        assert_eq!(parsed.dest_ephemeral_public, header.dest_ephemeral_public);
        assert_eq!(parsed.freshness_witness, header.freshness_witness);
        assert_eq!(parsed.route_nonce, [0u8; 32]);
    }

    #[test]
    fn the_wire_never_carries_the_route_nonce() {
        // §Future Work F19: `route_nonce` is hop-invariant cleartext that an
        // entry+exit adversary joins with no timing analysis, and no code path
        // reads it. Serialising a header that holds a real nonce MUST still
        // emit zeros, so no constructor can leak it.
        let header = OuterHeader {
            route_id: [1u8; 32],
            message_id: [2u8; 32],
            layered_route_root: [3u8; 32],
            protocol_version: PROTOCOL_VERSION,
            hop_count: 3,
            dest_ephemeral_public: [4u8; 32],
            route_nonce: [0xAB; 32],
            freshness_witness: 7,
        };
        let bytes = header.to_bytes();
        assert_eq!(
            bytes[132..164],
            [0u8; 32],
            "the route_nonce slot must be zero on the wire"
        );
        // And the neighbouring fields are untouched, so the zeroing is a
        // slot-level change and not an off-by-one.
        assert_eq!(bytes[100..132], [4u8; 32]);
        assert_eq!(bytes[164..172], 7u64.to_be_bytes());
    }

    #[test]
    fn the_version_is_read_without_parsing_the_rest() {
        let mut bytes = vec![0u8; 120];
        bytes[96..98].copy_from_slice(&PROTOCOL_VERSION.to_be_bytes());
        assert_eq!(OuterHeader::peek_version(&bytes).unwrap(), PROTOCOL_VERSION);
        // Fewer than 100 bytes is a malformed envelope, not a version.
        assert!(matches!(
            OuterHeader::peek_version(&bytes[..99]),
            Err(OrrError::MalformedEnvelope { .. })
        ));
    }

    #[test]
    fn the_record_round_trips() {
        let record = HopRecord {
            hop_index: 2,
            relay_gateway: [1u8; 32],
            transport_vector_root: [2u8; 32],
            ephemeral_public_key: [3u8; 32],
            inclusion_path: [[4u8; 32]; 3],
            encrypted_next_hop: [5u8; 128],
            hop_mac: [6u8; 32],
        };
        let bytes = record.to_bytes();
        assert_eq!(bytes.len(), 354);
        assert_eq!(HopRecord::from_bytes(&bytes).unwrap(), record);
    }

    #[test]
    fn the_instruction_block_round_trips_and_rejects_reserved_bytes() {
        let instructions = NextHopInstructions {
            next_gateway: [1u8; 32],
            transport_type: 3,
            domain_id: [2u8; 32],
            priority: 7,
            bandwidth_class: 2,
            censorship_score: 4,
        };
        let bytes = instructions.to_bytes();
        assert_eq!(bytes.len(), 96);
        assert_eq!(
            NextHopInstructions::from_bytes(&bytes).unwrap(),
            instructions
        );
        let mut bad = bytes;
        bad[95] = 1;
        assert!(matches!(
            NextHopInstructions::from_bytes(&bad),
            Err(OrrError::InvalidInstructionBlock { .. })
        ));
    }
}

use crate::orr::session::{self, LABEL_HOP_LEAF, LABEL_ROUTE_COMMITMENT, LABEL_ROUTE_ID};

/// One hop's leaf: `BLAKE3-256("ocrypt:onion:v2:hop_leaf" || relay_gateway ||
/// transport_vector_root)`.
pub fn hop_leaf(relay_gateway: &[u8; 32], transport_vector_root: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LABEL_HOP_LEAF.as_bytes());
    hasher.update(relay_gateway);
    hasher.update(transport_vector_root);
    *hasher.finalize().as_bytes()
}

/// The layered route root over the ordered leaves.
///
/// The odd-level rule applies at every level: a level holding an odd number
/// of nodes has its **last node duplicated** and continues.
pub fn layered_route_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    assert!(!leaves.is_empty(), "a route has at least one hop");
    let mut level: Vec<[u8; 32]> = leaves.to_vec();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i < level.len() {
            let left = level[i];
            let right = if i + 1 < level.len() {
                level[i + 1]
            } else {
                // The odd-level rule: the last node is duplicated.
                left
            };
            let mut hasher = blake3::Hasher::new();
            hasher.update(&left);
            hasher.update(&right);
            next.push(*hasher.finalize().as_bytes());
            i += 2;
        }
        level = next;
    }
    level[0]
}

/// The significant length of an inclusion path: `ceil(log2(hop_count))`.
///
/// Derived only from the public `hop_count`. The unused slots of the
/// three-slot field MUST be ignored by a verifier and MUST be zero on the
/// wire.
pub fn inclusion_path_length(hop_count: usize) -> usize {
    if hop_count <= 1 {
        return 0;
    }
    let mut len = 0usize;
    let mut n = hop_count;
    while n > 1 {
        n = n.div_ceil(2);
        len += 1;
    }
    len
}

/// The inclusion path of leaf `index`, bottom-up, in the three-slot field.
///
/// Slots beyond the path's significant length are zero.
pub fn inclusion_path(leaves: &[[u8; 32]], index: usize) -> [[u8; 32]; INCLUSION_PATH_SLOTS] {
    let mut path = [[0u8; 32]; INCLUSION_PATH_SLOTS];
    let mut level: Vec<[u8; 32]> = leaves.to_vec();
    let mut idx = index;
    let mut slot = 0usize;
    while level.len() > 1 && slot < INCLUSION_PATH_SLOTS {
        // The odd-level rule applies to the sibling lookup too.
        let mut padded = level.clone();
        if padded.len() % 2 == 1 {
            let last = *padded.last().expect("level is not empty");
            padded.push(last);
        }
        let sibling = padded[idx ^ 1];
        path[slot] = sibling;
        slot += 1;

        let mut next = Vec::with_capacity(padded.len().div_ceil(2));
        let mut i = 0;
        while i < padded.len() {
            let mut hasher = blake3::Hasher::new();
            hasher.update(&padded[i]);
            hasher.update(&padded[i + 1]);
            next.push(*hasher.finalize().as_bytes());
            i += 2;
        }
        level = next;
        idx >>= 1;
    }
    path
}

/// Recompute the route root from a leaf and its inclusion path.
///
/// This is the relay's check: the recomputed root MUST equal the
/// `layered_route_root` in the outer header.
///
/// `leaf_index` is the leaf's own index in the route. The direction of each
/// step is carried by that index's low bit, and no direction byte travels on
/// the wire.
pub fn recompute_root(
    leaf: &[u8; 32],
    path: &[[u8; 32]],
    path_length: usize,
    leaf_index: usize,
) -> [u8; 32] {
    let mut node = *leaf;
    let mut index = leaf_index;
    for sibling in path.iter().take(path_length) {
        let mut hasher = blake3::Hasher::new();
        if index.is_multiple_of(2) {
            hasher.update(&node);
            hasher.update(sibling);
        } else {
            hasher.update(sibling);
            hasher.update(&node);
        }
        node = *hasher.finalize().as_bytes();
        index >>= 1;
    }
    node
}

/// The route id (RFC-0858 §2.1).
///
/// ```text
/// route_id = BLAKE3-256(
///     "ocrypt:onion:v2:route_id" || mission_id || route_epoch || hop_count ||
///     entry_gateway || exit_gateway || construction_timestamp ||
///     layered_route_root || route_nonce)
/// ```
#[allow(clippy::too_many_arguments)]
pub fn route_id(
    mission_id: &[u8; 32],
    route_epoch: u64,
    hop_count: u16,
    entry_gateway: &[u8; 32],
    exit_gateway: &[u8; 32],
    construction_timestamp: u64,
    layered_route_root: &[u8; 32],
    route_nonce: &[u8; 32],
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LABEL_ROUTE_ID.as_bytes());
    hasher.update(mission_id);
    hasher.update(&route_epoch.to_be_bytes());
    hasher.update(&hop_count.to_be_bytes());
    hasher.update(entry_gateway);
    hasher.update(exit_gateway);
    hasher.update(&construction_timestamp.to_be_bytes());
    hasher.update(layered_route_root);
    hasher.update(route_nonce);
    *hasher.finalize().as_bytes()
}

/// The five diversity scores of one hop, each a `u64` in `0..=1_000_000`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiversityScores {
    /// Transport-type diversity.
    pub transport: u64,
    /// Geographic diversity.
    pub geo: u64,
    /// Trust-source diversity.
    pub trust: u64,
    /// Organizational diversity.
    pub org: u64,
    /// Temporal diversity.
    pub temporal: u64,
}

impl DiversityScores {
    /// The score's preimage: five `u64` big-endian values, in the order
    /// transport, geo, trust, org, temporal.
    pub fn preimage(&self) -> [u8; 40] {
        let mut out = [0u8; 40];
        out[0..8].copy_from_slice(&self.transport.to_be_bytes());
        out[8..16].copy_from_slice(&self.geo.to_be_bytes());
        out[16..24].copy_from_slice(&self.trust.to_be_bytes());
        out[24..32].copy_from_slice(&self.org.to_be_bytes());
        out[32..40].copy_from_slice(&self.temporal.to_be_bytes());
        out
    }
}

/// The route commitment (RFC-0858 §2.6).
///
/// ```text
/// relay_hash     = BLAKE3-256(hop_leaf[0] || ... || hop_leaf[n-1])
/// transport_hash = BLAKE3-256(tvr[0] || ... || tvr[n-1])
/// diversity_hash = BLAKE3-256(scores, in hop order)
/// commitment     = BLAKE3-256("ocrypt:onion:v2:route_commitment" ||
///                              relay_hash || transport_hash || diversity_hash ||
///                              layered_route_root || epoch)
/// ```
///
/// The commitment never travels on the wire in any revision.
pub fn route_commitment(
    leaves: &[[u8; 32]],
    transport_vector_roots: &[[u8; 32]],
    diversity_scores: &[DiversityScores],
    layered_route_root: &[u8; 32],
    epoch: u64,
) -> [u8; 32] {
    let mut relay_hasher = blake3::Hasher::new();
    for leaf in leaves {
        relay_hasher.update(leaf);
    }
    let relay_hash = relay_hasher.finalize();

    let mut transport_hasher = blake3::Hasher::new();
    for tvr in transport_vector_roots {
        transport_hasher.update(tvr);
    }
    let transport_hash = transport_hasher.finalize();

    let mut diversity_hasher = blake3::Hasher::new();
    for scores in diversity_scores {
        diversity_hasher.update(&scores.preimage());
    }
    let diversity_hash = diversity_hasher.finalize();

    let mut hasher = blake3::Hasher::new();
    hasher.update(LABEL_ROUTE_COMMITMENT.as_bytes());
    hasher.update(relay_hash.as_bytes());
    hasher.update(transport_hash.as_bytes());
    hasher.update(diversity_hash.as_bytes());
    hasher.update(layered_route_root);
    hasher.update(&epoch.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// The transport vector root of one hop (§2.7.2). It is **not** RFC-0856
/// §5.3's route-level root, which is a different object that happens to have
/// the same name.
pub fn transport_vector_root(
    transport_type: u16,
    domain_id: &[u8; 32],
    priority: u16,
    bandwidth_class: u8,
    censorship_score: u8,
) -> [u8; 32] {
    session::transport_vector_root(
        transport_type,
        domain_id,
        priority,
        bandwidth_class,
        censorship_score,
    )
}

#[cfg(test)]
mod merkle_tests {
    use super::*;

    fn leaf(n: u8) -> [u8; 32] {
        [n; 32]
    }

    #[test]
    fn the_root_of_one_leaf_is_the_leaf() {
        assert_eq!(layered_route_root(&[leaf(1)]), leaf(1));
    }

    #[test]
    fn the_odd_level_rule_duplicates_the_last_node() {
        // Three leaves: the third is duplicated, so the level has four nodes.
        let leaves = [leaf(1), leaf(2), leaf(3)];
        let root = layered_route_root(&leaves);
        let _padded = [leaf(1), leaf(2), leaf(3), leaf(3)];
        let mut expected = [0u8; 32];
        let mut hasher = blake3::Hasher::new();
        hasher.update(&leaf(1));
        hasher.update(&leaf(2));
        let l = *hasher.finalize().as_bytes();
        let mut hasher = blake3::Hasher::new();
        hasher.update(&leaf(3));
        hasher.update(&leaf(3));
        let r = *hasher.finalize().as_bytes();
        let mut hasher = blake3::Hasher::new();
        hasher.update(&l);
        hasher.update(&r);
        expected.copy_from_slice(hasher.finalize().as_bytes());
        assert_eq!(root, expected);
    }

    #[test]
    fn the_inclusion_path_recomputes_the_root() {
        for hop_count in 2..=8usize {
            let leaves: Vec<[u8; 32]> = (0..hop_count).map(|i| leaf(i as u8 + 1)).collect();
            let root = layered_route_root(&leaves);
            for (i, leaf) in leaves.iter().enumerate() {
                let path = inclusion_path(&leaves, i);
                let len = inclusion_path_length(hop_count);
                assert_eq!(recompute_root(leaf, &path, len, i), root);
            }
        }
    }

    #[test]
    fn the_path_length_is_ceil_log2_of_the_hop_count() {
        assert_eq!(inclusion_path_length(1), 0);
        assert_eq!(inclusion_path_length(2), 1);
        assert_eq!(inclusion_path_length(3), 2);
        assert_eq!(inclusion_path_length(4), 2);
        assert_eq!(inclusion_path_length(5), 3);
        assert_eq!(inclusion_path_length(8), 3);
    }

    #[test]
    fn unused_path_slots_are_zero() {
        let leaves = [leaf(1), leaf(2)];
        let path = inclusion_path(&leaves, 0);
        assert_eq!(path[1], [0u8; 32]);
        assert_eq!(path[2], [0u8; 32]);
    }
}

use serde::{Deserialize, Serialize};

use crate::orr::cover_traffic::CoverPolicy;

/// OnionRoute — top-level route descriptor (RFC-0858 §2.1)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct OnionRoute {
    /// Unique route identifier (BLAKE3-256 of route construction inputs)
    pub route_id: [u8; 32],
    /// Mission identifier (zero if not mission-scoped)
    pub mission_id: [u8; 32],
    /// Network epoch when route was constructed
    pub route_epoch: u64,
    /// Number of hops in the route
    pub hop_count: u16,
    /// Entry gateway identifier
    pub entry_gateway: [u8; 32],
    /// Exit gateway identifier
    pub exit_gateway: [u8; 32],
    /// Merkle root of layered route data
    pub layered_route_root: [u8; 32],
    /// Route construction timestamp (logical, not wall-clock)
    pub construction_timestamp: u64,
    /// Route flags — **RESERVED**, and **MUST** be zero in this revision.
    ///
    /// §2.1 excludes the field from the route id's preimage and from the
    /// wire. It carries no bit this RFC defines, so there is no bitmask
    /// constant to set.
    pub flags: u64,
    /// The source's per-route-instance nonce: 32 CSPRNG bytes, fresh per
    /// route instance and **never reused**. It is the last field of the
    /// route id's preimage (RFC-0858 §2.1), and it is what binds the route
    /// id to this source: two sources that choose the same route's hops and
    /// the same epoch still get different route ids.
    pub route_nonce: [u8; 32],
}

impl OnionRoute {
    /// Derive the route id from the construction inputs (RFC-0858 §2.1).
    ///
    /// The preimage is the RFC's: the label, the mission id, the epoch, the
    /// hop count, the entry and exit gateways, the construction timestamp,
    /// the layered route root and the route nonce.
    #[allow(clippy::too_many_arguments)]
    pub fn derive_route_id(
        mission_id: &[u8; 32],
        route_epoch: u64,
        hop_count: u16,
        entry_gateway: &[u8; 32],
        exit_gateway: &[u8; 32],
        construction_timestamp: u64,
        layered_route_root: &[u8; 32],
        route_nonce: &[u8; 32],
    ) -> [u8; 32] {
        crate::orr::types::route_id(
            mission_id,
            route_epoch,
            hop_count,
            entry_gateway,
            exit_gateway,
            construction_timestamp,
            layered_route_root,
            route_nonce,
        )
    }

    /// The layered route root over the ordered hop leaves (RFC-0858 §2.6).
    ///
    /// The root is a **Merkle** root with the odd-level rule, not a digest
    /// over the concatenation: a level holding an odd number of nodes
    /// duplicates its last node.
    pub fn compute_layered_route_root(hop_leaves: &[[u8; 32]]) -> [u8; 32] {
        crate::orr::types::layered_route_root(hop_leaves)
    }
}

/// OnionHop — a hop's record, as a logical view (RFC-0858 §2.2).
///
/// **This struct is not the wire format.** The wire form of a hop's record is
/// [`HopRecord`], and its field order is not this struct's:
/// the wire order is `hop_index`, `relay_gateway`, `transport_vector_root`,
/// `ephemeral_public_key`, `inclusion_path`, `encrypted_next_hop`, `hop_mac`
/// (RFC-0858 §2.7.2). An implementation MUST NOT serialise this struct
/// field-by-field.
///
/// The hop's payload blob is **not** a field of this struct: it is the layer
/// the relay peels, and it is covered by the hop MAC as it was received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnionHop {
    /// Hop index in the route (0 = entry, hop_count-1 = exit)
    pub hop_index: u16,
    /// Relay gateway identifier
    pub relay_gateway: [u8; 32],
    /// Merkle root of remaining route's transport vectors
    pub transport_vector_root: [u8; 32],
    /// Encrypted next-hop instructions (128 bytes = 96 ciphertext + 16 tag +
    /// 16 zero padding bytes)
    pub encrypted_next_hop: [u8; 128],
    /// Hop-level MAC for integrity (BLAKE3-keyed over the MAC preimage)
    pub hop_mac: [u8; 32],
    /// Ephemeral public key for this hop's key derivation (X25519)
    pub ephemeral_public_key: [u8; 32],
    /// The Merkle inclusion path from this hop's leaf to the route root:
    /// three slots of thirty-two bytes, zero-padded.
    pub inclusion_path: [[u8; 32]; 3],
}

/// TransportVector — transport selection for each hop (RFC-0858 §5.2)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct TransportVector {
    /// Transport type (per RFC-0850 platform types)
    pub transport_type: u16,
    /// Broadcast domain for this hop (BLAKE3-256 hash, 32 bytes).
    ///
    /// **Source-local and opaque** (§5.2.1): RFC-0851 publishes no per-hop
    /// `domain_id`, so no code path reads it from the directory. The source
    /// MUST hold it stable for the route's lifetime. The value itself travels
    /// encrypted in the next-hop instruction block (§2.7.3), where the hop
    /// checks it against the `transport_vector_root` in its own record.
    pub domain_id: [u8; 32],
    /// Priority within transport class
    pub priority: u16,
    /// Bandwidth class, 0 to 255 inclusive (RFC-0851 §6).
    ///
    /// A source that reads RFC-0851's `u16` advertisement MUST reject a
    /// value above 255 rather than truncating it (§5.2.1); see
    /// [`super::route::transport_vector_from_overlay_endpoint`].
    pub bandwidth_class: u8,
    /// Censorship resistance score (0-255).
    ///
    /// **Source-local and opaque** (§5.2.1): neither RFC-0851 nor RFC-0860
    /// publishes a censorship score, so no code path reads it from the
    /// directory. The source MUST hold it stable for the route's lifetime.
    /// The value itself travels encrypted in the next-hop instruction block
    /// (§2.7.3), where the hop checks it against the `transport_vector_root`
    /// in its own record.
    pub censorship_score: u8,
}

/// RouteCommitment — cryptographic commitment to route structure (RFC-0858 §2.6)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct RouteCommitment {
    /// BLAKE3-256 of relay sequence
    pub relay_hash: [u8; 32],
    /// BLAKE3-256 of transport vectors
    pub transport_hash: [u8; 32],
    /// BLAKE3-256 of diversity scores
    pub diversity_hash: [u8; 32],
    /// Merkle root over the ordered hop list (§2.6)
    pub layered_route_root: [u8; 32],
    /// Network epoch
    pub epoch: u64,
    /// Final commitment = BLAKE3-256("ocrypt:onion:v2:route_commitment" ||
    ///                                relay_hash || transport_hash || diversity_hash ||
    ///                                layered_route_root || epoch_be)
    pub commitment: [u8; 32],
}

impl RouteCommitment {
    /// Compute the route commitment deterministically (RFC-0858 §2.6).
    ///
    /// The preimage carries the label **and** the layered route root: without
    /// the root the commitment would not bind the ordered hop list, and two
    /// different routes would share a commitment.
    pub fn compute(
        relay_hash: [u8; 32],
        transport_hash: [u8; 32],
        diversity_hash: [u8; 32],
        layered_route_root: [u8; 32],
        epoch: u64,
    ) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(crate::orr::session::LABEL_ROUTE_COMMITMENT.as_bytes());
        hasher.update(&relay_hash);
        hasher.update(&transport_hash);
        hasher.update(&diversity_hash);
        hasher.update(&layered_route_root);
        hasher.update(&epoch.to_be_bytes());
        let commitment = *hasher.finalize().as_bytes();
        Self {
            relay_hash,
            transport_hash,
            diversity_hash,
            layered_route_root,
            epoch,
            commitment,
        }
    }
}

/// CoverEnvelope — cover traffic envelope (RFC-0858 §6.1)
///
/// §6.1 gives this struct three fields, and the cover envelope carries **no
/// cover-specific field** in this revision: a cover envelope is an ordinary
/// envelope on a **cover route**.
///
/// This struct is the source's **local assembly, not a wire form**: the wire
/// form of a cover envelope is §2.7's assembly, exactly as for a live
/// envelope, and the `Vec` fields here describe the **logical** nesting
/// rather than a layout any peer parses.
///
/// The struct carries **no** serde derive: a `Vec` of 354-byte arrays has
/// no serde representation, and §6.1 says the struct is a local assembly
/// rather than a wire form in the first place.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CoverEnvelope {
    /// The same structure as a live envelope's outer header and hop records
    /// (§2.7.1, §2.7.2), including the cover envelope's own route id and
    /// freshness witness.
    ///
    /// The bytes are [`OuterHeader::to_bytes`].
    pub outer_header: [u8; OUTER_HEADER_LEN],
    /// The same nested layer assembly as live traffic (§2.7.5): the record of
    /// each hop followed by the payload blob of the next hop, with the
    /// destination layer at the bottom.
    pub hop_records: Vec<[u8; HOP_RECORD_LEN]>,
    /// The nested payload blobs, innermost first (§2.7.5).
    pub payload_blobs: Vec<Vec<u8>>,
}

impl CoverEnvelope {
    /// Assemble a cover envelope from its typed parts.
    pub fn new(
        outer_header: &OuterHeader,
        hop_records: Vec<[u8; HOP_RECORD_LEN]>,
        payload_blobs: Vec<Vec<u8>>,
    ) -> Self {
        Self {
            outer_header: outer_header.to_bytes(),
            hop_records,
            payload_blobs,
        }
    }
}

/// OnionDomain — mission-scoped anonymity domain (RFC-0858 §7.1)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct OnionDomain {
    /// Mission identifier
    pub mission_id: [u8; 32],
    /// Domain key (used for domain-scoped route construction)
    pub domain_key: [u8; 32],
    /// Minimum relay trust score for domain participation
    pub min_trust_score: u32,
    /// Required transport diversity (minimum distinct transport types)
    pub min_transport_diversity: u8,
    /// Cover traffic policy
    pub cover_policy: CoverPolicy,
}

#[cfg(test)]
mod types_tests {
    use super::*;

    #[test]
    fn test_onion_route_derive_id_deterministic() {
        let id1 = OnionRoute::derive_route_id(
            &[1u8; 32], 100, 3, &[2u8; 32], &[3u8; 32], 500, &[4u8; 32], &[5u8; 32],
        );
        let id2 = OnionRoute::derive_route_id(
            &[1u8; 32], 100, 3, &[2u8; 32], &[3u8; 32], 500, &[4u8; 32], &[5u8; 32],
        );
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_onion_route_derive_id_different_inputs() {
        let id1 = OnionRoute::derive_route_id(
            &[1u8; 32], 100, 3, &[2u8; 32], &[3u8; 32], 500, &[4u8; 32], &[5u8; 32],
        );
        let id2 = OnionRoute::derive_route_id(
            &[1u8; 32], 100, 4, &[2u8; 32], &[3u8; 32], 500, &[4u8; 32], &[5u8; 32],
        );
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_layered_route_root_deterministic() {
        let hashes = vec![[0xAA; 32], [0xBB; 32], [0xCC; 32]];
        let root1 = OnionRoute::compute_layered_route_root(&hashes);
        let root2 = OnionRoute::compute_layered_route_root(&hashes);
        assert_eq!(root1, root2);
    }

    #[test]
    fn test_route_commitment_deterministic() {
        let c1 = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0xDD; 32], 100);
        let c2 = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0xDD; 32], 100);
        assert_eq!(c1.commitment, c2.commitment);
    }

    #[test]
    fn test_route_commitment_different_epoch() {
        let c1 = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0xDD; 32], 100);
        let c2 = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0xDD; 32], 200);
        assert_ne!(c1.commitment, c2.commitment);
    }

    #[test]
    fn test_transport_vector_equality() {
        let v1 = TransportVector {
            transport_type: 1,
            domain_id: [0xAA; 32],
            priority: 10,
            bandwidth_class: 5,
            censorship_score: 200,
        };
        let v2 = v1.clone();
        assert_eq!(v1, v2);
    }

    #[test]
    fn test_onion_domain_creation() {
        let domain = OnionDomain {
            mission_id: [0x01; 32],
            domain_key: [0x02; 32],
            min_trust_score: 500,
            min_transport_diversity: 3,
            cover_policy: CoverPolicy::Proportional { ratio: 2000 },
        };
        assert_eq!(domain.min_trust_score, 500);
        assert_eq!(domain.min_transport_diversity, 3);
    }

    #[test]
    fn test_cover_envelope_creation() {
        let header = OuterHeader {
            route_id: [0u8; 32],
            message_id: [0u8; 32],
            layered_route_root: [0u8; 32],
            protocol_version: PROTOCOL_VERSION,
            hop_count: 3,
            dest_ephemeral_public: [0u8; 32],
            route_nonce: [0u8; 32],
            freshness_witness: 7,
        };
        let cover = CoverEnvelope::new(
            &header,
            vec![[0u8; HOP_RECORD_LEN]; 3],
            vec![vec![0u8; 128]],
        );
        // §6.1's shape: the outer header's bytes, the hop records and the
        // payload blobs. The cover envelope carries no cover-specific field.
        assert_eq!(cover.outer_header, header.to_bytes());
        assert_eq!(cover.outer_header.len(), OUTER_HEADER_LEN);
        assert_eq!(cover.hop_records.len(), 3);
        assert_eq!(cover.payload_blobs.len(), 1);
        assert_eq!(cover.payload_blobs[0].len(), 128);
    }

    #[test]
    fn the_route_flags_are_reserved_and_zero() {
        // §2.5 reserves the field and requires it always zero in this
        // revision, so there is no bitmask constant to set.
        let route = OnionRoute {
            route_id: [0u8; 32],
            mission_id: [0u8; 32],
            route_epoch: 0,
            hop_count: 3,
            entry_gateway: [1u8; 32],
            exit_gateway: [2u8; 32],
            layered_route_root: [0u8; 32],
            construction_timestamp: 0,
            flags: 0,
            route_nonce: [0u8; 32],
        };
        assert_eq!(route.flags, 0);
    }
}
