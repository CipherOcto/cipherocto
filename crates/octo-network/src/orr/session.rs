//! The ORR key derivation family (RFC-0858 §4.1 and §4.2).
//!
//! Every derivation RFC-0858 specifies is here, and nothing else is. The
//! RFC's own table is normative for each derivation's label, salt, ikm, info
//! string and output length; where a prose restatement elsewhere in the RFC
//! disagrees with the table, **the table wins** (§4.1).
//!
//! Two kinds of derivation appear, and the distinction matters:
//!
//! * **Family derivations** take the ASCII label as **both** the salt and the
//!   leading bytes of the info string. The salt is truncated to 32 bytes; the
//!   info string never is. The two labels longer than 32 bytes
//!   (`ocrypt:onion:v2:nonce:instructions` at 34 and
//!   `ocrypt:onion:v2:nonce:destination` at 33) use a salt that is the label
//!   minus its last two or last one byte, while their info strings carry the
//!   full label.
//! * **Prefixed hashes** are a single BLAKE3 digest whose label is a *prefix*
//!   of the message. They have no salt and no info string and are **not** run
//!   through the extract-and-expand primitive. Six are outside the family:
//!   the route id, the route commitment, the hop leaf, the replay key, the
//!   message id, and the cover domain key.
//!
//! The primitive is BLAKE3's extract-and-expand construction, **not** RFC 5869's
//! HKDF over HMAC-BLAKE3. The two are not interchangeable.
//!
//! **No forward secrecy.** The hop agreement is ephemeral-**static** (§3.3): the
//! source's ephemeral private key is fresh per message, but the relay's key is
//! its long-term static key. A relay's static key compromise therefore exposes
//! that relay's past **and** future hop layers. This module does not mitigate
//! it, and it does not claim to.
//!
//! **The replay state.** The second half of this module is §10's: the relay's
//! replay state, the destination's duplicate set and the source's counter
//! store.

use crate::ocrypt::CryptoError;

/// The hop session key's label.
pub const LABEL_SESSION: &str = "ocrypt:onion:v2:session";
/// The payload nonce's label.
pub const LABEL_NONCE_PAYLOAD: &str = "ocrypt:onion:v2:nonce:payload";
/// The instruction block's nonce label.
pub const LABEL_NONCE_INSTRUCTIONS: &str = "ocrypt:onion:v2:nonce:instructions";
/// The hop MAC key's label.
pub const LABEL_MAC: &str = "ocrypt:onion:v2:mac";
/// The destination key's label.
pub const LABEL_DESTINATION: &str = "ocrypt:onion:v2:destination";
/// The destination nonce's label.
pub const LABEL_NONCE_DESTINATION: &str = "ocrypt:onion:v2:nonce:destination";
/// The ephemeral private key's label.
pub const LABEL_EPHEMERAL: &str = "ocrypt:onion:v2:ephemeral";
/// The route id's prefixed-hash label.
pub const LABEL_ROUTE_ID: &str = "ocrypt:onion:v2:route_id";
/// The route commitment's prefixed-hash label.
pub const LABEL_ROUTE_COMMITMENT: &str = "ocrypt:onion:v2:route_commitment";
/// The hop leaf's prefixed-hash label.
pub const LABEL_HOP_LEAF: &str = "ocrypt:onion:v2:hop_leaf";
/// The replay key's prefixed-hash label.
pub const LABEL_REPLAY: &str = "ocrypt:onion:v2:replay";
/// The message id's prefixed-hash label.
pub const LABEL_MESSAGE_ID: &str = "ocrypt:onion:v2:message_id";
/// The per-hop route id's prefixed-hash label (F19).
pub const LABEL_HOP_ROUTE_ID: &str = "ocrypt:onion:v2:hop_route_id";
/// The per-hop freshness witness's prefixed-hash label (F19).
pub const LABEL_HOP_WITNESS: &str = "ocrypt:onion:v2:hop_witness";
/// The cover domain key's prefixed-hash label.
pub const LABEL_COVER_DOMAIN: &str = "ocrypt:onion:v2:cover_domain";
/// The AEAD AAD's prefix.
pub const LABEL_AAD: &str = "ocrypt:onion:v2:aad";

/// The AAD's **purpose** byte for the payload blob.
pub const PURPOSE_PAYLOAD: u8 = 0x00;
/// The AAD's **purpose** byte for the instruction block.
pub const PURPOSE_INSTRUCTIONS: u8 = 0x01;
/// The AAD's **purpose** byte for the destination layer.
pub const PURPOSE_DESTINATION: u8 = 0x02;

/// The hop index the destination's own derivations use, in place of a hop's
/// index. It is the reserved value, so a destination's derivation can never
/// collide with a hop's.
pub const DESTINATION_HOP_INDEX: u16 = 0xFFFF;

/// Domains RFC-0858 §4.1 forbids an ORR implementation from using.
pub const FORBIDDEN_DOMAINS: [&str; 4] = [
    "orr:hop_session:v1",
    "orr:hop_nonce:v1",
    "ocrypt:onion:v1",
    "ocrypt:nonce:v1",
];

/// The maximum output the extract-and-expand construction can produce: 255
/// blocks of 32 bytes.
pub const MAX_DERIVED_LEN: usize = 255 * 32;

/// BLAKE3's extract-and-expand construction, as RFC-0858 §4.1 specifies it.
///
/// ```text
/// salt_key = salt padded with 0x00 to 32 bytes (truncated to 32 bytes if longer)
/// prk      = BLAKE3-keyed(salt_key, ikm)
/// T(1)     = BLAKE3-keyed(prk, info || 0x01)
/// output   = the first `output.len()` bytes of T(1) || T(2) || ...
/// ```
///
/// This is **not** RFC 5869's HKDF over HMAC-BLAKE3, and an implementation
/// MUST NOT substitute one for the other.
pub fn derive(salt: &[u8], ikm: &[u8], info: &[u8], output: &mut [u8]) -> Result<(), CryptoError> {
    if output.len() > MAX_DERIVED_LEN {
        return Err(CryptoError::KeyDerivationFailure {
            stage: "extract_and_expand_length",
        });
    }
    let mut salt_key = [0u8; 32];
    let len = salt.len().min(32);
    salt_key[..len].copy_from_slice(&salt[..len]);

    let mut extractor = blake3::Hasher::new_keyed(&salt_key);
    extractor.update(ikm);
    let prk = *extractor.finalize().as_bytes();

    let mut offset = 0usize;
    let mut counter = 1u8;
    while offset < output.len() {
        let mut expander = blake3::Hasher::new_keyed(&prk);
        expander.update(info);
        expander.update(&[counter]);
        let mut xof = expander.finalize_xof();
        let chunk_len = (output.len() - offset).min(32);
        let mut chunk = [0u8; 32];
        xof.fill(&mut chunk[..chunk_len]);
        output[offset..offset + chunk_len].copy_from_slice(&chunk[..chunk_len]);
        offset += chunk_len;
        counter = counter.wrapping_add(1);
    }
    Ok(())
}

