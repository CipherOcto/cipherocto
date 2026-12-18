//! TV-0985-1 — proposal identity, verified by an independent DCS encoder.
//!
//! The encoder below is written from RFC-0985 §C4.1.3 and §C4.1.3.1's field-id
//! tables and RFC-0126 §Part 3's DCS primitive/composite rules. It deliberately
//! does NOT import or call `octo_determin`'s `dcs_serialize_*` helpers: an
//! encoder that shares code with `proposal_id_preimage` cannot catch a defect
//! in that path.
//!
//! Run with:
//!   cargo test -p octo-governance-core --test tv_0985_1_proposal_identity

use octo_governance_core::{
    proposal_id, proposal_id_preimage, DecisionType, EmergencyAuthority, PayloadKind,
    ProposalIdentityInput, ProposalPayload, PROPOSAL_ID_DOMAIN,
};
use octo_ident::{ChainId, GovernanceModelId};

// -- Independent RFC-0126 DCS primitives -----------------------------------

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// RFC-0126 §String: `u32_be(byte_len) || utf8_bytes`.
fn push_string(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    push_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

/// RFC-0126 §Bytes: `u32_be(len) || data`.
fn push_bytes(out: &mut Vec<u8>, data: &[u8]) {
    push_u32(out, data.len() as u32);
    out.extend_from_slice(data);
}

/// RFC-0126 §Struct: `u32_be(field_id) || serialized_value`, declared order.
fn push_field(out: &mut Vec<u8>, field_id: u32, value: &[u8]) {
    push_u32(out, field_id);
    out.extend_from_slice(value);
}

/// RFC-0126 §Enum: one-byte tag, empty payload for a fieldless enum.
fn enum_tag(tag: u8) -> Vec<u8> {
    vec![tag]
}

/// Independent ten-field `ProposalIdentityInput` encoder, built directly from
/// RFC-0985 §C4.1.3 and §C4.1.3.1.
#[allow(clippy::too_many_arguments)]
fn independent_preimage(
    chain_id: &str,
    issuer: &str,
    decision_tag: u8,
    payload_kind: u16,
    payload_body: &[u8],
    governance_model: u16,
    quorum_bps: u32,
    approval_bps: u32,
    voting_opens_at_millis: u64,
    voting_closes_at_millis: u64,
    emergency_authority_tag: u8,
) -> Vec<u8> {
    // §C4.1.3.1 — ProposalPayload's nested struct, fields 1 (u16) and 2 (BYTES).
    let mut payload = Vec::new();
    let mut kind_value = Vec::new();
    push_u16(&mut kind_value, payload_kind);
    push_field(&mut payload, 1, &kind_value);
    let mut body_value = Vec::new();
    push_bytes(&mut body_value, payload_body);
    push_field(&mut payload, 2, &body_value);

    let mut chain_value = Vec::new();
    push_string(&mut chain_value, chain_id);

    let mut issuer_value = Vec::new();
    push_string(&mut issuer_value, issuer);

    let mut governance_model_value = Vec::new();
    push_u16(&mut governance_model_value, governance_model);

    let mut quorum_value = Vec::new();
    push_u32(&mut quorum_value, quorum_bps);

    let mut approval_value = Vec::new();
    push_u32(&mut approval_value, approval_bps);

    let mut opens_value = Vec::new();
    push_u64(&mut opens_value, voting_opens_at_millis);

    let mut closes_value = Vec::new();
    push_u64(&mut closes_value, voting_closes_at_millis);

    let mut out = Vec::new();
    push_field(&mut out, 1, &chain_value);
    push_field(&mut out, 2, &issuer_value);
    push_field(&mut out, 3, &enum_tag(decision_tag));
    push_field(&mut out, 4, &payload);
    push_field(&mut out, 5, &governance_model_value);
    push_field(&mut out, 6, &quorum_value);
    push_field(&mut out, 7, &approval_value);
    push_field(&mut out, 8, &opens_value);
    push_field(&mut out, 9, &closes_value);
    push_field(&mut out, 10, &enum_tag(emergency_authority_tag));
    out
}

/// Independent BLAKE3-256(PROPOSAL_ID_DOMAIN ‖ preimage).
fn independent_digest(preimage: &[u8]) -> [u8; 32] {
    let domain = b"cipherocto/governance-proposal-id/v1";
    assert_eq!(domain.len(), 36);
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(preimage);
    *hasher.finalize().as_bytes()
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn tv_input() -> ProposalIdentityInput<'static> {
    // The ten TV-0985-1 inputs, held in statics via a Box to keep the
    // integration test self-contained. Leaked intentionally: test-only value
    // that lives for the whole test process.
    let chain_id: &'static ChainId =
        Box::leak(Box::new(ChainId::new("cipherocto-mainnet").unwrap()));
    let issuer: &'static str = "did:octo:tv0985-1-issuer";
    let payload: &'static ProposalPayload = Box::leak(Box::new(ProposalPayload {
        kind: PayloadKind(0x0001),
        body: Vec::new(),
    }));
    ProposalIdentityInput {
        chain_id,
        issuer,
        decision: DecisionType::PolicyModification,
        payload,
        governance_model: GovernanceModelId::DAO,
        quorum_bps: 3333,
        approval_bps: 6667,
        voting_opens_at_millis: 1_700_000_000_000,
        voting_closes_at_millis: 1_700_086_400_000,
        emergency_authority: EmergencyAuthority::None,
    }
}

