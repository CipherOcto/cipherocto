//! Layered encryption: construction at the source and peeling at each relay
//! (RFC-0858 §3.1 and §3.2).
//!
//! The construction nests one layer per hop, from the inside out: the
//! **destination layer** is sealed first, then each hop's layer seals the one
//! below it, and the entry hop's layer is the outermost. The exit relay opens
//! its layer and forwards the **destination layer, still sealed**; the
//! destination alone opens it. **A relay never sees the payload**, and the
//! exit is not the destination.
//!
//! Every layer carries **three** AEAD operations with three distinct
//! `(key, nonce)` pairs and three distinct AAD purpose bytes:
//!
//! | What             | Key            | Purpose byte |
//! | ---------------- | -------------- | ------------ |
//! | payload blob     | session key    | `0x00`       |
//! | instruction block| session key    | `0x01`       |
//! | destination layer| destination key| `0x02`       |
//!
//! The AAD binds the purpose, the hop index, the route id and the message id,
//! so a ciphertext sealed for one of them cannot be opened for another.

use chacha20poly1305::aead::{self, Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::orr::error::OrrError;
use crate::orr::session;
use crate::orr::types::{
    self, DestinationDescriptor, DiversityScores, HopRecord, NextHopInstructions, OnionRoute,
    OuterHeader, TransportVector, DESTINATION_DESCRIPTOR_FIXED_LEN, ENCRYPTED_NEXT_HOP_LEN,
    ENCRYPTED_NEXT_HOP_PADDING, HOP_RECORD_LEN, INSTRUCTION_BLOCK_LEN, MAX_HOP_COUNT, MAX_PAYLOAD,
    MIN_HOP_COUNT, OUTER_HEADER_LEN, PROTOCOL_VERSION,
};

/// The MAC label, as ASCII bytes. The MAC's preimage starts with it.
const MAC_LABEL: &[u8] = b"ocrypt:onion:v2:mac";

/// The destination layer's plaintext floor at the exit hop: the descriptor's
/// fixed part plus a tag.
pub const EXIT_PLAINTEXT_FLOOR: usize = 148;

/// The floor for the relay's read of the record's `encrypted_next_hop` and
/// the payload blob that follows it: **670 bytes** (526 + 128 + 16).
///
/// §3.2's minimum-lengths table gives this floor for **that read**. The
/// smallest **conforming** envelope is larger still — 1060 bytes at the
/// minimum route of 2 hops and a zero-length payload (§2.7.5) — so the
/// floor rejects nothing that conforms.
pub const RELAY_READ_FLOOR: usize = OUTER_HEADER_LEN + HOP_RECORD_LEN + 128 + 16;
/// The relay-hop plaintext floor: the next hop's outer header, its record and
/// a next blob — **690 bytes**.
///
/// Before F19 this was 518: the 354-byte next record plus a 164-byte next blob
/// (the destination layer's 148-byte floor plus its 16-byte AEAD tag). Under
/// RFC-0858's §Per-Hop Outer Headers the relay emits its decrypted inner layer
/// **verbatim**, and that layer now begins with the next hop's 172-byte outer
/// header, so the floor moves 518 → 690.
///
/// A relay MUST reject a layer shorter than this, because a shorter one cannot
/// contain the header the next hop needs to parse what it receives.
pub const RELAY_PLAINTEXT_FLOOR: usize = 690;

/// One hop of the plan the source constructs from.
#[derive(Clone, Debug)]
pub struct HopPlan {
    /// The relay's gateway id.
    pub relay_gateway: [u8; 32],
    /// The relay's static X25519 public key.
    pub relay_static_public: [u8; 32],
    /// The transport vector this hop is reachable on.
    pub transport: TransportVector,
}

/// Everything the source needs to build an onion.
#[derive(Clone, Debug)]
pub struct SourcePlan<'a> {
    /// The source's onion secret: the key of the message id and the ikm of
    /// the ephemeral private keys. It is used for **nothing else**.
    pub source_onion_secret: &'a [u8; 32],
    /// The mission the route belongs to.
    pub mission_id: &'a [u8; 32],
    /// The route's epoch.
    pub route_epoch: u64,
    /// The route's construction timestamp.
    pub construction_timestamp: u64,
    /// The route instance's nonce: 32 CSPRNG bytes, never reused.
    pub route_nonce: &'a [u8; 32],
    /// The hops, entry first.
    pub hops: &'a [HopPlan],
    /// The route's **entry endpoint** id. It is deliberately distinct from
    /// hop 0's `relay_gateway`: the entry endpoint is the id the route's
    /// owner is reached at, and it is the route id's preimage's entry.
    pub entry_gateway: &'a [u8; 32],
    /// The route's **exit endpoint** id.
    pub exit_gateway: &'a [u8; 32],
    /// The destination's gateway id.
    pub destination_gateway: &'a [u8; 32],
    /// The destination's static X25519 public key.
    pub destination_static_public: &'a [u8; 32],
    /// The payload.
    pub payload: &'a [u8],
    /// The counter reserved for this message; it is the freshness witness.
    pub counter: u64,
    /// The per-hop diversity scores, used for the route commitment only.
    pub diversity_scores: &'a [DiversityScores],
}

/// What the source built.
#[derive(Clone, Debug)]
pub struct ConstructedOnion {
    /// The route the onion was built on.
    pub route: OnionRoute,
    /// The message id.
    pub message_id: [u8; 32],
    /// The freshness witness: the counter this message carries.
    pub freshness_witness: u64,
    /// The route commitment, which never travels on the wire.
    pub commitment: [u8; 32],
    /// The envelope: the outer header, the entry hop's record and the entry
    /// hop's payload blob.
    pub envelope: Vec<u8>,
}