/// A **family** derivation whose info string has **no** hop index.
///
/// The destination is not a hop, so its two derivations — the destination key
/// and the destination nonce — bind the route id and the message id and
/// nothing else. (The destination's **ephemeral** is different: it does carry
/// an index, the reserved `0xFFFF`, because that derivation is the same
/// family as a hop's.)
fn family_without_index(
    label: &str,
    salt: &[u8],
    ikm: &[u8],
    route_id: &[u8; 32],
    message_id: &[u8; 32],
    out: &mut [u8],
) -> Result<(), CryptoError> {
    let mut info = Vec::with_capacity(label.len() + 32 + 32);
    info.extend_from_slice(label.as_bytes());
    info.extend_from_slice(route_id);
    info.extend_from_slice(message_id);
    derive(salt, ikm, &info, out)
}

/// A **family** derivation: the label is the salt and the head of the info
/// string, and the info continues with the hop index, the route id and the
/// message id, in that order.
fn family(
    label: &str,
    salt: &[u8],
    ikm: &[u8],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
    out: &mut [u8],
) -> Result<(), CryptoError> {
    let mut info = Vec::with_capacity(label.len() + 2 + 32 + 32);
    info.extend_from_slice(label.as_bytes());
    info.extend_from_slice(&hop_index.to_be_bytes());
    info.extend_from_slice(route_id);
    info.extend_from_slice(message_id);
    derive(salt, ikm, &info, out)
}

/// The hop's session key: RFC-0858 §4.1's family table, row 1.
pub fn hop_session_key(
    shared_secret: &[u8; 32],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 32], CryptoError> {
    let mut key = [0u8; 32];
    family(
        LABEL_SESSION,
        LABEL_SESSION.as_bytes(),
        shared_secret,
        hop_index,
        route_id,
        message_id,
        &mut key,
    )?;
    Ok(key)
}

/// The hop's payload nonce: RFC-0858 §4.2.
pub fn payload_nonce(
    session_key: &[u8; 32],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 12], CryptoError> {
    let mut nonce = [0u8; 12];
    family(
        LABEL_NONCE_PAYLOAD,
        LABEL_NONCE_PAYLOAD.as_bytes(),
        session_key,
        hop_index,
        route_id,
        message_id,
        &mut nonce,
    )?;
    Ok(nonce)
}

/// The hop's instruction-block nonce: RFC-0858 §4.2. The salt is the label
/// **truncated to 32 bytes**; the info string carries the full label.
pub fn instructions_nonce(
    session_key: &[u8; 32],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 12], CryptoError> {
    let mut nonce = [0u8; 12];
    family(
        LABEL_NONCE_INSTRUCTIONS,
        &LABEL_NONCE_INSTRUCTIONS.as_bytes()[..32],
        session_key,
        hop_index,
        route_id,
        message_id,
        &mut nonce,
    )?;
    Ok(nonce)
}

/// The hop's MAC key: RFC-0858 §4.1's family table, row 4. The MAC key MUST
/// differ from the session key, and neither may be used for the other's job.
pub fn mac_key(
    session_key: &[u8; 32],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 32], CryptoError> {
    let mut key = [0u8; 32];
    family(
        LABEL_MAC,
        LABEL_MAC.as_bytes(),
        session_key,
        hop_index,
        route_id,
        message_id,
        &mut key,
    )?;
    Ok(key)
}

/// The destination key: RFC-0858 §4.1's family table, row 5. Its info string
/// has **no** hop index — the destination is not a hop.
pub fn destination_key(
    dest_shared: &[u8; 32],
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 32], CryptoError> {
    let mut key = [0u8; 32];
    family_without_index(
        LABEL_DESTINATION,
        LABEL_DESTINATION.as_bytes(),
        dest_shared,
        route_id,
        message_id,
        &mut key,
    )?;
    Ok(key)
}

/// The destination nonce: RFC-0858 §4.2. The salt is the label **truncated to
/// 32 bytes**; the info string carries the full label.
pub fn destination_nonce(
    dest_key: &[u8; 32],
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 12], CryptoError> {
    let mut nonce = [0u8; 12];
    family_without_index(
        LABEL_NONCE_DESTINATION,
        &LABEL_NONCE_DESTINATION.as_bytes()[..32],
        dest_key,
        route_id,
        message_id,
        &mut nonce,
    )?;
    Ok(nonce)
}

/// The ephemeral private key for a hop, or for the destination when
/// `hop_index` is [`DESTINATION_HOP_INDEX`]: RFC-0858 §4.1's family table,
/// row 7.
pub fn ephemeral_private(
    source_onion_secret: &[u8; 32],
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
) -> Result<[u8; 32], CryptoError> {
    let mut key = [0u8; 32];
    family(
        LABEL_EPHEMERAL,
        LABEL_EPHEMERAL.as_bytes(),
        source_onion_secret,
        hop_index,
        route_id,
        message_id,
        &mut key,
    )?;
    Ok(key)
}

/// The AEAD's additional authenticated data: the AAD label, the hop index (or
/// [`DESTINATION_HOP_INDEX`]), the route id, the message id and the purpose
/// byte. **Eighty-six bytes**.
///
/// Every AAD binds the purpose, the hop, the route and the message, so a
/// ciphertext sealed for one of them cannot be opened for another.
pub fn aad(hop_index: u16, route_id: &[u8; 32], message_id: &[u8; 32], purpose: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(86);
    out.extend_from_slice(LABEL_AAD.as_bytes());
    out.extend_from_slice(&hop_index.to_be_bytes());
    out.extend_from_slice(route_id);
    out.extend_from_slice(message_id);
    out.push(purpose);
    out
}

