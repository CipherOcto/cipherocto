//! RFC-0876 §Test Vectors TV-0876-1 … TV-0876-10 — the named request
//! recipient.
//!
//! A request may name its recipient by the canonical DID that node derives
//! from its own node id (RFC-0876 Rule G5.18). The receiver compares the
//! slot's **raw bytes** with its own canonical DID, and the named form is
//! **request-only**.

// These integration tests exercise the substrate's test-only dispatcher helpers
// (`DispatcherConfig::permissive`, `test_dispatcher`, `test_dispatcher_for`),
// which RFC-0875 §Implementation Phases, Phase 1 marks as deprecated
// test-only helpers.
#![allow(deprecated)]


use ed25519_dalek::{Signer, SigningKey};
use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
use octo_protocol::dispatch::{
    DispatcherConfig, EnvelopeDispatcher, ReferenceDispatcher, ValidationCache,
};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V2};
use octo_protocol::error::ProtocolError;
use octo_protocol::node::{canonical_did_from_key, signature_did_from_key};
use octo_protocol::payload_kind::{IDENTITY_RESOLVE, IDENTITY_RESOLVE_RESPONSE};
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;
use octo_protocol::time::MockClock;

/// The node the dispatcher under test stands in for.
const LOCAL_NODE_ID: [u8; 32] = [0x01; 32];

/// The receiver's "now", in unix milliseconds.
const NOW: u64 = 1_735_689_600_000;

/// A dispatcher that serves every payload kind and admits envelopes addressed
/// to `LOCAL_NODE_ID` (or to its canonical DID).
fn dispatcher() -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(MockClock::new(NOW)),
        DispatcherConfig::permissive().with_node_id(LOCAL_NODE_ID),
    )
}

/// A signed request addressed to `to`.
fn signed_request(
    to: RecipientRef,
    kind: octo_protocol::payload_kind::PayloadKindId,
) -> NodeEnvelope {
    let seed = [42u8; 32];
    let sk = SigningKey::from_bytes(&seed);
    let from_did = signature_did_from_key(&sk.verifying_key().to_bytes());
    let payload = vec![0x01, 0x02, 0x03];
    let mut env = NodeEnvelope::build(
        from_did.clone(),
        to,
        kind,
        payload.clone(),
        vec![],
        [0x31; 32],
        NOW + 60_000,
        VERSION_TAG_V2,
    )
    .expect("envelope");
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    env.authorization = vec![Authorization::Signature {
        signer_did: from_did,
        sig: Ed25519SignatureBytes::from_signature(&sk.sign(&preimage)),
    }];
    env
}

/// TV-0876-1 — a named request naming this node is dispatched.
#[test]
fn tv_0876_1_a_named_request_naming_this_node_is_dispatched() {
    let named = canonical_did_from_key(&LOCAL_NODE_ID);
    let env = signed_request(RecipientRef::Named(named), IDENTITY_RESOLVE);
    let out = dispatcher().dispatch(&env).expect("named request");
    assert_eq!(
        out.response_payload.as_deref(),
        Some(&[0x01, 0x02, 0x03][..])
    );
}

/// TV-0876-2 — a named request naming another node is refused.
#[test]
fn tv_0876_2_a_named_request_naming_another_node_is_refused() {
    let other = canonical_did_from_key(&[0x02; 32]);
    let env = signed_request(RecipientRef::Named(other), IDENTITY_RESOLVE);
    let err = dispatcher().dispatch(&env).expect_err("another node");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0876-3 — a named response is refused.
///
/// The named form is request-only: a response is addressed to
/// `RecipientRef::Direct` of the requester's node id.
#[test]
fn tv_0876_3_a_named_response_is_refused() {
    let named = canonical_did_from_key(&LOCAL_NODE_ID);
    let env = signed_request(RecipientRef::Named(named), IDENTITY_RESOLVE_RESPONSE);
    let err = dispatcher().dispatch(&env).expect_err("named response");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0876-4 — a `Direct`-addressed request naming this node is still
/// accepted.
#[test]
fn tv_0876_4_a_direct_addressed_request_is_still_accepted() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), IDENTITY_RESOLVE);
    dispatcher().dispatch(&env).expect("direct request");
}