fn seal(
    key: &[u8; 32],
    nonce: &[u8; 12],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, OrrError> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .encrypt(
            Nonce::from_slice(nonce),
            aead::Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| OrrError::DecryptionFailed { hop_index: 0 })
}

fn open(
    key: &[u8; 32],
    nonce: &[u8; 12],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, OrrError> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            aead::Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| OrrError::DecryptionFailed { hop_index: 0 })
}

/// The X25519 base operation.
fn x25519_base(private: &[u8; 32]) -> [u8; 32] {
    let secret = StaticSecret::from(*private);
    PublicKey::from(&secret).to_bytes()
}

/// The X25519 agreement. A **degenerate** (all-zero) result MUST be rejected.
fn x25519_agree(private: &[u8; 32], public: &[u8; 32]) -> [u8; 32] {
    let secret = StaticSecret::from(*private);
    let peer = PublicKey::from(*public);
    secret.diffie_hellman(&peer).to_bytes()
}

fn is_all_zero(bytes: &[u8]) -> bool {
    bytes.iter().fold(0u8, |acc, b| acc | b) == 0
}

/// Compare two MACs in constant time over all 32 bytes.
///
/// The comparison MUST NOT short-circuit on the first differing byte: a
/// byte-by-byte equality test leaks the position of the first difference.
fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.ct_eq(b).into()
}

/// The hop MAC's preimage (RFC-0858 §3.1 step 2k).
///
/// ```text
/// "ocrypt:onion:v2:mac" || hop_index || route_id || message_id ||
/// freshness_witness || layered_route_root || hop_count || relay_gateway ||
/// transport_vector_root || ephemeral_public_key || inclusion_path ||
/// payload_blob_length || payload_blob || encrypted_next_hop
/// ```
///
/// The payload blob is the byte string **as received**. A verifier MUST NOT
/// re-serialise it from parsed fields.
#[allow(clippy::too_many_arguments)]
pub fn hop_mac_preimage(
    hop_index: u16,
    route_id: &[u8; 32],
    message_id: &[u8; 32],
    freshness_witness: u64,
    layered_route_root: &[u8; 32],
    hop_count: u16,
    relay_gateway: &[u8; 32],
    transport_vector_root: &[u8; 32],
    ephemeral_public_key: &[u8; 32],
    inclusion_path: &[[u8; 32]],
    payload_blob: &[u8],
    encrypted_next_hop: &[u8; ENCRYPTED_NEXT_HOP_LEN],
) -> Vec<u8> {
    let mut preimage = Vec::with_capacity(
        19 + 2 + 32 + 32 + 8 + 32 + 2 + 32 + 32 + 32 + 96 + 4 + payload_blob.len() + 128,
    );
    preimage.extend_from_slice(MAC_LABEL);
    preimage.extend_from_slice(&hop_index.to_be_bytes());
    preimage.extend_from_slice(route_id);
    preimage.extend_from_slice(message_id);
    preimage.extend_from_slice(&freshness_witness.to_be_bytes());
    preimage.extend_from_slice(layered_route_root);
    preimage.extend_from_slice(&hop_count.to_be_bytes());
    preimage.extend_from_slice(relay_gateway);
    preimage.extend_from_slice(transport_vector_root);
    preimage.extend_from_slice(ephemeral_public_key);
    for slot in inclusion_path.iter() {
        preimage.extend_from_slice(slot);
    }
    preimage.extend_from_slice(&(payload_blob.len() as u32).to_be_bytes());
    preimage.extend_from_slice(payload_blob);
    preimage.extend_from_slice(encrypted_next_hop);
    preimage
}

/// The hop MAC: `BLAKE3-keyed(mac_key, preimage)`.
pub fn hop_mac(mac_key: &[u8; 32], preimage: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_keyed(mac_key);
    hasher.update(preimage);
    *hasher.finalize().as_bytes()
}

