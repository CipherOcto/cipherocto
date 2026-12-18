//! RFC-0981 Rule D3 test vectors TV-0981-3, -4, -5, -6 and -21:
//! a payload kind in `authorization_signature_only_kinds` requires exactly
//! one verifying `Authorization::Signature` and no other authorization entry.

use ed25519_dalek::{Signer, SigningKey};
use octo_protocol::authorization::{
    Authorization, CapabilityToken, Ed25519SignatureBytes, ProofBundle,
};
use octo_protocol::dispatch::{DispatcherConfig, ReferenceDispatcher, ValidationCache};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V2};
use octo_protocol::error::ProtocolError;
use octo_protocol::node::signature_did_from_key;
use octo_protocol::payload_kind::IDENTITY_RESOLVE;
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;
use octo_time::wall::ManualClock;

const LOCAL_NODE_ID: [u8; 32] = [0x01; 32];
const NOW: u64 = 1_735_689_600_000;

/// A dispatcher that serves `IDENTITY_RESOLVE` and lists it in D3's
/// signature-only set.
fn strict_dispatcher() -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(NOW)),
        DispatcherConfig {
            max_ttl_secs: 3600,
            served_kinds: vec![IDENTITY_RESOLVE],
            authorization_signature_only_kinds: vec![IDENTITY_RESOLVE],
            broadcast_admitted_kinds: Vec::new(),
            broadcast_admission_enabled: false,
            node_id: Some(LOCAL_NODE_ID),
        },
    )
}

fn sk() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

fn from_did() -> octo_ident::WireDid {
    signature_did_from_key(&sk().verifying_key().to_bytes())
}

/// Build a signed envelope of `IDENTITY_RESOLVE` with the given authorization
/// vector. `with_signature` adds one valid signature to the vector first.
fn envelope_with(nonce: [u8; 32], mut authorization: Vec<Authorization>) -> NodeEnvelope {
    let payload = vec![0x01, 0x02, 0x03];
    let mut env = NodeEnvelope::build(
        from_did(),
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        payload.clone(),
        vec![],
        nonce,
        NOW + 60_000,
        VERSION_TAG_V2,
    )
    .expect("envelope");
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    let signature = Authorization::Signature {
        signer_did: from_did(),
        sig: Ed25519SignatureBytes::from_signature(&sk().sign(&preimage)),
    };
    if authorization.is_empty() {
        authorization.push(signature);
    } else {
        authorization.insert(0, signature);
    }
    env.authorization = authorization;
    env
}

fn signature_only(nonce: [u8; 32]) -> NodeEnvelope {
    let payload = vec![0x01, 0x02, 0x03];
    let mut env = NodeEnvelope::build(
        from_did(),
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        payload.clone(),
        vec![],
        nonce,
        NOW + 60_000,
        VERSION_TAG_V2,
    )
    .expect("envelope");
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    env.authorization = vec![Authorization::Signature {
        signer_did: from_did(),
        sig: Ed25519SignatureBytes::from_signature(&sk().sign(&preimage)),
    }];
    env
}

/// TV-0981-3 — an empty authorization vector is refused `AuthorizationFailed`.
#[test]
fn tv_0981_3_empty_authorization_is_refused() {
    let env = envelope_with([0x03; 32], vec![]);
    // Strip the signature to make the vector truly empty.
    let mut env = env;
    env.authorization.clear();
    let err = strict_dispatcher()
        .admit(&env)
        .expect_err("empty authorization must be refused");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
}

/// TV-0981-4 — one valid `Signature` plus a `Capability` is refused
/// `AuthorizationFailed`.
#[test]
fn tv_0981_4_signature_plus_capability_is_refused() {
    let env = envelope_with(
        [0x04; 32],
        vec![Authorization::Capability(CapabilityToken::from_bytes(
            vec![0xab; 32],
        ))],
    );
    assert_eq!(env.authorization.len(), 2);
    let err = strict_dispatcher()
        .admit(&env)
        .expect_err("signature + capability must be refused");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
}

/// TV-0981-5 — two `Signature` entries are refused `AuthorizationFailed`.
#[test]
fn tv_0981_5_two_signatures_are_refused() {
    let single = signature_only([0x05; 32]);
    let mut env = single.clone();
    let duplicate = env.authorization[0].clone();
    env.authorization.push(duplicate);
    assert_eq!(env.authorization.len(), 2);
    let err = strict_dispatcher()
        .admit(&env)
        .expect_err("two signatures must be refused");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
}

/// TV-0981-6 — only a `Proof` is refused `AuthorizationFailed`.
#[test]
fn tv_0981_6_proof_only_is_refused() {
    let mut env = signature_only([0x06; 32]);
    env.authorization = vec![Authorization::Proof(ProofBundle::from_bytes(vec![
        0xcd;
        64
    ]))];
    let err = strict_dispatcher()
        .admit(&env)
        .expect_err("proof-only must be refused");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
}

/// TV-0981-21 — exactly one verifying `Signature` and nothing else is
/// admitted.
#[test]
fn tv_0981_21_exactly_one_verifying_signature_is_admitted() {
    let env = signature_only([0x21; 32]);
    assert_eq!(env.authorization.len(), 1);
    strict_dispatcher()
        .admit(&env)
        .expect("exactly one verifying signature is admitted");
}
