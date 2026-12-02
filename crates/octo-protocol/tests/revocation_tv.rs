// Copyright 2025 CipherOcto Contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The revocation authority's **byte-exact fixture**.
//!
//! One signed revocation record, committed as bytes, checked by both trees.
//!
//! - The cipherocto tree asserts that these bytes are what a signed record
//!   encodes to, and that the record they carry passes the check.
//! - The substrate asserts that its own copy of these bytes is the bytes the
//!   shared crate publishes, and that a row carrying them is accepted while a
//!   row carrying a tampered copy is refused.
//!
//! A change to the encoding therefore breaks **both** trees at once, and the
//! fixture has to be regenerated on both sides deliberately. That is the whole
//! point of pinning it: two encodings would look exactly like a forgery.
//!
//! See RFC-0978 §The requirements, R18, and RFC-0957-A2 Rule R6.

use std::path::PathBuf;

use octo_protocol::revocation::{verify_authority_bytes, REVOCATION_TV_FIXTURE};

/// The committed fixture: the hex of one signed revocation record.
const FIXTURE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/revocation_tv_0957a2.hex"
);

fn committed_fixture() -> Vec<u8> {
    let path = PathBuf::from(FIXTURE_PATH);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("the fixture must be readable at {}: {e}", path.display()));
    let hex: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(!hex.is_empty(), "the fixture must not be empty");
    hex::decode(&hex).unwrap_or_else(|e| panic!("the fixture must be hex: {e}"))
}

#[test]
fn the_shared_crate_publishes_the_committed_bytes() {
    assert_eq!(
        committed_fixture(),
        REVOCATION_TV_FIXTURE,
        "the shared crate's fixture and the committed fixture must be the same bytes"
    );
}

#[test]
fn the_committed_bytes_pass_the_check() {
    verify_authority_bytes(&committed_fixture())
        .expect("the committed fixture is a signed record, so it must pass the check");
}

#[test]
fn a_tampered_copy_is_refused() {
    let mut bytes = committed_fixture();
    // The capability being revoked is the first field's value. Its bytes
    // start after the field id and the length prefix, so the tamper lands
    // on the hash itself and not on the encoding around it: changing it
    // changes the signed bytes, so the signature no longer covers them.
    bytes[8] ^= 0xff;
    let err = verify_authority_bytes(&bytes)
        .expect_err("a tampered record must be refused, not accepted");
    assert!(
        err.to_string().contains("authoriz"),
        "the refusal must name the authority, got: {err}"
    );
}