/// Build the onion (RFC-0858 §3.1).
pub fn construct(plan: &SourcePlan<'_>) -> Result<ConstructedOnion, OrrError> {
    let hop_count = plan.hops.len();
    if !(MIN_HOP_COUNT as usize..=MAX_HOP_COUNT as usize).contains(&hop_count) {
        return Err(OrrError::InvalidRouteCount {
            expected: MIN_HOP_COUNT,
            actual: hop_count as u16,
        });
    }
    if plan.payload.len() > MAX_PAYLOAD {
        return Err(OrrError::Oversize {
            measured: plan.payload.len(),
            ceiling: MAX_PAYLOAD,
        });
    }

    // The leaves, the root and the paths depend only on the hop list.
    let transport_vector_roots: Vec<[u8; 32]> = plan
        .hops
        .iter()
        .map(|hop| {
            types::transport_vector_root(
                hop.transport.transport_type,
                &hop.transport.domain_id,
                hop.transport.priority,
                hop.transport.bandwidth_class,
                hop.transport.censorship_score,
            )
        })
        .collect();
    let leaves: Vec<[u8; 32]> = plan
        .hops
        .iter()
        .zip(&transport_vector_roots)
        .map(|(hop, tvr)| types::hop_leaf(&hop.relay_gateway, tvr))
        .collect();
    let layered_route_root = types::layered_route_root(&leaves);
    let inclusion_paths: Vec<[[u8; 32]; 3]> = (0..hop_count)
        .map(|i| types::inclusion_path(&leaves, i))
        .collect();

    let entry_gateway = *plan.entry_gateway;
    let exit_gateway = *plan.exit_gateway;
    // The **canonical** route id: the source-side route identity. It is what
    // `OnionRoute` carries, what `route_commitment` binds and what the
    // cover-traffic disjointness check uses. It does **not** travel: under
    // F19 every hop's header carries its own `route_id_i` below.
    let route_id = types::route_id(
        plan.mission_id,
        plan.route_epoch,
        hop_count as u16,
        &entry_gateway,
        &exit_gateway,
        plan.construction_timestamp,
        &layered_route_root,
        plan.route_nonce,
    );

    // F19: the per-hop identities. Each hop — and the destination — gets its
    // own `route_id_i`, `message_id_i`, `freshness_witness_i` and
    // `layered_route_root_i`, so an adversary at a route's entry and at its
    // exit shares only `hop_count` (2 to 8) and `protocol_version` (a
    // constant), neither of which is a join key. That closes §What This
    // Protocol Does Not Do item 12.
    //
    // The canonical `message_id` is retained because `ConstructedOnion` and
    // `OnionRoute` report it and the source-side tests assert on it; it is not
    // what any hop's header carries.
    let message_id = session::message_id(plan.source_onion_secret, &route_id, plan.counter);
    let hop_route_ids: Vec<[u8; 32]> = (0..hop_count)
        .map(|i| session::hop_route_id(plan.source_onion_secret, &route_id, i as u16))
        .collect();
    let dest_route_id = session::hop_route_id(
        plan.source_onion_secret,
        &route_id,
        session::DESTINATION_HOP_INDEX,
    );
    let dest_message_id =
        session::message_id(plan.source_onion_secret, &dest_route_id, plan.counter);

    // The destination layer, sealed first.
    //
    // §3.3 Key Freshness: the destination's ephemeral private key, the
    // destination shared secret and the destination key **MUST** be
    // zeroized after use, on every path including error paths. The
    // `Zeroizing` wrappers give that: each scrubs its buffer when it goes
    // out of scope, whatever the path.
    let dest_ephemeral_private = Zeroizing::new(
        session::ephemeral_private(
            plan.source_onion_secret,
            session::DESTINATION_HOP_INDEX,
            &dest_route_id,
            &dest_message_id,
        )
        .map_err(|_| OrrError::ForwardSecrecyViolation {
            detail: "destination ephemeral derivation failed".into(),
        })?,
    );
    let dest_ephemeral_public = x25519_base(&dest_ephemeral_private);
    let dest_shared = Zeroizing::new(x25519_agree(
        &dest_ephemeral_private,
        plan.destination_static_public,
    ));
    if is_all_zero(dest_shared.as_slice()) {
        return Err(OrrError::InvalidSharedSecret {
            hop_index: session::DESTINATION_HOP_INDEX,
        });
    }
    let dest_key = Zeroizing::new(
        session::destination_key(&dest_shared, &dest_route_id, &dest_message_id).map_err(|_| {
            OrrError::ForwardSecrecyViolation {
                detail: "destination key derivation failed".into(),
            }
        })?,
    );
    let nonce_destination = session::destination_nonce(&dest_key, &dest_route_id, &dest_message_id)
        .map_err(|_| OrrError::ForwardSecrecyViolation {
            detail: "destination nonce derivation failed".into(),
        })?;
    let dest_layered_route_root =
        types::per_hop_root(&layered_route_root, session::DESTINATION_HOP_INDEX);
    let dest_freshness_witness = session::hop_witness(
        plan.source_onion_secret,
        &dest_route_id,
        plan.counter,
        session::DESTINATION_HOP_INDEX,
    );
    let descriptor = DestinationDescriptor {
        route_id: dest_route_id,
        message_id: dest_message_id,
        dest_ephemeral_public,
        layered_route_root: dest_layered_route_root,
        payload_length: plan.payload.len() as u32,
    };
    let descriptor_bytes = descriptor.to_bytes(plan.payload);
    let destination_layer = seal(
        &dest_key,
        &nonce_destination,
        &descriptor_bytes,
        &session::aad(
            session::DESTINATION_HOP_INDEX,
            &dest_route_id,
            &dest_message_id,
            session::PURPOSE_DESTINATION,
        ),
    )?;

    // The destination's own outer header. Under F19 the exit emits its inner
    // layer verbatim, so this header travels **inside** the exit hop's payload
    // blob and is the first thing the destination parses.
    let dest_header = OuterHeader {
        route_id: dest_route_id,
        message_id: dest_message_id,
        layered_route_root: dest_layered_route_root,
        protocol_version: PROTOCOL_VERSION,
        hop_count: hop_count as u16,
        dest_ephemeral_public,
        route_nonce: *plan.route_nonce,
        freshness_witness: dest_freshness_witness,
    };

    // Each hop's layer, from the exit inward.
    let mut records: Vec<HopRecord> = Vec::with_capacity(hop_count);
    let mut blobs: Vec<Vec<u8>> = Vec::with_capacity(hop_count);
    // The per-hop headers, indexed by hop. Built exit-inward alongside the
    // records, so hop `i`'s inner layer can prepend `headers[i + 1]`.
    let mut headers: Vec<OuterHeader> = Vec::with_capacity(hop_count);

    for i in (0..hop_count).rev() {
        let hop = &plan.hops[i];
        let hop_index = i as u16;
        // F19: this hop's own identities. Every derivation below takes these
        // instead of the canonical ones, which is what makes the hop's header
        // unlinkable to any other hop's.
        let hop_route_id = hop_route_ids[i];
        let hop_message_id =
            session::message_id(plan.source_onion_secret, &hop_route_id, plan.counter);
        let hop_freshness_witness = session::hop_witness(
            plan.source_onion_secret,
            &hop_route_id,
            plan.counter,
            hop_index,
        );
        let hop_layered_route_root = types::per_hop_root(&layered_route_root, hop_index);

        // The shared secret, the session key and the MAC key are zeroized
        // after use (§3.3).
        let ephemeral_private = Zeroizing::new(
            session::ephemeral_private(
                plan.source_onion_secret,
                hop_index,
                &hop_route_id,
                &hop_message_id,
            )
            .map_err(|_| OrrError::ForwardSecrecyViolation {
                detail: "ephemeral derivation failed".into(),
            })?,
        );
        let ephemeral_public = x25519_base(&ephemeral_private);
        let shared_secret =
            Zeroizing::new(x25519_agree(&ephemeral_private, &hop.relay_static_public));
        if is_all_zero(shared_secret.as_slice()) {
            return Err(OrrError::InvalidSharedSecret { hop_index });
        }
        let session_key = Zeroizing::new(
            session::hop_session_key(&shared_secret, hop_index, &hop_route_id, &hop_message_id)
                .map_err(|_| OrrError::ForwardSecrecyViolation {
                    detail: "session key derivation failed".into(),
                })?,
        );
        let nonce_payload =
            session::payload_nonce(&session_key, hop_index, &hop_route_id, &hop_message_id)
                .map_err(|_| OrrError::ForwardSecrecyViolation {
                    detail: "payload nonce derivation failed".into(),
                })?;
        let nonce_instructions =
            session::instructions_nonce(&session_key, hop_index, &hop_route_id, &hop_message_id)
                .map_err(|_| OrrError::ForwardSecrecyViolation {
                    detail: "instructions nonce derivation failed".into(),
                })?;
        let mac_key = Zeroizing::new(
            session::mac_key(&session_key, hop_index, &hop_route_id, &hop_message_id).map_err(
                |_| OrrError::ForwardSecrecyViolation {
                    detail: "mac key derivation failed".into(),
                },
            )?,
        );

        // The instructions name the **next hop's gateway** — the next relay,
        // or the destination for the exit hop — and carry **this hop's own**
        // transport vector. The vector's root is not in the block: the relay
        // takes it from its own hop record, and recomputes it from the
        // block to check the two agree (§3.2 step 12).
        let next_gateway = if i + 1 < hop_count {
            plan.hops[i + 1].relay_gateway
        } else {
            *plan.destination_gateway
        };
        let transport = &hop.transport;
        let instructions = NextHopInstructions {
            next_gateway,
            transport_type: transport.transport_type,
            domain_id: transport.domain_id,
            priority: transport.priority,
            bandwidth_class: transport.bandwidth_class,
            censorship_score: transport.censorship_score,
        };
        let instructions_plaintext = instructions.to_bytes();
        let encrypted_instructions = seal(
            &session_key,
            &nonce_instructions,
            &instructions_plaintext,
            &session::aad(
                hop_index,
                &hop_route_id,
                &hop_message_id,
                session::PURPOSE_INSTRUCTIONS,
            ),
        )?;
        if encrypted_instructions.len() != INSTRUCTION_BLOCK_LEN + 16 {
            return Err(OrrError::ForwardSecrecyViolation {
                detail: "instruction ciphertext has the wrong length".into(),
            });
        }
        let mut encrypted_next_hop = [0u8; ENCRYPTED_NEXT_HOP_LEN];
        encrypted_next_hop[..encrypted_instructions.len()].copy_from_slice(&encrypted_instructions);

        // The inner layer: the next hop's **outer header**, its record and its
        // blob, or the destination's outer header and the destination layer.
        //
        // F19: the relay emits this layer verbatim, so the next hop's header
        // has to be inside it. Before F19 the relay prepended its own header,
        // which is what made every header field hop-invariant and let an
        // entry+exit adversary join their two observations with no timing
        // analysis at all.
        //
        // The layers are built from the exit inward, so the hop below this
        // one — the one already built — is at the **front** of the two
        // vectors, and its header is the last one pushed onto `headers`.
        let mut inner_layer = Vec::new();
        if i + 1 < hop_count {
            let next_header = headers
                .last()
                .expect("the hop below this one was built first, so its header is already present");
            inner_layer.extend_from_slice(&next_header.to_bytes());
            inner_layer.extend_from_slice(&records[0].to_bytes());
            inner_layer.extend_from_slice(&blobs[0]);
        } else {
            inner_layer.extend_from_slice(&dest_header.to_bytes());
            inner_layer.extend_from_slice(&destination_layer);
        }
        let payload_blob = seal(
            &session_key,
            &nonce_payload,
            &inner_layer,
            &session::aad(
                hop_index,
                &hop_route_id,
                &hop_message_id,
                session::PURPOSE_PAYLOAD,
            ),
        )?;

        let preimage = hop_mac_preimage(
            hop_index,
            &hop_route_id,
            &hop_message_id,
            hop_freshness_witness,
            &hop_layered_route_root,
            hop_count as u16,
            &hop.relay_gateway,
            &transport_vector_roots[i],
            &ephemeral_public,
            &inclusion_paths[i],
            &payload_blob,
            &encrypted_next_hop,
        );
        let mac = hop_mac(&mac_key, &preimage);

        records.insert(
            0,
            HopRecord {
                hop_index,
                relay_gateway: hop.relay_gateway,
                transport_vector_root: transport_vector_roots[i],
                ephemeral_public_key: ephemeral_public,
                inclusion_path: inclusion_paths[i],
                encrypted_next_hop,
                hop_mac: mac,
            },
        );
        blobs.insert(0, payload_blob);

        // This hop's own header. `dest_ephemeral_public` carries this hop's
        // **own** ephemeral public key rather than the destination's: under
        // F19 the field is per-hop and only the destination's own value is
        // meaningful, and the destination reads the one in its own header. A
        // relay never uses it, so filling it with a per-hop value costs
        // nothing and removes the last hop-invariant join key.
        headers.push(OuterHeader {
            route_id: hop_route_id,
            message_id: hop_message_id,
            layered_route_root: hop_layered_route_root,
            protocol_version: PROTOCOL_VERSION,
            hop_count: hop_count as u16,
            dest_ephemeral_public: ephemeral_public,
            route_nonce: *plan.route_nonce,
            freshness_witness: hop_freshness_witness,
        });
    }

    // The records, blobs and headers were built from the exit inward and
    // inserted at the front, so they are now in route order. `headers` was
    // pushed rather than inserted, so it is in **reverse** route order and
    // must be reversed before it is indexed by hop.
    headers.reverse();

    let mut envelope = Vec::with_capacity(OUTER_HEADER_LEN + HOP_RECORD_LEN + blobs[0].len());
    envelope.extend_from_slice(&headers[0].to_bytes());
    envelope.extend_from_slice(&records[0].to_bytes());
    envelope.extend_from_slice(&blobs[0]);

    let commitment = types::route_commitment(
        &leaves,
        &transport_vector_roots,
        plan.diversity_scores,
        &layered_route_root,
        plan.route_epoch,
    );

    let route = OnionRoute {
        route_id,
        mission_id: *plan.mission_id,
        route_epoch: plan.route_epoch,
        hop_count: hop_count as u16,
        entry_gateway,
        exit_gateway,
        layered_route_root,
        construction_timestamp: plan.construction_timestamp,
        flags: 0,
        route_nonce: *plan.route_nonce,
    };

    Ok(ConstructedOnion {
        route,
        message_id,
        freshness_witness: plan.counter,
        commitment,
        envelope,
    })
}

