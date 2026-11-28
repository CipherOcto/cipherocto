//! RFC-0976 TV-0976-6 — the proof body is **byte-exact**.
//!
//! The body's bytes are pinned, not merely its properties. A vector that
//! pins the properties lets a second implementation that "also uses DCS"
//! but orders its fields differently pass; a vector that pins the bytes
//! does not.
//!
//! The vector's inputs are:
//!
//! - the public key `00 01 02 … 1f`
//! - the purpose `octo/test/vector`, derived under RFC-0976's purpose
//!   namespace
//! - the context digest `00 01 02 … 1f`
//! - the algorithm `octo/test/algorithm`
//!
//! and the expected body is the hex below, 210 bytes. It was produced by
//! this implementation and pinned here; a second implementation that
//! follows RFC-0976 §The canonical body produces the same bytes, and one
//! that does not fails here rather than in production.

use octo_ident::{
    identity_proof_body, AlgorithmId, DerivedIdentity, ProofContext, ProofPurpose,
};

/// The byte-exact expected body.
const EXPECTED_BODY_HEX: &str = concat!(
    // the domain separator, 28 bytes
    "6369706865726f63746f2f6964656e746974792d70726f6f662f7631",
    // the algorithm id, 16 bytes — the algorithm is IN the signed bytes
    "e002bc6ee1595109a02d1ffe73d05336",
    // field 0: the field index
    "00000000",
    // field 0: the length prefix
    "00000010",
    // field 0: the purpose, raw 16 bytes
    "81f09fbad7ef5cbcbc9a59752b194711",
    // field 1: the field index
    "00000001",
    // field 1: the length prefix
    "00000020",
    // field 1: the context digest
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    // field 2: the field index
    "00000002",
    // field 2: the length prefix
    "00000036",
    // field 2: the derived canonical DID
    "6469643a6f63746f3a7a394d4e716574434c527765364337473345634d475061545677775336326e48525631566b6764395972477873",
    // field 3: the field index
    "00000003",
    // field 3: the length prefix
    "00000020",
    // field 3: the holder's public key
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
);

fn vector_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = i as u8;
    }
    key
}

#[test]
fn tv_0976_6_the_proof_body_is_byte_exact() {
    let identity = DerivedIdentity::from_public_key(vector_key());
    let purpose = ProofPurpose::derive("octo/test/vector");
    let context = ProofContext::new((0u8..32).collect());
    let algorithm = AlgorithmId::derive("octo/test/algorithm");

    let body = identity_proof_body(&purpose, &context, &identity, algorithm);
    assert_eq!(
        hex::encode(&body),
        EXPECTED_BODY_HEX,
        "the proof body's bytes changed — RFC-0976 TV-0976-6 pins them"
    );
    assert_eq!(body.len(), 210);
}

/// The vector's own inputs are pinned too, so a change to a derivation
/// namespace is caught here rather than being read as a body change.
#[test]
fn tv_0976_6_the_vector_inputs_are_pinned() {
    assert_eq!(
        ProofPurpose::derive("octo/test/vector").to_string(),
        "81f09fba-d7ef-5cbc-bc9a-59752b194711"
    );
    assert_eq!(
        DerivedIdentity::from_public_key(vector_key())
            .did()
            .as_str(),
        "did:octo:z9MNqetCLRwe6C7G3EcMGPaTVwwS62nHRV1Vkgd9YrGxs"
    );
}