/// TV-0876-5 — the derived canonical DID equals the producer's.
///
/// The receiver derives its canonical DID from its own node id; the derived
/// value is the one the identity substrate's producer returns.
#[test]
fn tv_0876_5_the_derived_canonical_did_equals_the_producers() {
    assert_eq!(
        canonical_did_from_key(&LOCAL_NODE_ID),
        octo_ident::canonical_did_from_key(&LOCAL_NODE_ID),
        "the substrate's derivation is the identity substrate's producer"
    );
}

/// TV-0876-6 — a signature-form named slot is refused, with a shape-agnostic
/// diagnostic.
///
/// The canonical form and the signature form are syntactically identical, so
/// the receiver cannot name the form it was given: the diagnostic names the
/// **expected canonical DID** and stops there (RFC-0873 Rule F8).
#[test]
fn tv_0876_6_a_signature_form_named_slot_is_refused_shape_agnostically() {
    let signature_form = signature_did_from_key(&LOCAL_NODE_ID);
    let env = signed_request(RecipientRef::Named(signature_form), IDENTITY_RESOLVE);
    let err = dispatcher().dispatch(&env).expect_err("signature form");
    let ProtocolError::InvalidRecipient(message) = err else {
        panic!("expected InvalidRecipient; got {err:?}");
    };
    let expected = canonical_did_from_key(&LOCAL_NODE_ID);
    assert!(
        message.contains(&expected.as_str()[..24]),
        "the diagnostic names the expected canonical DID: {message}"
    );
    assert!(
        !message.contains("signature form"),
        "the diagnostic does not name a form it cannot know: {message}"
    );
}

/// TV-0876-7 — a retired spelling in a named slot is refused by name.
///
/// The retired base32 spelling is refused **before** any comparison, and the
/// diagnostic names the retired form.
#[test]
fn tv_0876_7_a_retired_spelling_in_a_named_slot_is_refused_by_name() {
    // `did:octo:b` + 52 characters of the RFC 4648 §6 lowercase alphabet,
    // terminal character `q` — the retired base32 shape.
    let retired = format!("did:octo:b{}q", "a".repeat(51));
    assert_eq!(retired.len(), 62);
    let env = signed_request(
        RecipientRef::Named(octo_ident::WireDid::new(retired.clone())),
        IDENTITY_RESOLVE,
    );
    let err = dispatcher().dispatch(&env).expect_err("retired spelling");
    let ProtocolError::InvalidRecipient(message) = err else {
        panic!("expected InvalidRecipient; got {err:?}");
    };
    assert!(
        message.contains("retired base32 spelling"),
        "the diagnostic names the retired form: {message}"
    );
}

/// TV-0876-8 — a `Domain` slot is still refused (unchanged by RFC-0876).
#[test]
fn tv_0876_8_a_domain_slot_is_still_refused() {
    let domain = canonical_did_from_key(&LOCAL_NODE_ID);
    let env = signed_request(RecipientRef::Named(domain.clone()), IDENTITY_RESOLVE);
    // The named form is admitted …
    dispatcher()
        .dispatch(&env)
        .expect("the named form naming this node is admitted");
    // … and the domain form is not.
    let domain_env = signed_request(RecipientRef::Domain(domain), IDENTITY_RESOLVE);
    let err = dispatcher()
        .dispatch(&domain_env)
        .expect_err("domain recipient");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0876-10 — a legacy-hex spelling of this node's own key is refused.
///
/// The vocabulary **reads** the legacy hex forms, but this boundary is
/// migrated, so the retired spelling is refused (RFC-0874's amended Rule F3).
#[test]
fn tv_0876_10_a_legacy_hex_spelling_is_refused() {
    let legacy = format!("did:octo:0x{}", hex::encode(LOCAL_NODE_ID));
    let env = signed_request(
        RecipientRef::Named(octo_ident::WireDid::new(legacy)),
        IDENTITY_RESOLVE,
    );
    let err = dispatcher()
        .dispatch(&env)
        .expect_err("legacy hex spelling");
    let ProtocolError::InvalidRecipient(message) = err else {
        panic!("expected InvalidRecipient; got {err:?}");
    };
    assert!(
        message.contains("retired legacy hex spelling"),
        "the diagnostic names the retired form: {message}"
    );
}