/// What a relay learned by opening its layer.
#[derive(Clone, Debug)]
pub struct PeeledLayer {
    /// The outer header, as received.
    pub header: OuterHeader,
    /// The relay's own hop record, as received.
    pub record: HopRecord,
    /// The next hop's gateway id.
    pub next_gateway: [u8; 32],
    /// The transport vector naming the next hop.
    pub transport: TransportVector,
    /// The decrypted inner layer.
    pub plaintext: Vec<u8>,
    /// Whether this relay is the exit hop.
    pub is_exit: bool,
}

/// Open one layer at a relay (RFC-0858 §3.2).
///
/// The order of the checks is normative, and the order is the safety
/// property: the version gate, the bounds and the replay checks all run
/// **before any decryption**, and the replay state is recorded **only after**
/// the hop MAC has verified and the layer has opened.
pub fn peel(
    envelope: &[u8],
    relay_static_private: &[u8; 32],
    configured_gateway_ids: &[[u8; 32]],
    state: &mut session::RelayReplayState,
    carrier_ceiling: Option<usize>,
) -> Result<PeeledLayer, OrrError> {
    // Step 2: the version gate, before the rest is parsed.
    let version = OuterHeader::peek_version(envelope)?;
    if version != PROTOCOL_VERSION {
        return Err(OrrError::UnsupportedProtocolVersion { version });
    }
    // Step 3: the header.
    let header = OuterHeader::from_bytes(envelope)?;
    // Step 4: the bounds, before any decryption.
    if header.hop_count < MIN_HOP_COUNT || header.hop_count > MAX_HOP_COUNT {
        return Err(OrrError::InvalidHopIndex {
            index: header.hop_count,
            max: MAX_HOP_COUNT,
        });
    }
    if let Some(ceiling) = carrier_ceiling {
        // The ceiling is on the onion's own bytes, and the carrier's overhead
        // is taken off it first.
        let onion_ceiling = ceiling.saturating_sub(crate::orr::route::DOT_OVERHEAD);
        if envelope.len() > onion_ceiling {
            return Err(OrrError::Oversize {
                measured: envelope.len(),
                ceiling: onion_ceiling,
            });
        }
    }
    // The protocol's own maximum envelope for this route's hop count, which
    // is the bound that applies whether or not the carrier has a ceiling of
    // its own. §3.4: "a relay MUST reject an envelope whose declared or
    // measured size exceeds the bounds above, or the carrier ceiling of the
    // transport it arrived on, before any decryption".
    //
    // The bound is checked **before any decryption**, so a peer cannot make
    // this node allocate or decrypt an arbitrarily large buffer.
    let protocol_ceiling = types::max_envelope_len(header.hop_count);
    if envelope.len() > protocol_ceiling {
        return Err(OrrError::Oversize {
            measured: envelope.len(),
            ceiling: protocol_ceiling,
        });
    }
    // Step 5: the relay's own record.
    //
    // §3.2's minimum-lengths table gives three floors, and each guards the
    // read it precedes: **100 bytes** for the version and the hop count,
    // **172 bytes** for the whole outer header, **526 bytes** (172 + 354) for
    // this hop's record, and **670 bytes** (526 + 128 + 16) for the read of
    // the record's `encrypted_next_hop` and the payload blob that follows
    // it. A shorter envelope is a malformed-envelope drop.
    //
    // The floor enforced here is the **670-byte** one, because the read this
    // step performs is the read of the `encrypted_next_hop` and the blob that
    // follows it. The 526-byte floor is implied by it. The smallest
    // **conforming** envelope is larger still — 1060 bytes at the minimum
    // route of 2 hops and a zero-length payload (§2.7.5) — so the floor
    // rejects nothing that conforms.
    if envelope.len() < RELAY_READ_FLOOR {
        return Err(OrrError::MalformedEnvelope {
            expected_min: RELAY_READ_FLOOR,
            actual: envelope.len(),
        });
    }
    let record = HopRecord::from_bytes(&envelope[OUTER_HEADER_LEN..])?;
    if !configured_gateway_ids
        .iter()
        .any(|id| id == &record.relay_gateway)
    {
        return Err(OrrError::GatewayIdMismatch {
            hop_index: record.hop_index,
        });
    }
    if record.hop_index >= header.hop_count {
        return Err(OrrError::InvalidHopIndex {
            index: record.hop_index,
            max: header.hop_count - 1,
        });
    }
    let hop_index = record.hop_index;

    // Step 6: the replay check, before any decryption.
    //
    // There is no freshness high-water mark to check. A mark advanced from an
    // envelope's `freshness_witness` is attacker-controlled state, because an
    // outsider holding this relay's published static public key can mint a
    // layer that verifies and opens under a victim's route id with a witness
    // of their choosing — so one forged envelope at `u64::MAX` killed the
    // route here for its epoch. The replay cache is the whole of replay
    // protection. See §Mark Poisoning Survives the Keyed Message Id.
    let replay_key = session::replay_key(&header.route_id, &header.message_id, hop_index);
    if state.is_known(&replay_key) {
        return Err(OrrError::ReplayDetected {
            route_id: header.route_id,
            sequence: header.freshness_witness,
        });
    }

    // Steps 7 to 9: the key material.
    //
    // §3.3 Key Freshness: the shared secret, the session key and the MAC key
    // MUST be zeroized after use, on every path including error paths. The
    // `Zeroizing` wrappers give that, whether the peel succeeds or fails.
    let shared_secret = Zeroizing::new(x25519_agree(
        relay_static_private,
        &record.ephemeral_public_key,
    ));
    if is_all_zero(shared_secret.as_slice()) {
        return Err(OrrError::InvalidSharedSecret { hop_index });
    }
    let session_key = Zeroizing::new(
        session::hop_session_key(
            &shared_secret,
            hop_index,
            &header.route_id,
            &header.message_id,
        )
        .map_err(|_| OrrError::ForwardSecrecyViolation {
            detail: "session key derivation failed".into(),
        })?,
    );
    let nonce_payload = session::payload_nonce(
        &session_key,
        hop_index,
        &header.route_id,
        &header.message_id,
    )
    .map_err(|_| OrrError::ForwardSecrecyViolation {
        detail: "payload nonce derivation failed".into(),
    })?;
    let nonce_instructions = session::instructions_nonce(
        &session_key,
        hop_index,
        &header.route_id,
        &header.message_id,
    )
    .map_err(|_| OrrError::ForwardSecrecyViolation {
        detail: "instructions nonce derivation failed".into(),
    })?;
    let mac_key = Zeroizing::new(
        session::mac_key(
            &session_key,
            hop_index,
            &header.route_id,
            &header.message_id,
        )
        .map_err(|_| OrrError::ForwardSecrecyViolation {
            detail: "mac key derivation failed".into(),
        })?,
    );

    // Step 10: the hop MAC, over the bytes as received.
    let payload_blob = &envelope[OUTER_HEADER_LEN + HOP_RECORD_LEN..];
    let preimage = hop_mac_preimage(
        hop_index,
        &header.route_id,
        &header.message_id,
        header.freshness_witness,
        &header.layered_route_root,
        header.hop_count,
        &record.relay_gateway,
        &record.transport_vector_root,
        &record.ephemeral_public_key,
        &record.inclusion_path,
        payload_blob,
        &record.encrypted_next_hop,
    );
    let expected = hop_mac(&mac_key, &preimage);
    if !constant_time_eq(&expected, &record.hop_mac) {
        return Err(OrrError::MacVerificationFailed { hop_index });
    }

    // Step 11: the instruction block, a distinct AEAD from the payload's.
    let ciphertext_len = INSTRUCTION_BLOCK_LEN + 16;
    let instructions_ciphertext = &record.encrypted_next_hop[..ciphertext_len];
    if record.encrypted_next_hop[ciphertext_len..]
        .iter()
        .any(|b| *b != 0)
    {
        // The sixteen padding bytes MUST be zero.
        return Err(OrrError::InvalidInstructionBlock { hop_index });
    }
    let instructions_plaintext = open(
        &session_key,
        &nonce_instructions,
        instructions_ciphertext,
        &session::aad(
            hop_index,
            &header.route_id,
            &header.message_id,
            session::PURPOSE_INSTRUCTIONS,
        ),
    )
    .map_err(|_| OrrError::InstructionDecryptionFailed { hop_index })?;
    let instructions = NextHopInstructions::from_bytes(&instructions_plaintext)
        .map_err(|_| OrrError::InvalidInstructionBlock { hop_index })?;

    // Step 12: the transport vector the relay just read.
    let transport = TransportVector {
        transport_type: instructions.transport_type,
        domain_id: instructions.domain_id,
        priority: instructions.priority,
        bandwidth_class: instructions.bandwidth_class,
        censorship_score: instructions.censorship_score,
    };
    let tvr = types::transport_vector_root(
        transport.transport_type,
        &transport.domain_id,
        transport.priority,
        transport.bandwidth_class,
        transport.censorship_score,
    );
    if tvr != record.transport_vector_root {
        return Err(OrrError::TransportVectorMismatch { hop_index });
    }

    // Step 13: the route commitment's inclusion.
    //
    // F19: the header carries the **per-hop** root `root_i = BLAKE3(root ‖
    // hop_index_i)`, so the recomputed canonical root is per-hop-hashed before
    // the comparison. This is the one field whose per-hop form needed a scheme
    // change rather than a re-derivation: the recomputation below yields the
    // canonical root, and the header no longer carries that.
    let leaf = types::hop_leaf(&record.relay_gateway, &record.transport_vector_root);
    let path_length = types::inclusion_path_length(header.hop_count as usize);
    let canonical_root = types::recompute_root(
        &leaf,
        &record.inclusion_path,
        path_length,
        hop_index as usize,
    );
    if types::per_hop_root(&canonical_root, hop_index) != header.layered_route_root {
        return Err(OrrError::CommitmentFailure { hop_index });
    }

    // Step 14: the payload blob, the third distinct AEAD.
    let plaintext = open(
        &session_key,
        &nonce_payload,
        payload_blob,
        &session::aad(
            hop_index,
            &header.route_id,
            &header.message_id,
            session::PURPOSE_PAYLOAD,
        ),
    )
    .map_err(|_| OrrError::DecryptionFailed { hop_index })?;
    let is_exit = hop_index == header.hop_count - 1;
    let floor = if is_exit {
        EXIT_PLAINTEXT_FLOOR
    } else {
        RELAY_PLAINTEXT_FLOOR
    };
    if plaintext.len() < floor {
        return Err(OrrError::MalformedEnvelope {
            expected_min: floor,
            actual: plaintext.len(),
        });
    }

    // Step 15: the replay state, now that the layer has opened.
    state.record(
        &header.route_id,
        hop_index,
        header.freshness_witness,
        replay_key,
    );

    Ok(PeeledLayer {
        header,
        record,
        next_gateway: instructions.next_gateway,
        transport,
        plaintext,
        is_exit,
    })
}