/// TV-0985-1 fixed preimage: every field id, order and value encoding from
/// RFC-0985 §C4.1.3 and §C4.1.3.1.
const EXPECTED_PREIMAGE: &[u8] = &[
    // field 1: chain_id = STRING "cipherocto-mainnet" (18 bytes)
    0, 0, 0, 1, 0, 0, 0, 18, b'c', b'i', b'p', b'h', b'e', b'r', b'o', b'c', b't', b'o', b'-', b'm',
    b'a', b'i', b'n', b'n', b'e', b't',
    // field 2: issuer = STRING "did:octo:tv0985-1-issuer" (24 bytes)
    0, 0, 0, 2, 0, 0, 0, 24, b'd', b'i', b'd', b':', b'o', b'c', b't', b'o', b':', b't', b'v', b'0',
    b'9', b'8', b'5', b'-', b'1', b'-', b'i', b's', b's', b'u', b'e', b'r',
    // field 3: decision = enum tag 5 (PolicyModification)
    0, 0, 0, 3, 5,
    // field 4: payload = struct { field 1 kind u16 0x0001,
    //                            field 2 body BYTES u32_be(0) }
    0, 0, 0, 4, // outer field 4
    0, 0, 0, 1, 0, 1, // payload.kind = 0x0001
    0, 0, 0, 2, 0, 0, 0, 0, // payload.body = empty
    // field 5: governance_model = u16 0x0002
    0, 0, 0, 5, 0, 2, // field 6: quorum_bps = u32 3333
    0, 0, 0, 6, 0, 0, 13, 5, // field 7: approval_bps = u32 6667
    0, 0, 0, 7, 0, 0, 26, 11,
    // field 8: voting_opens_at_millis = u64 1_700_000_000_000
    //          = 0x0000_018b_cfe5_6800
    0, 0, 0, 8, 0, 0, 1, 0x8b, 0xcf, 0xe5, 0x68, 0x00,
    // field 9: voting_closes_at_millis = u64 1_700_086_400_000
    //          = 0x0000_018b_d50b_c400
    0, 0, 0, 9, 0, 0, 1, 0x8b, 0xd5, 0x0b, 0xc4, 0x00,
    // field 10: emergency_authority = enum tag 3 (None)
    0, 0, 0, 10, 3,
];

#[test]
fn tv_0985_1_independent_preimage_matches_implementation() {
    let input = tv_input();

    let independent = independent_preimage(
        "cipherocto-mainnet",
        "did:octo:tv0985-1-issuer",
        5, // PolicyModification
        0x0001,
        &[],
        0x0002, // GovernanceModelId::DAO
        3333,
        6667,
        1_700_000_000_000,
        1_700_086_400_000,
        3, // EmergencyAuthority::None
    );

    assert_eq!(PROPOSAL_ID_DOMAIN, b"cipherocto/governance-proposal-id/v1");
    assert_eq!(PROPOSAL_ID_DOMAIN.len(), 36);

    // Independent encoder agrees with the normative preimage layout.
    assert_eq!(independent, EXPECTED_PREIMAGE);
    // Implementation agrees byte for byte with the independent encoder.
    assert_eq!(proposal_id_preimage(&input), independent);
}

/// TV-0985-1 expected digest, pinned from the independent encoder above:
/// BLAKE3-256(`PROPOSAL_ID_DOMAIN` ‖ `EXPECTED_PREIMAGE`).
const EXPECTED_DIGEST: [u8; 32] = [
    0xe2, 0x32, 0xb2, 0x22, 0xa5, 0x55, 0xb4, 0xcc, 0xa9, 0x3b, 0x53, 0x21, 0x03, 0x4b, 0x23, 0xc4,
    0xb9, 0x5e, 0x63, 0x2f, 0x06, 0xea, 0x45, 0x17, 0x86, 0x04, 0xc9, 0x8d, 0xe8, 0x02, 0xd2, 0x60,
];

const EXPECTED_DIGEST_HEX: &str =
    "e232b222a555b4cca93b5321034b23c4b95e632f06ea45178604c98de802d260";

#[test]
fn tv_0985_1_expected_digest_is_pinned() {
    let input = tv_input();
    let independent = independent_preimage(
        "cipherocto-mainnet",
        "did:octo:tv0985-1-issuer",
        5,
        0x0001,
        &[],
        0x0002,
        3333,
        6667,
        1_700_000_000_000,
        1_700_086_400_000,
        3,
    );
    let digest = independent_digest(&independent);

    assert_eq!(hex(&digest), EXPECTED_DIGEST_HEX);
    assert_eq!(digest, EXPECTED_DIGEST);
    assert_eq!(proposal_id(&input), EXPECTED_DIGEST);
    assert_eq!(proposal_id(&input), digest);
}