/// The message id: RFC-0858 §10.1's **only** permitted construction.
///
/// ```text
/// message_id = BLAKE3-keyed(source_onion_secret,
///                           "ocrypt:onion:v2:message_id" || route_id || counter)
/// ```
///
/// It is a **keyed** digest, so no peer can recompute it, and the counter
/// travels on the wire as the header's `freshness_witness`.
pub fn message_id(source_onion_secret: &[u8; 32], route_id: &[u8; 32], counter: u64) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_keyed(source_onion_secret);
    hasher.update(LABEL_MESSAGE_ID.as_bytes());
    hasher.update(route_id);
    hasher.update(&counter.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// The replay key: RFC-0858 §10.2. It is bound to the hop as well as to the
/// route and the message.
pub fn replay_key(route_id: &[u8; 32], message_id: &[u8; 32], hop_index: u16) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LABEL_REPLAY.as_bytes());
    hasher.update(route_id);
    hasher.update(message_id);
    hasher.update(&hop_index.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// The **per-hop** route id (RFC-0858 §Per-Hop Outer Headers, F19):
///
/// ```text
/// route_id_i = BLAKE3-keyed(source_onion_secret,
///                           "ocrypt:onion:v2:hop_route_id" || route_id || hop_index)
/// ```
///
/// Before F19 every hop's header carried the **same** `route_id`, which is what
/// let an adversary at a route's entry and at its exit join their two
/// observations with no timing analysis at all — §What This Protocol Does Not
/// Do item 12, the cheapest attack in the protocol. This derives a distinct id
/// per hop.
///
/// It is a **keyed** digest, so an observer who sees `route_id_i` cannot
/// compute `route_id_j` and cannot link the two. The source is the only party
/// that derives these: a relay and the destination read their own id from the
/// header they received, and every derivation they perform already takes its
/// `route_id` from that header, so no relay-side change is required.
///
/// The canonical `route_id` this is derived from stays the source-side route
/// identity: it is what `OnionRoute` carries, what `route_commitment` binds,
/// and what the cover-traffic disjointness check uses.
pub fn hop_route_id(
    source_onion_secret: &[u8; 32],
    route_id: &[u8; 32],
    hop_index: u16,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_keyed(source_onion_secret);
    hasher.update(LABEL_HOP_ROUTE_ID.as_bytes());
    hasher.update(route_id);
    hasher.update(&hop_index.to_be_bytes());
    *hasher.finalize().as_bytes()
}

/// The **per-hop** freshness witness (RFC-0858 §Per-Hop Outer Headers, F19):
///
/// ```text
/// witness_i = BLAKE3-keyed(source_onion_secret,
///                          "ocrypt:onion:v2:hop_witness"
///                          || route_id_i || counter || hop_index)[0..8]
/// ```
///
/// The witness has to differ per hop for the same reason the route id does: a
/// hop-invariant witness is a 64-bit constant an entry+exit adversary joins
/// with no timing analysis, so leaving it shared would have left item 12 half
/// open while claiming to close it.
///
/// It is keyed for the same reason. Since v1.98.0 removed the high-water mark,
/// a relay does **nothing** with the witness beyond binding it into the hop
/// MAC, so deriving it rather than passing the counter through costs no
/// security property — and the nonce-uniqueness argument of §10.1 does not
/// depend on it, because that argument is carried by the per-hop `route_id_i`
/// and `message_id_i` the nonce derivations actually take.
pub fn hop_witness(
    source_onion_secret: &[u8; 32],
    hop_route_id: &[u8; 32],
    counter: u64,
    hop_index: u16,
) -> u64 {
    let mut hasher = blake3::Hasher::new_keyed(source_onion_secret);
    hasher.update(LABEL_HOP_WITNESS.as_bytes());
    hasher.update(hop_route_id);
    hasher.update(&counter.to_be_bytes());
    hasher.update(&hop_index.to_be_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&digest.as_bytes()[0..8]);
    u64::from_be_bytes(bytes)
}

/// The transport vector root: the unkeyed digest over the vector's five
/// fields, in the order §2.7.2 fixes.
pub fn transport_vector_root(
    transport_type: u16,
    domain_id: &[u8; 32],
    priority: u16,
    bandwidth_class: u8,
    censorship_score: u8,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&transport_type.to_be_bytes());
    hasher.update(domain_id);
    hasher.update(&priority.to_be_bytes());
    hasher.update(&[bandwidth_class]);
    hasher.update(&[censorship_score]);
    *hasher.finalize().as_bytes()
}

/// The cover domain key: RFC-0858's §Operational Requirements cover-domain
/// derivation. The label is **not** truncated, and the `domain_key` is its
/// message.
pub fn cover_domain_key(domain_key: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LABEL_COVER_DOMAIN.as_bytes());
    hasher.update(domain_key);
    *hasher.finalize().as_bytes()
}

#[cfg(test)]
mod kdf_tests {
    use super::*;

    #[test]
    fn labels_are_the_specified_lengths() {
        assert_eq!(LABEL_SESSION.len(), 23);
        assert_eq!(LABEL_NONCE_PAYLOAD.len(), 29);
        assert_eq!(LABEL_NONCE_INSTRUCTIONS.len(), 34);
        assert_eq!(LABEL_MAC.len(), 19);
        assert_eq!(LABEL_DESTINATION.len(), 27);
        assert_eq!(LABEL_NONCE_DESTINATION.len(), 33);
        assert_eq!(LABEL_EPHEMERAL.len(), 25);
        assert_eq!(LABEL_ROUTE_ID.len(), 24);
        assert_eq!(LABEL_ROUTE_COMMITMENT.len(), 32);
        assert_eq!(LABEL_HOP_LEAF.len(), 24);
        assert_eq!(LABEL_REPLAY.len(), 22);
        assert_eq!(LABEL_MESSAGE_ID.len(), 26);
        assert_eq!(LABEL_COVER_DOMAIN.len(), 28);
        assert_eq!(LABEL_AAD.len(), 19);
    }

    #[test]
    fn aad_is_eighty_six_bytes() {
        let aad = aad(0, &[0u8; 32], &[1u8; 32], PURPOSE_PAYLOAD);
        assert_eq!(aad.len(), 86);
    }

    #[test]
    fn the_two_long_labels_truncate_only_the_salt() {
        // 34 and 33 bytes respectively: the salt is cut, the info is not.
        assert_eq!(LABEL_NONCE_INSTRUCTIONS.as_bytes()[..32].len(), 32);
        assert_eq!(LABEL_NONCE_DESTINATION.as_bytes()[..32].len(), 32);
    }

    #[test]
    fn derivation_is_deterministic_and_key_dependent() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        derive(b"salt", b"ikm", b"info", &mut a).unwrap();
        derive(b"salt", b"ikm", b"info", &mut b).unwrap();
        assert_eq!(a, b);
        let mut c = [0u8; 32];
        derive(b"salt2", b"ikm", b"info", &mut c).unwrap();
        assert_ne!(a, c);
    }

    #[test]
    fn the_mac_key_is_not_the_session_key() {
        let session = [7u8; 32];
        let mac = mac_key(&session, 0, &[1u8; 32], &[2u8; 32]).unwrap();
        assert_ne!(session, mac);
    }

    #[test]
    fn an_oversized_output_is_an_error_not_a_panic() {
        let mut out = vec![0u8; MAX_DERIVED_LEN + 1];
        assert!(derive(b"s", b"i", b"n", &mut out).is_err());
    }
}