/// What the destination recovered by opening its layer.
#[derive(Clone, Debug)]
pub struct OpenedDestination {
    /// The payload, as the destination received it.
    pub payload: Vec<u8>,
    /// The header's route id.
    pub route_id: [u8; 32],
    /// The header's message id.
    pub message_id: [u8; 32],
    /// The header's freshness witness.
    pub freshness_witness: u64,
}

/// Open the **destination layer** (RFC-0858 §3.2, the destination's steps 1
/// to 8).
///
/// The destination is the only party that can open this layer: the exit
/// relay forwards it still sealed. Its steps are the descriptor's five
/// checks, the duplicate check and the insert.
///
/// **The order is normative.** The version gate comes first (§2.7.6), then
/// the **pre-open duplicate check** (§3.2's destination preamble, §10.1),
/// then the AEAD open, then the descriptor's checks in their numbered order —
/// and each failing check raises `DescriptorFailure { check }` with the
/// **number of the step that failed**. The payload-length ceiling is check
/// **5**, and it happens **before the payload is delivered**, because the
/// destination is the only party that knows the payload's length: a peer
/// holding only the destination's static public key could otherwise mint a
/// layer declaring a payload of up to 2^32 − 1 bytes.
///
/// The destination does **not** check the header's `hop_count`: the bound of
/// 2 to 8 (§2.7.7) is a relay's check.
pub fn open_destination(
    envelope: &[u8],
    destination_static_private: &[u8; 32],
    duplicates: &mut session::DestinationDuplicateSet,
) -> Result<OpenedDestination, OrrError> {
    // The destination's version gate (§2.7.6), before the duplicate check
    // and before any decryption.
    let version = OuterHeader::peek_version(envelope)?;
    if version != PROTOCOL_VERSION {
        return Err(OrrError::UnsupportedProtocolVersion { version });
    }
    let header = OuterHeader::from_bytes(envelope)?;

    // The destination's **pre-open duplicate check** (§3.2's destination
    // preamble, §10.1): "Before opening anything it MUST check its
    // `(route_id, message_id)` set for a duplicate ... A hit at this pre-open
    // check is a REJECTION: the destination MUST reject the envelope without
    // opening the layer and MUST count it as a duplicate".
    //
    // This check is **advisory**: it reads unauthenticated bytes, so it MUST
    // NOT insert the pair. The pair is inserted only after the descriptor's
    // step 6 has passed. A peer that knows the destination's static public
    // key can put any pair it likes in the header, and an inserting pre-open
    // check would let that peer flush the set at will.
    if duplicates.contains(&header.route_id, &header.message_id) {
        return Err(OrrError::ReplayDetected {
            route_id: header.route_id,
            sequence: header.freshness_witness,
        });
    }

    // The destination's input is exactly the byte string the exit forwards:
    // the 172-byte outer header followed by the still-encrypted destination
    // layer (the ciphertext and its 16-byte tag), and nothing else.
    if envelope.len() < OUTER_HEADER_LEN + EXIT_PLAINTEXT_FLOOR {
        return Err(OrrError::MalformedEnvelope {
            expected_min: OUTER_HEADER_LEN + EXIT_PLAINTEXT_FLOOR,
            actual: envelope.len(),
        });
    }
    // The destination layer's own ceiling: the descriptor's fixed part, the
    // protocol's maximum payload and the AEAD tag. §3.2's destination step 5
    // caps the payload at 65536 bytes, so a destination layer longer than
    // this cannot be a conforming one.
    //
    // The check is here, **before the AEAD open**, because the open
    // allocates the plaintext: without it a peer that knows only the
    // destination's static public key could make this node buffer an
    // arbitrarily large layer.
    let destination_layer_ceiling =
        DESTINATION_DESCRIPTOR_FIXED_LEN + MAX_PAYLOAD + ENCRYPTED_NEXT_HOP_PADDING;
    if envelope.len() > OUTER_HEADER_LEN + destination_layer_ceiling {
        return Err(OrrError::Oversize {
            measured: envelope.len(),
            ceiling: OUTER_HEADER_LEN + destination_layer_ceiling,
        });
    }
    let destination_layer = &envelope[OUTER_HEADER_LEN..];

    // The destination's own key agreement, with the source's ephemeral key.
    let shared = Zeroizing::new(x25519_agree(
        destination_static_private,
        &header.dest_ephemeral_public,
    ));
    if is_all_zero(shared.as_slice()) {
        return Err(OrrError::InvalidSharedSecret {
            hop_index: session::DESTINATION_HOP_INDEX,
        });
    }
    let dest_key = Zeroizing::new(
        session::destination_key(&shared, &header.route_id, &header.message_id).map_err(|_| {
            OrrError::ForwardSecrecyViolation {
                detail: "destination key derivation failed".into(),
            }
        })?,
    );
    let nonce_destination =
        session::destination_nonce(&dest_key, &header.route_id, &header.message_id).map_err(
            |_| OrrError::ForwardSecrecyViolation {
                detail: "destination nonce derivation failed".into(),
            },
        )?;

    let plaintext = open(
        &dest_key,
        &nonce_destination,
        destination_layer,
        &session::aad(
            session::DESTINATION_HOP_INDEX,
            &header.route_id,
            &header.message_id,
            session::PURPOSE_DESTINATION,
        ),
    )
    .map_err(|_| OrrError::DestinationDecryptionFailed {
        route_id: header.route_id,
    })?;

    // The descriptor's checks, in their numbered order.
    let descriptor = DestinationDescriptor::from_bytes(&plaintext)?;
    // 1: the route id and the message id.
    if descriptor.route_id != header.route_id || descriptor.message_id != header.message_id {
        return Err(OrrError::DescriptorFailure { check: 1 });
    }
    // 2: the destination layer's ephemeral public key.
    if descriptor.dest_ephemeral_public != header.dest_ephemeral_public {
        return Err(OrrError::DescriptorFailure { check: 2 });
    }
    // 3: the layered route root.
    if descriptor.layered_route_root != header.layered_route_root {
        return Err(OrrError::DescriptorFailure { check: 3 });
    }
    // 4: the payload length is the length of the remaining descriptor bytes.
    let remaining = plaintext.len() - DestinationDescriptor::FIXED_LEN;
    if descriptor.payload_length as usize != remaining {
        return Err(OrrError::DescriptorFailure { check: 4 });
    }
    // 5: the payload length is over the ceiling.
    if descriptor.payload_length as usize > MAX_PAYLOAD {
        return Err(OrrError::DescriptorFailure { check: 5 });
    }

    // 6: the duplicate check, then 7: the insert. A pair that fails any of
    // the checks above is **not** inserted; a pair that passes them and is
    // then inserted is **spent**.
    if duplicates.contains(&header.route_id, &header.message_id) {
        return Err(OrrError::ReplayDetected {
            route_id: header.route_id,
            sequence: header.freshness_witness,
        });
    }
    duplicates.insert(header.route_id, header.message_id);

    let payload = plaintext[DestinationDescriptor::FIXED_LEN..].to_vec();

    Ok(OpenedDestination {
        payload,
        route_id: header.route_id,
        message_id: header.message_id,
        freshness_witness: header.freshness_witness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orr::types::{DiversityScores, TransportVector};

    fn transport(seed: u8) -> TransportVector {
        TransportVector {
            transport_type: 3,
            domain_id: [seed; 32],
            priority: 7,
            bandwidth_class: 2,
            censorship_score: 4,
        }
    }

    fn plan<'a>(
        secret: &'a [u8; 32],
        nonce: &'a [u8; 32],
        hops: &'a [HopPlan],
        payload: &'a [u8],
        scores: &'a [DiversityScores],
    ) -> SourcePlan<'a> {
        SourcePlan {
            source_onion_secret: secret,
            mission_id: &[0u8; 32],
            route_epoch: 1000,
            construction_timestamp: 20260527,
            route_nonce: nonce,
            hops,
            entry_gateway: &[1u8; 32],
            exit_gateway: &[4u8; 32],
            destination_gateway: &[5u8; 32],
            destination_static_public: &[9u8; 32],
            payload,
            counter: 0,
            diversity_scores: scores,
        }
    }

    #[test]
    fn a_three_hop_onion_is_built_and_the_size_follows_the_formula() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = vec![
            HopPlan {
                relay_gateway: [2u8; 32],
                relay_static_public: [0x11u8; 32],
                transport: transport(0xD1),
            },
            HopPlan {
                relay_gateway: [3u8; 32],
                relay_static_public: [0x33u8; 32],
                transport: transport(0xD2),
            },
            HopPlan {
                relay_gateway: [4u8; 32],
                relay_static_public: [0x44u8; 32],
                transport: transport(0xD3),
            },
        ];
        let payload = [0x11u8; 24];
        let scores = vec![DiversityScores::default(); 3];
        let built = construct(&plan(&secret, &nonce, &hops, &payload, &scores)).unwrap();
        // 320 + 542 * 3 + 24. Before F19 the per-hop term was 370; each hop's
        // inner layer now also carries the next hop's 172-byte outer header,
        // so it is 370 + 172 = 542.
        assert_eq!(built.envelope.len(), 1970);
        // And the bound the relay applies before any decryption must admit it.
        assert!(built.envelope.len() <= types::max_envelope_len(3));
    }

    #[test]
    fn the_mac_comparison_is_constant_time() {
        let a = [1u8; 32];
        let mut b = [1u8; 32];
        b[31] = 2;
        assert!(!constant_time_eq(&a, &b));
        assert!(constant_time_eq(&a, &a));
    }
}
