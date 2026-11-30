//! The retired base32 spelling is refused at the envelope boundary.
//!
//! RFC-0872's field→form table binds `NodeEnvelope.from_did` to the
//! **signature form** — `did:octo:z` followed by base58btc(public_key) — and
//! the signature is verified against the key recovered from that field. The
//! retired base32 spelling (`did:octo:b` + 52 base32-lowercase-no-padding
//! characters) carries a **hash**, not the key, so an envelope whose
//! `from_did` carries it cannot be verified and its requester's node id
//! cannot be recovered (RFC-0872's A4 reverse).
//!
//! The retired spelling is **distinguishable by shape** (RFC-0874 §A2), so
//! this boundary can refuse it by name: the vocabulary's own retired-form
//! diagnostic is `DidError::LegacyFormExpired` (RFC-0874 §Error Handling),
//! and it reaches the caller as `ProtocolError::InvalidDid`.
//!
//! The RFC-0010 codec still *reads* the retired spelling during its
//! dual-parse window, and rewrites it into the canonical form. The envelope
//! boundary must not inherit that: it has retired the form, so it refuses it
//! before the codec is asked.

use octo_protocol::envelope::NodeEnvelope;
use octo_protocol::error::ProtocolError;
use octo_protocol::payload_kind::IDENTITY_RESOLVE;
use octo_protocol::recipient::RecipientRef;

/// The retired base32 spelling: `did:octo:b` + 52 base32 characters.
///
/// The payload is 52 base32-lowercase-no-padding characters, which is the
/// retired form's shape (RFC-0010 §`parse` step 2). The bytes are not a valid
/// key — the point of the vector is the **prefix**, which is what makes the
/// shape detectable before anything is decoded.
const RETIRED_BASE32_DID: &str =
    "did:octo:baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// `validate_canonical_did` refuses the retired base32 spelling, and the
/// refusal names the retired form rather than reporting a generic shape
/// mismatch.
#[test]
fn validate_canonical_did_refuses_the_retired_base32_spelling() {
    let err = octo_protocol::validate_canonical_did(RETIRED_BASE32_DID)
        .expect_err("the retired base32 spelling must be refused");
    let ProtocolError::InvalidDid(message) = &err else {
        panic!("expected an invalid-DID refusal, got {err:?}");
    };
    assert!(
        message.contains("legacy"),
        "the diagnostic must name the retired form, got: {message}"
    );
}

/// `NodeEnvelope::build` refuses the retired spelling too — the build-time
/// boundary is the one that produces the field, so it is where the retired
/// form must not enter the wire form.
#[test]
fn envelope_build_refuses_the_retired_base32_spelling() {
    // `WireDid::new` is the unvalidated wrapper, so this is how a retired
    // spelling could reach the build path at all.
    let from_did = octo_ident::WireDid::new(RETIRED_BASE32_DID.to_owned());
    let err = NodeEnvelope::build(
        from_did,
        RecipientRef::Direct([0x02; 32]),
        IDENTITY_RESOLVE,
        b"payload".to_vec(),
        Vec::new(),
        [0x01; 32],
        1_735_689_500_000,
        octo_protocol::envelope::VERSION_TAG_V2,
    )
    .expect_err("the retired base32 spelling must be refused");
    let ProtocolError::InvalidDid(message) = &err else {
        panic!("expected an invalid-DID refusal, got {err:?}");
    };
    assert!(
        message.contains("legacy"),
        "the diagnostic must name the retired form, got: {message}"
    );
}

/// The signature form — the one `from_did` is supposed to carry — is still
/// accepted. The refusal above must not over-reach into the live form.
#[test]
fn validate_canonical_did_accepts_the_signature_form() {
    let pk = [0x5a; 32];
    let signature_form = octo_protocol::node::signature_did_from_key(&pk);
    octo_protocol::validate_canonical_did(signature_form.as_str())
        .expect("the signature form must be accepted");
}

/// The canonical form is accepted as well: the two forms are syntactically
/// identical, so the boundary cannot tell them apart and must accept both.
#[test]
fn validate_canonical_did_accepts_the_canonical_form() {
    let pk = [0x5a; 32];
    let canonical = octo_protocol::node::canonical_did_from_key(&pk);
    octo_protocol::validate_canonical_did(canonical.as_str())
        .expect("the canonical form must be accepted");
}