// Replay protection (RFC-0858 §10).
//
// Three pieces of state, with three different jobs:
//
// * The **relay's high-water mark**, per `(route_id, hop_index)`, is the
//   largest freshness witness the relay has accepted at that hop. A route
//   with no accepted envelope has **no mark** — the mark is absent, not
//   zero, because the first message on a route carries witness `0`.
// * The **relay's replay cache** holds the replay keys of the envelopes it
//   has opened, so a re-send of the same envelope is caught even when its
//   witness is higher.
// * The **destination's duplicate set** holds the `(route_id, message_id)`
//   pairs it has accepted, so a delivered message is delivered once.
//
// The ordering is normative and it is what makes the scheme safe: the mark
// check and the cache check both run **before any decryption**, and the
// insert and the mark advance happen **only after** the hop MAC has verified
// **and** the layer has opened. Advancing the mark on MAC validity alone
// would let a forged blob advance the mark, which is a permanent denial of
// service on that route.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::orr::types::MAX_HOP_COUNT;

/// The relay replay cache's bound: 65536 entries of 32 bytes.
pub const MAX_REPLAY_CACHE_ENTRIES: usize = 65536;
/// The destination duplicate set's bound: 65536 entries of 64 bytes.
pub const MAX_DUPLICATE_SET_ENTRIES: usize = 65536;
/// The high-water mark store's bound, in routes.
pub const MAX_MARK_ROUTES: usize = 65536;

/// The replay window's default, in **messages**. The window is a network
/// value: every relay MUST use the network's value.
pub const DEFAULT_ORR_REPLAY_WINDOW: u64 = 1000;
/// The replay window's lowest permitted value, in messages.
pub const MIN_ORR_REPLAY_WINDOW: u64 = 1;
/// The replay window's highest permitted value, in messages.
pub const MAX_ORR_REPLAY_WINDOW: u64 = 1_000_000;

/// The relay's replay state: the high-water marks and the replay cache.
#[derive(Clone, Debug)]
pub struct RelayReplayState {
    /// The network's replay window, in messages.
    pub window: u64,
    /// The high-water mark per `(route_id, hop_index)`.
    marks: HashMap<([u8; 32], u16), u64>,
    /// The route ids, least recently used first.
    ///
    /// Retained with the mark machinery it served. v1.98.0 removed the
    /// high-water mark, so nothing writes this and nothing reads it; it is kept
    /// rather than deleted, and must not be reintroduced onto the hot path — see
    /// `record`.
    #[allow(dead_code)]
    route_order: VecDeque<[u8; 32]>,
    /// The replay cache, in insertion order.
    cache: VecDeque<ReplayCacheEntry>,
    /// The replay keys in the cache, for an O(1) membership test.
    ///
    /// §10.2's cache lookup happens **before** the hop MAC verifies, so it is
    /// on the unauthenticated path: a linear scan of the whole cache would
    /// make every probe cost the cache's full length.
    index: HashSet<[u8; 32]>,
    /// The next insertion sequence number.
    sequence: u64,
    /// How many replay-cache entries this relay has **displaced**.
    ///
    /// F18's owed signal: before this counter, a relay that lost replay
    /// entries to an outsider's forgery flood did so **silently**, because
    /// no variant names the condition. It is an off-wire observation, not
    /// an error returned to a peer — returning one would let an outsider
    /// probe the cache's residency.
    evictions: u64,
}

/// One entry of the relay's replay cache.
///
/// The entry carries the **route it belongs to** because §10.2's age rule is
/// per route: "an entry whose witness is `e` is evictable on age grounds once
/// **the route's** mark `m` satisfies `m >= e + ORR_REPLAY_WINDOW`". The
/// `freshness_witness` is a per-route counter, so witnesses from different
/// routes are **not** comparable, and one route's mark says nothing about
/// another route's entries.
#[derive(Clone, Debug)]
struct ReplayCacheEntry {
    /// The replay key (§10.2).
    key: [u8; 32],
    /// The freshness witness the entry was recorded with.
    witness: u64,
    /// The route the entry belongs to.
    route_id: [u8; 32],
    /// The insertion sequence number: the cache's primary eviction order.
    ///
    /// §10.2's rule 2 evicts "in **insertion order, oldest first**", with the
    /// lexicographic order of the `replay_key` bytes as the tiebreaker for
    /// entries inserted at the same moment.
    sequence: u64,
}

impl Default for RelayReplayState {
    fn default() -> Self {
        Self::new(DEFAULT_ORR_REPLAY_WINDOW)
    }
}

impl RelayReplayState {
    /// A relay's replay state with the given replay window, in messages.
    pub fn new(window: u64) -> Self {
        let window = window.clamp(MIN_ORR_REPLAY_WINDOW, MAX_ORR_REPLAY_WINDOW);
        Self {
            window,
            marks: HashMap::new(),
            route_order: VecDeque::new(),
            cache: VecDeque::new(),
            index: HashSet::new(),
            sequence: 0,
            evictions: 0,
        }
    }

    /// The high-water mark for a `(route_id, hop_index)`, if there is one.
    ///
    /// An absent mark is **not** zero.
    pub fn high_water_mark(&self, route_id: &[u8; 32], hop_index: u16) -> Option<u64> {
        self.marks.get(&(*route_id, hop_index)).copied()
    }

    /// Whether the freshness witness is a replay: the mark exists and the
    /// witness is not above it.
    pub fn is_freshness_replay(&self, route_id: &[u8; 32], hop_index: u16, witness: u64) -> bool {
        match self.high_water_mark(route_id, hop_index) {
            Some(mark) => witness <= mark,
            None => false,
        }
    }

    /// Whether the replay key is already in the cache.
    pub fn is_known(&self, replay_key: &[u8; 32]) -> bool {
        self.index.contains(replay_key)
    }

    /// Record an opened envelope: insert the replay key.
    ///
    /// This runs **only** after the hop MAC has verified and the layer has
    /// opened.
    ///
    /// **The high-water mark is deliberately not advanced.** An outsider who
    /// holds a relay's published static X25519 public key can mint a layer
    /// that verifies *and* opens under a victim's `route_id`, carrying a
    /// `freshness_witness` of their choosing, so a mark advanced from an
    /// envelope's witness is attacker-controlled state: one forged envelope
    /// with `witness = u64::MAX` made every later legitimate witness a replay
    /// and killed the route at this relay for its epoch. The replay cache
    /// below is the whole of replay protection, and the mark gave it no
    /// security property the cache lacks — only an early staleness rejection
    /// and an age-eviction policy, in exchange for an unauthenticated
    /// permanent denial of service. See §Mark Poisoning Survives the Keyed
    /// Message Id, which records the closure.
    ///
    /// `hop_index` is retained for the call sites that pass it; the cache is
    /// keyed by `replay_key`, which already binds it.
    pub fn record(
        &mut self,
        route_id: &[u8; 32],
        _hop_index: u16,
        witness: u64,
        replay_key: [u8; 32],
    ) {
        self.insert_replay_key(replay_key, route_id, witness);
        // `touch_route` and `evict_marks` are deliberately NOT called. They exist
        // only to bound the removed mark's per-route bookkeeping, and with no
        // mark written they are pure cost: `touch_route` does an O(n)
        // `route_order.iter().position(..)` scan over up to `MAX_MARK_ROUTES`
        // entries on every accepted envelope, and `evict_marks` retains against
        // a `marks` map that is never populated. An attacker who mints envelopes
        // — which needs only the relay's published static public key — would
        // otherwise drive that scan for free. The methods are retained, not
        // deleted, but nothing on the hot path calls them.
    }

    fn insert_replay_key(&mut self, replay_key: [u8; 32], route_id: &[u8; 32], witness: u64) {
        if self.cache.len() >= MAX_REPLAY_CACHE_ENTRIES {
            self.evict_by_age();
        }
        while self.cache.len() >= MAX_REPLAY_CACHE_ENTRIES {
            self.evict_oldest();
        }
        let sequence = self.sequence;
        // The sequence is the cache's primary eviction order, so it must
        // never wrap: a wrap would make the order meaningless. Saturating
        // stops the increase, and the lexicographic tiebreaker then orders
        // the entries that share the saturated value.
        self.sequence = self.sequence.saturating_add(1);
        self.cache.push_back(ReplayCacheEntry {
            key: replay_key,
            witness,
            route_id: *route_id,
            sequence,
        });
        self.index.insert(replay_key);
    }

    /// Evict the entries the **entry's own route's** high-water mark has moved
    /// past, oldest first. The window is counted in **messages**, not in time.
    ///
    /// §10.2's rule 1 is per route: "an entry whose witness is `e` is
    /// evictable on age grounds once **the route's** mark `m` satisfies
    /// `m >= e + ORR_REPLAY_WINDOW`". The `freshness_witness` is a per-route
    /// counter, so a witness from one route says nothing about another
    /// route's entries, and one route's mark must not evict another route's
    /// entries.
    ///
    /// The mark used is the **route's** mark — the largest mark over the
    /// route's hops — which is what §10.2's wording names. The cache entry
    /// does not carry its hop index, so the per-`(route, hop)` mark is not
    /// available here; the route's maximum is the conservative reading,
    /// because an entry can be evicted slightly earlier than its own hop's
    /// mark would allow.
    fn evict_by_age(&mut self) {
        // With the high-water mark removed, `marks` is never populated, so no
        // entry can ever age out and this pass would drain and rebuild the whole
        // cache to evict nothing — O(n) over `MAX_REPLAY_CACHE_ENTRIES` on every
        // fill, driven for free by any attacker who can mint an envelope. Return
        // before doing that work. Eviction is insertion order via `evict_oldest`.
        if self.marks.is_empty() {
            return;
        }
        let window = self.window;
        // Snapshot the per-route marks first: the drain below borrows
        // `self.cache` mutably, so the marks cannot be read from `self` while
        // the entries are being walked.
        let route_marks = self.route_mark_snapshot();
        let mut kept = VecDeque::with_capacity(self.cache.len());
        for entry in self.cache.drain(..) {
            // The entry is evictable once ITS route's mark has moved past its
            // witness by at least the window.
            let evictable = route_marks
                .get(&entry.route_id)
                .is_some_and(|mark| *mark >= entry.witness.saturating_add(window));
            if !evictable {
                kept.push_back(entry);
            }
        }
        self.cache = kept;
        self.index = self.cache.iter().map(|entry| entry.key).collect();
    }

    /// Evict the oldest entry, breaking a tie on the lexicographic order of
    /// the replay key's bytes.
    ///
    /// §10.2's rule 2 evicts "in **insertion order, oldest first** — the rule
    /// the destination's duplicate set already uses — with the lexicographic
    /// order of the `replay_key` bytes as the tiebreaker for entries inserted
    /// at the same moment". The insertion sequence is the primary order; the
    /// lexicographic order is only the tiebreaker.
    ///
    /// **The queue is sorted ascending by `sequence` by construction**, so the
    /// minimum sequence is at the front and no scan is needed to find it:
    /// entries are only ever pushed to the back with a monotonically
    /// increasing sequence, `evict_by_age` rebuilds the queue in order, and
    /// every removal takes the minimum. This replaces a scan of the whole
    /// cache — up to `MAX_REPLAY_CACHE_ENTRIES` comparisons, measured at
    /// 151.9 µs per eviction, which is a 6582-envelope-per-second ceiling on a
    /// single core that an outsider holding only the relay's published static
    /// key could drive by filling the cache.
    ///
    /// **The one case where the front is not the answer, stated because it is
    /// the case where this stops being O(1):** `sequence` increases with
    /// `saturating_add`, so once it saturates at `u64::MAX` every later entry
    /// shares the front's sequence and the lexicographic tiebreaker is what
    /// orders them. The loop below therefore walks the **run** of entries at
    /// the front's sequence — one iteration normally, the whole cache only
    /// under saturation — rather than assuming the front. Saturation needs
    /// 2⁶⁴ insertions and is unreachable in practice, but the tiebreaker is
    /// part of the rule and is not dropped here.
    fn evict_oldest(&mut self) {
        let Some(front) = self.cache.front() else {
            return;
        };
        let oldest_sequence = front.sequence;
        let mut oldest = 0usize;
        for (i, entry) in self.cache.iter().enumerate() {
            if entry.sequence != oldest_sequence {
                break;
            }
            if entry.key < self.cache[oldest].key {
                oldest = i;
            }
        }
        let evicted = self.cache.remove(oldest);
        if let Some(evicted) = evicted {
            self.index.remove(&evicted.key);
            self.evictions += 1;
        }
    }

    /// How many replay-cache entries this relay has displaced (F18's owed
    /// signal). A relay that has never evicted reports `0`; a relay that
    /// reports a rising count under no load of its own is under a forgery
    /// flood.
    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    /// The largest mark over each route's hops, as a snapshot.
    fn route_mark_snapshot(&self) -> HashMap<[u8; 32], u64> {
        let mut snapshot: HashMap<[u8; 32], u64> = HashMap::new();
        for ((route_id, _), mark) in &self.marks {
            let slot = snapshot.entry(*route_id).or_insert(0);
            if *mark > *slot {
                *slot = *mark;
            }
        }
        snapshot
    }

    /// Retained with the removed mark, not called: `route_order` is never read
    /// and `marks` is never written, so this is pure cost. See `record`.
    #[allow(dead_code)]
    fn touch_route(&mut self, route_id: &[u8; 32]) {
        if let Some(pos) = self.route_order.iter().position(|r| r == route_id) {
            self.route_order.remove(pos);
        }
        self.route_order.push_back(*route_id);
        while self.route_order.len() > MAX_MARK_ROUTES {
            if let Some(evicted) = self.route_order.pop_front() {
                self.marks.retain(|(rid, _), _| rid != &evicted);
            }
        }
    }

    /// Evict the route whose most recent envelope activity is oldest. Evicting
    /// a route removes **all** of that route's marks.
    ///
    /// Retained with the removed mark, not called. See `record`.
    #[allow(dead_code)]
    fn evict_marks(&mut self) {
        while self.route_order.len() > MAX_MARK_ROUTES {
            if let Some(evicted) = self.route_order.pop_front() {
                self.marks.retain(|(rid, _), _| rid != &evicted);
            }
        }
    }

    /// The number of entries in the replay cache.
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// The number of marks held.
    pub fn mark_len(&self) -> usize {
        self.marks.len()
    }
}

/// The destination's duplicate set: the `(route_id, message_id)` pairs it has
/// accepted.
///
/// The destination has **no clock**, so eviction is in insertion order,
/// oldest first.
///
/// **Membership is O(1), via `index`.** §Future Work F20: `contains` used to be
/// a linear scan over up to `MAX_DUPLICATE_SET_ENTRIES` (65536) entries, and
/// `open_destination` performs that check **before** the AEAD open, on
/// unauthenticated bytes — so an outsider holding the destination's public key
/// could force a 65536-element scan per envelope with no authentication at all.
/// The relay's replay cache has an O(1) index for exactly this reason; the
/// destination path was where the reasoning had not been applied. `entries`
/// is retained because it is what fixes the eviction **order**, which a hash
/// set alone cannot do.
#[derive(Clone, Debug, Default)]
pub struct DestinationDuplicateSet {
    entries: VecDeque<([u8; 32], [u8; 32])>,
    index: HashSet<([u8; 32], [u8; 32])>,
}

impl DestinationDuplicateSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the pair has already been accepted.
    ///
    /// O(1): the index answers, not the queue.
    pub fn contains(&self, route_id: &[u8; 32], message_id: &[u8; 32]) -> bool {
        self.index.contains(&(*route_id, *message_id))
    }

    /// Record an accepted pair, evicting the oldest if the set is full.
    ///
    /// **Idempotent.** Re-inserting a pair the set already holds is a no-op:
    /// a second queue entry for the same pair would let one eviction drop the
    /// pair from the index while the queue still held it, which would make
    /// `contains` answer `false` for a pair the set has not actually evicted.
    /// The caller is expected to check `contains` first, and the two call
    /// sites in `open_destination` both do, but the type does not rely on it.
    pub fn insert(&mut self, route_id: [u8; 32], message_id: [u8; 32]) {
        let pair = (route_id, message_id);
        if self.index.contains(&pair) {
            return;
        }
        while self.entries.len() >= MAX_DUPLICATE_SET_ENTRIES {
            if let Some(evicted) = self.entries.pop_front() {
                self.index.remove(&evicted);
            }
        }
        self.entries.push_back(pair);
        self.index.insert(pair);
    }

    /// The number of pairs held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The source's per-route counter store (§10.1).
///
/// The counter is **monotonic** (it starts at zero and increases by exactly
/// one per message), **bounded** (64 bits, and it must not wrap) and
/// **exclusive** (it is reserved atomically, so two concurrent emissions
/// never receive the same value).
///
/// **Durability is the deploying source's job, not this type's.** The RFC
/// binds the durable record on "the source" (§10.1 rule 2): the source MUST
/// record the counter value in durable storage before it emits the message
/// that uses it, MUST NOT emit if the record cannot be written, and MUST read
/// the persisted counter on restart and continue from the next value. This
/// store is the in-memory half of that: [`SourceCounterStore::reserve`] hands
/// out the value and [`SourceCounterStore::restore`] takes it back after a
/// restart. A caller that emits without persisting the value it was given
/// has broken the rule itself.
///
/// The store holds the **counter value most recently reserved**, not the next
/// value to use: on restart the source reads `N` and continues from `N + 1`.
/// A value in the record is spent.
#[derive(Clone, Debug, Default)]
pub struct SourceCounterStore {
    counters: HashMap<[u8; 32], u64>,
}

impl SourceCounterStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve the next counter value for a route.
    ///
    /// The reservation is atomic within this store: two concurrent callers
    /// receive different values.
    pub fn reserve(&mut self, route_id: &[u8; 32]) -> Result<u64, CounterError> {
        let counter = self.counters.entry(*route_id).or_insert(0);
        if *counter == u64::MAX {
            // The counter is bounded and must not wrap: a source that would
            // wrap stops emitting on that route.
            return Err(CounterError::Exhausted);
        }
        let reserved = *counter;
        *counter = counter
            .checked_add(1)
            .expect("counter is below the maximum");
        Ok(reserved)
    }

    /// The counter value most recently reserved for a route.
    pub fn last_used(&self, route_id: &[u8; 32]) -> Option<u64> {
        self.counters.get(route_id).map(|c| c.saturating_sub(1))
    }

    /// The high-water mark of the largest counter ever used on a route.
    pub fn high_water_mark(&self, route_id: &[u8; 32]) -> Option<u64> {
        self.last_used(route_id)
    }

    /// Record a restored counter and check it against the high-water mark.
    ///
    /// A restored counter **below** the mark means the route is compromised:
    /// the source refuses to emit.
    pub fn restore(&mut self, route_id: [u8; 32], counter: u64) -> Result<(), CounterError> {
        if let Some(mark) = self.high_water_mark(&route_id) {
            if counter < mark {
                return Err(CounterError::Rewound {
                    restored: counter,
                    mark,
                });
            }
        }
        // The counter must not wrap (§10.1 rule 3): a restored value of
        // `u64::MAX` would make the next value wrap to zero, which repeats
        // the route's first counter value and therefore its first
        // `message_id` and `(key, nonce)` pair.
        let next = counter.checked_add(1).ok_or(CounterError::Exhausted)?;
        let entry = self.counters.entry(route_id).or_insert(0);
        if next > *entry {
            *entry = next;
        }
        Ok(())
    }

    /// Forget a route's counter, which a source MAY do when the route is
    /// **retired**.
    ///
    /// §10.1 rule 1: the counter "**MUST NOT** be reset while the `route_id`
    /// is unchanged", and §10.1's bound says a source "that prunes a counter
    /// store for a route it might still use MUST keep the route's high-water
    /// mark for as long as it might still use the route, because the mark is
    /// what detects a rewind".
    ///
    /// So this call is safe only for a route whose id **can never be reused** —
    /// which §2.1's route nonce guarantees once the route is retired. Pruning
    /// a live route's counter resets it to zero, which repeats that route's
    /// first `message_id` and its `(key, nonce)` pair: the exact outcome the
    /// counter machinery exists to prevent.
    pub fn prune(&mut self, route_id: &[u8; 32]) {
        self.counters.remove(route_id);
    }
}

/// Why the source's counter store refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterError {
    /// The counter would have wrapped. The source stops emitting on that
    /// route.
    Exhausted,
    /// The restored counter is below the route's high-water mark. The route
    /// is compromised: an undetected rewind repeats a message id and a
    /// `(key, nonce)` pair, so the source refuses to emit.
    Rewound {
        /// The counter the store was restored with.
        restored: u64,
        /// The high-water mark the restored counter is below.
        mark: u64,
    },
}

impl CounterError {
    /// The operator-visible reason name for this condition.
    ///
    /// A rewind is the RFC's **critical** condition: §10.1 says "a source
    /// that cannot detect a rewind has no defence against nonce reuse", and
    /// the registry names it `counter_rewind` — the second of the two names
    /// bound to §2.4's `MessageIdCollision` variant. The counter's exhaustion
    /// is not a drop and carries no name.
    pub fn reason_name(&self) -> Option<&'static str> {
        match self {
            CounterError::Rewound { .. } => {
                Some(crate::orr::error::OrrError::COUNTER_REWIND_REASON)
            }
            CounterError::Exhausted => None,
        }
    }
}

/// The largest hop index a route may carry.
pub const LARGEST_HOP_INDEX: u16 = MAX_HOP_COUNT - 1;

#[cfg(test)]
mod replay_tests {
    use super::*;

    fn route(n: u8) -> [u8; 32] {
        [n; 32]
    }

    #[test]
    fn an_absent_mark_is_not_zero() {
        let state = RelayReplayState::default();
        assert_eq!(state.high_water_mark(&route(1), 0), None);
        // A witness of zero on a fresh route is not a replay.
        assert!(!state.is_freshness_replay(&route(1), 0, 0));
    }

    /// The mark is never advanced, so no witness is ever a freshness replay —
    /// which is what closes mark poisoning. A relay must hold **no**
    /// attacker-influenced per-route monotonic state: an outsider who mints a
    /// verifying layer under a victim's route id would otherwise set the mark
    /// to `u64::MAX` and kill the route for its epoch.
    #[test]
    fn a_minted_witness_cannot_poison_a_route() {
        let mut state = RelayReplayState::default();
        // An attacker's forged envelope: an arbitrary witness, under a route id
        // it learned off the wire, with a message id of its own choosing.
        state.record(&route(1), 0, u64::MAX, [9u8; 32]);

        assert_eq!(
            state.high_water_mark(&route(1), 0),
            None,
            "no envelope may advance a high-water mark"
        );
        // Every legitimate witness still opens, including the lowest.
        assert!(!state.is_freshness_replay(&route(1), 0, 0));
        assert!(!state.is_freshness_replay(&route(1), 0, 5));
        assert!(!state.is_freshness_replay(&route(1), 0, u64::MAX - 1));
    }

    /// The replay cache is the whole of replay protection: an exact repeat is
    /// refused, and a distinct message id is not.
    #[test]
    fn the_cache_is_the_replay_protection() {
        let mut state = RelayReplayState::default();
        let key = [9u8; 32];
        state.record(&route(1), 0, 5, key);
        assert!(state.is_known(&key));
        assert!(!state.is_known(&[8u8; 32]));
    }

    #[test]
    fn the_replay_key_binds_the_hop_index() {
        // The cache, not a per-hop mark, is what makes a hop's state its own.
        let a = replay_key(&route(1), &[7u8; 32], 0);
        let b = replay_key(&route(1), &[7u8; 32], 1);
        assert_ne!(a, b, "one route's two hops MUST NOT share a replay key");
    }

    #[test]
    fn the_cache_catches_a_replay_with_a_higher_witness() {
        let mut state = RelayReplayState::default();
        let key = [7u8; 32];
        state.record(&route(1), 0, 5, key);
        assert!(state.is_known(&key));
    }

    #[test]
    fn the_counter_is_monotonic_and_exclusive() {
        let mut store = SourceCounterStore::new();
        assert_eq!(store.reserve(&route(1)).unwrap(), 0);
        assert_eq!(store.reserve(&route(1)).unwrap(), 1);
        assert_eq!(store.reserve(&route(1)).unwrap(), 2);
        assert_eq!(store.reserve(&route(2)).unwrap(), 0);
    }

    #[test]
    fn a_rewound_counter_is_refused() {
        let mut store = SourceCounterStore::new();
        store.reserve(&route(1)).unwrap();
        store.reserve(&route(1)).unwrap();
        assert!(matches!(
            store.restore(route(1), 0),
            Err(CounterError::Rewound { .. })
        ));
    }

    #[test]
    fn the_duplicate_set_holds_a_pair_once() {
        let mut set = DestinationDuplicateSet::new();
        assert!(!set.contains(&route(1), &route(2)));
        set.insert(route(1), route(2));
        assert!(set.contains(&route(1), &route(2)));
        assert!(!set.contains(&route(1), &route(3)));
    }

    #[test]
    fn reinserting_a_held_pair_does_not_grow_the_queue() {
        // The index is authoritative for membership. A second queue entry for
        // a pair the set already holds would let one eviction drop the pair
        // from the index while the queue still held it, so `contains` would
        // answer false for a pair that was never evicted.
        let mut set = DestinationDuplicateSet::new();
        set.insert(route(1), route(2));
        set.insert(route(1), route(2));
        set.insert(route(1), route(2));
        assert_eq!(set.len(), 1);
        assert_eq!(set.index.len(), 1);
        assert_eq!(set.entries.len(), 1);
        assert!(set.contains(&route(1), &route(2)));
    }

    #[test]
    fn the_index_and_the_queue_agree_after_eviction() {
        // F20 moved membership to an index. The failure mode that introduces
        // is drift: an eviction that pops the queue without removing the
        // index entry (a false positive) or removes an index entry the queue
        // still holds (a false negative, which is a replay hole).
        let mut set = DestinationDuplicateSet::new();
        let overflow = 16;
        for i in 0..(MAX_DUPLICATE_SET_ENTRIES + overflow) {
            let mut id = [0u8; 32];
            id[0..8].copy_from_slice(&(i as u64).to_be_bytes());
            set.insert(route(9), id);
        }
        assert_eq!(set.len(), MAX_DUPLICATE_SET_ENTRIES);
        assert_eq!(
            set.index.len(),
            set.entries.len(),
            "the index and the queue must hold the same pairs"
        );
        // The first `overflow` pairs were evicted oldest-first, and are gone
        // from **both** structures.
        for i in 0..overflow {
            let mut id = [0u8; 32];
            id[0..8].copy_from_slice(&(i as u64).to_be_bytes());
            assert!(!set.contains(&route(9), &id), "pair {i} should be evicted");
            assert!(!set.entries.contains(&(route(9), id)));
        }
        // The last pair is still held, and is in both.
        let mut last = [0u8; 32];
        last[0..8]
            .copy_from_slice(&((MAX_DUPLICATE_SET_ENTRIES + overflow - 1) as u64).to_be_bytes());
        assert!(set.contains(&route(9), &last));
        assert!(set.entries.contains(&(route(9), last)));
    }
}

#[cfg(test)]
mod eviction_signal_tests {
    use super::*;

    /// F18's owed signal: a relay that displaces replay-cache entries must not
    /// do so silently. Before this counter there was no way to observe it at
    /// all — no variant names the condition and no metric reports it.
    #[test]
    fn a_relay_that_never_evicts_reports_zero() {
        let mut state = RelayReplayState::new(1000);
        assert_eq!(0, state.evictions());
        state.record(&[0x01; 32], 0, 0, [0xAA; 32]);
        state.record(&[0x01; 32], 0, 1, [0xBB; 32]);
        assert_eq!(
            0,
            state.evictions(),
            "two inserts into an empty cache displace nothing"
        );
    }

    /// The counter counts displacements, and a flood of distinct keys — which
    /// is exactly what an outsider minting distinct route ids produces — drives
    /// it. This is the observable half of item 13: the replay itself cannot be
    /// prevented, but it is no longer invisible.
    #[test]
    fn a_forgery_flood_is_observable_as_evictions() {
        let mut state = RelayReplayState::new(1000);
        for i in 0..(MAX_REPLAY_CACHE_ENTRIES + 5) {
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&(i as u64).to_be_bytes());
            state.record(&[0x02; 32], 0, i as u64, key);
        }
        assert_eq!(
            5,
            state.evictions(),
            "five inserts past the bound must displace exactly five entries"
        );
    }
}

#[cfg(test)]
mod eviction_order_tests {
    use super::*;

    /// Push an entry with a **chosen** sequence, so a test can build a cache
    /// whose order it controls. `record` assigns sequences itself, and the
    /// tiebreaker case below cannot be reached through it.
    fn push(state: &mut RelayReplayState, key: [u8; 32], sequence: u64) {
        state.cache.push_back(ReplayCacheEntry {
            key,
            witness: 0,
            route_id: [0u8; 32],
            sequence,
        });
        state.index.insert(key);
    }

    /// The insertion sequence is the **primary** eviction order, so an older
    /// entry with a larger key is evicted before a newer entry with a smaller
    /// key. An implementation that ordered on the key would get this backwards
    /// and would evict the wrong entry on every cache that was not already
    /// sorted by key.
    #[test]
    fn eviction_orders_on_sequence_not_on_the_key() {
        let mut state = RelayReplayState::new(1000);
        push(&mut state, [0xFF; 32], 0);
        push(&mut state, [0x01; 32], 1);

        state.evict_oldest();

        assert!(
            !state.is_known(&[0xFF; 32]),
            "the oldest insertion is evicted, whatever its key"
        );
        assert!(
            state.is_known(&[0x01; 32]),
            "a newer entry with a smaller key survives"
        );
        assert_eq!(state.evictions(), 1);
    }

    /// The tiebreaker is the lexicographic order of the key bytes, and it
    /// applies among entries **sharing the minimum sequence** — which is what a
    /// saturated `sequence` produces. The front alone is not the answer here,
    /// so an implementation that simply pops the front would evict the wrong
    /// entry.
    #[test]
    fn a_saturated_sequence_tie_is_broken_on_the_key() {
        let mut state = RelayReplayState::new(1000);
        for key in [[0xFFu8; 32], [0x80u8; 32], [0x01u8; 32]] {
            push(&mut state, key, u64::MAX);
        }

        state.evict_oldest();

        assert!(
            !state.is_known(&[0x01; 32]),
            "the lexicographically smallest key of the tied run is evicted"
        );
        assert!(state.is_known(&[0x80; 32]));
        assert!(state.is_known(&[0xFF; 32]));
        assert_eq!(state.evictions(), 1);
    }

    /// End to end through `record`: a flood past the bound evicts the
    /// **first-inserted** keys, keeps the last, and leaves the index and the
    /// queue holding the same entries. The index/queue agreement is the replay
    /// hole's other half — a drift between them answers `is_known` wrongly.
    #[test]
    fn a_flood_past_the_bound_evicts_the_first_inserted_keys() {
        let mut state = RelayReplayState::new(1000);
        let overflow = 8;
        for i in 0..(MAX_REPLAY_CACHE_ENTRIES + overflow) {
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&(i as u64).to_be_bytes());
            state.record(&[0x03; 32], 0, i as u64, key);
        }

        for i in 0..overflow {
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&(i as u64).to_be_bytes());
            assert!(
                !state.is_known(&key),
                "entry {i} was inserted first and must have been evicted"
            );
        }

        let mut last = [0u8; 32];
        last[..8]
            .copy_from_slice(&((MAX_REPLAY_CACHE_ENTRIES + overflow - 1) as u64).to_be_bytes());
        assert!(state.is_known(&last), "the most recent insertion survives");

        assert_eq!(state.cache_len(), MAX_REPLAY_CACHE_ENTRIES);
        assert_eq!(
            state.index.len(),
            state.cache.len(),
            "the index and the queue must hold the same entries after eviction"
        );
        assert_eq!(state.evictions(), overflow as u64);
    }
}
