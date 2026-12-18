//! RFC-0875 §Test Vectors TV-0875-1 … TV-0875-14 — the acceptance check set.
//!
//! The check set is exposed as `ReferenceDispatcher::admit` (RFC-0875 Rule
//! G5.9). Every vector below names the vector it implements.
//!
//! The fixture contract (RFC-0875 §Implementation Phases, Phase 2) is: a
//! fixture is addressed `RecipientRef::Direct(the node's own node id)`, or
//! `RecipientRef::Named(the node's own canonical DID)` on a request
//! (RFC-0876 Rule G5.18); it carries a live expiry within the TTL ceiling;
//! and it carries at least one authorization, including an
//! `Authorization::Signature` that verifies under the fixture's key.

// These integration tests exercise the substrate's test-only dispatcher helpers
// (`DispatcherConfig::permissive`, `test_dispatcher`, `test_dispatcher_for`),
// which RFC-0875 §Implementation Phases, Phase 1 marks as deprecated
// test-only helpers.
#![allow(deprecated)]

use ed25519_dalek::{Signer, SigningKey};
use octo_protocol::authorization::{Authorization, CapabilityToken, Ed25519SignatureBytes};
use octo_protocol::dispatch::{
    DispatcherConfig, EnvelopeDispatcher, ReferenceDispatcher, ValidationCache,
    MAX_SEEN_ENVELOPE_IDS,
};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V1, VERSION_TAG_V2};
use octo_protocol::error::ProtocolError;
use octo_protocol::node::signature_did_from_key;
use octo_protocol::payload_kind::{IDENTITY_RESOLVE, WALLET_MINT_CAPABILITY};
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;
use octo_time::wall::ManualClock;

/// The node the dispatcher under test stands in for.
const LOCAL_NODE_ID: [u8; 32] = [0x01; 32];

/// The receiver's "now", in unix milliseconds.
const NOW: u64 = 1_735_689_600_000;

/// A dispatcher that serves every payload kind and admits envelopes
/// addressed to `LOCAL_NODE_ID`.
fn dispatcher() -> ReferenceDispatcher {
    dispatcher_for(LOCAL_NODE_ID)
}

/// A dispatcher that stands in for the node whose id is `node_id`.
fn dispatcher_for(node_id: [u8; 32]) -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(NOW)),
        DispatcherConfig::permissive().with_node_id(node_id),
    )
}

/// A signed request addressed to `to`, with a live expiry.
fn signed_request(to: RecipientRef, nonce: [u8; 32]) -> NodeEnvelope {
    signed_request_with(
        to,
        IDENTITY_RESOLVE,
        vec![0x01, 0x02, 0x03],
        nonce,
        NOW + 60_000,
    )
}

/// A signed request with every field the vector needs.
fn signed_request_with(
    to: RecipientRef,
    kind: octo_protocol::payload_kind::PayloadKindId,
    payload: Vec<u8>,
    nonce: [u8; 32],
    expires_at_unix_ms: u64,
) -> NodeEnvelope {
    let seed = [42u8; 32];
    let sk = SigningKey::from_bytes(&seed);
    let from_did = signature_did_from_key(&sk.verifying_key().to_bytes());
    let mut env = NodeEnvelope::build(
        from_did.clone(),
        to,
        kind,
        payload.clone(),
        vec![],
        nonce,
        expires_at_unix_ms,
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

/// TV-0875-1 — `admit()` refuses an expired envelope.
///
/// `now = T; envelope.expires_at_unix_ms = T - 1` → `Err(Expired { .. })`.
#[test]
fn tv_0875_1_admit_refuses_an_expired_envelope() {
    let env = signed_request_with(
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x01],
        [0x11; 32],
        NOW - 1,
    );
    let err = dispatcher().admit(&env).expect_err("expired envelope");
    assert!(matches!(err, ProtocolError::Expired { .. }), "got {err:?}");
}

/// TV-0875-2 — `admit()` refuses an envelope above the TTL ceiling.
///
/// `expires_at_unix_ms = T + (max_ttl_secs + 1) * 1000` →
/// `Err(TtlCeilingExceeded { .. })`.
#[test]
fn tv_0875_2_admit_refuses_an_envelope_above_the_ttl_ceiling() {
    let env = signed_request_with(
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x01],
        [0x12; 32],
        NOW + (3600 + 1) * 1000,
    );
    let err = dispatcher().admit(&env).expect_err("TTL ceiling");
    assert!(
        matches!(err, ProtocolError::TtlCeilingExceeded { .. }),
        "got {err:?}"
    );
}

/// TV-0875-3 — `admit()` refuses an envelope addressed to another node.
#[test]
fn tv_0875_3_admit_refuses_an_envelope_addressed_to_another_node() {
    let env = signed_request(RecipientRef::Direct([0x02; 32]), [0x13; 32]);
    let err = dispatcher().admit(&env).expect_err("wrong recipient");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0875-4 — `admit()` refuses a broadcast envelope, and a domain envelope.
#[test]
fn tv_0875_4_admit_refuses_a_broadcast_and_a_domain_envelope() {
    let broadcast = signed_request(RecipientRef::Broadcast, [0x14; 32]);
    let err = dispatcher().admit(&broadcast).expect_err("broadcast");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );

    let domain = signed_request(
        RecipientRef::Domain(octo_ident::WireDid::new(
            "did:octo:z6QsppGZb8x1nF3vJ9kLpQrS7tUvWxYz2aBcDeFgHiJk".to_owned(),
        )),
        [0x15; 32],
    );
    let err = dispatcher().admit(&domain).expect_err("domain");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0875-4a — `admit()` refuses an envelope when the receiver has no node id.
///
/// RFC-0875 Rule G5.12: a receiver with no node id refuses every inbound
/// envelope, and the `Named` branch is never reached in that state.
#[test]
fn tv_0875_4a_admit_refuses_an_envelope_when_the_receiver_has_no_node_id() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x16; 32]);
    let no_node_id = ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(NOW)),
        DispatcherConfig::permissive(),
    );
    let err = no_node_id.admit(&env).expect_err("no node id");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV-0875-5 — `admit()` refuses a payload kind the node does not serve.
#[test]
fn tv_0875_5_admit_refuses_an_unserved_payload_kind() {
    let env = signed_request_with(
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x01],
        [0x17; 32],
        NOW + 60_000,
    );
    let wallet_only = ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(NOW)),
        DispatcherConfig {
            max_ttl_secs: 3600,
            served_kinds: vec![WALLET_MINT_CAPABILITY],
            node_id: Some(LOCAL_NODE_ID),
            // RFC-0981 D3: supplied at construction; empty keeps G5.10.
            authorization_signature_only_kinds: Vec::new(),
            broadcast_admitted_kinds: Vec::new(),
            broadcast_admission_enabled: false,
        },
    );
    let err = wallet_only.admit(&env).expect_err("unserved kind");
    assert!(
        matches!(err, ProtocolError::UnknownPayloadKind(_)),
        "got {err:?}"
    );
}

/// TV-0875-6 — `admit()` refuses a replayed envelope id.
#[test]
fn tv_0875_6_admit_refuses_a_replayed_envelope_id() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x18; 32]);
    let dispatcher = dispatcher();
    dispatcher.admit(&env).expect("first admission");
    let err = dispatcher.admit(&env).expect_err("replay");
    match err {
        ProtocolError::ReplayDetected(id) => assert_eq!(id, env.envelope_id),
        other => panic!("expected ReplayDetected; got {other:?}"),
    }
}

/// TV-0875-7 — `admit()` refuses a reused `(from_did, nonce)` pair under a
/// fresh envelope id.
#[test]
fn tv_0875_7_admit_refuses_a_reused_nonce_under_a_fresh_envelope_id() {
    let dispatcher = dispatcher();
    let env1 = signed_request_with(
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x01, 0x02, 0x03],
        [0x19; 32],
        NOW + 60_000,
    );
    dispatcher.admit(&env1).expect("first admission");
    // A different payload gives a different envelope id, so the nonce check
    // is the one that fires.
    let env2 = signed_request_with(
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x0a, 0x0b, 0x0c],
        [0x19; 32],
        NOW + 60_000,
    );
    assert_ne!(env1.envelope_id, env2.envelope_id);
    let err = dispatcher.admit(&env2).expect_err("nonce reuse");
    assert!(
        matches!(err, ProtocolError::NonceReuse { .. }),
        "got {err:?}"
    );
}

/// TV-0875-8 — `admit()` refuses a forged signature and does not consume the
/// envelope id.
#[test]
fn tv_0875_8_admit_refuses_a_forged_signature_without_consuming_the_id() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x1a; 32]);
    let mut forged = env.clone();
    // Sign the same preimage with a DIFFERENT key.
    let other_sk = SigningKey::from_bytes(&[7u8; 32]);
    let preimage = signature_preimage(
        &forged.envelope_id,
        forged.from_did.as_str(),
        &forged.payload,
    );
    forged.authorization = vec![Authorization::Signature {
        signer_did: forged.from_did.clone(),
        sig: Ed25519SignatureBytes::from_signature(&other_sk.sign(&preimage)),
    }];
    let dispatcher = dispatcher();
    let err = dispatcher.admit(&forged).expect_err("forged signature");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
    // The reservation was rolled back, so the envelope id is still
    // admissible and the correctly signed copy is accepted.
    dispatcher.admit(&env).expect("the good copy is admitted");
}

/// TV-0875-9 — `admit()` accepts a well-formed, live, correctly-addressed
/// envelope.
#[test]
fn tv_0875_9_admit_accepts_a_well_formed_envelope() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x1b; 32]);
    dispatcher().admit(&env).expect("well-formed envelope");
}

/// TV-0875-10 — the replay reservation is atomic: concurrent duplicates admit
/// exactly one.
///
/// Two threads call `admit` on the **same** envelope; exactly one succeeds and
/// the other is refused with `ReplayDetected` (RFC-0875 Rule G5.15).
#[test]
fn tv_0875_10_the_replay_reservation_is_atomic() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x1c; 32]);
    let dispatcher = dispatcher();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| dispatcher.admit(&env));
        let second = scope.spawn(|| dispatcher.admit(&env));
        let first = first.join().expect("first thread");
        let second = second.join().expect("second thread");
        let admitted = usize::from(first.is_ok()) + usize::from(second.is_ok());
        assert_eq!(admitted, 1, "exactly one copy may be admitted");
        let refused = first.err().or(second.err());
        assert!(
            matches!(refused, Some(ProtocolError::ReplayDetected(_))),
            "the loser is refused as a replay: {refused:?}"
        );
    });
}

/// TV-0875-11 — `admit()` refuses a pre-cutover wire version.
#[test]
fn tv_0875_11_admit_refuses_a_pre_cutover_wire_version() {
    let seed = [42u8; 32];
    let sk = SigningKey::from_bytes(&seed);
    let from_did = signature_did_from_key(&sk.verifying_key().to_bytes());
    let mut env = NodeEnvelope::build(
        from_did.clone(),
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        vec![0x01],
        vec![],
        [0x1d; 32],
        NOW + 60_000,
        VERSION_TAG_V1,
    )
    .expect("envelope");
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &env.payload);
    env.authorization = vec![Authorization::Signature {
        signer_did: from_did,
        sig: Ed25519SignatureBytes::from_signature(&sk.sign(&preimage)),
    }];
    let err = dispatcher().admit(&env).expect_err("pre-cutover version");
    assert!(
        matches!(err, ProtocolError::UnsupportedVersion(_)),
        "got {err:?}"
    );
}

/// TV-0875-12 — a capability-only envelope is admitted (and is **not**
/// authenticated by this check set).
///
/// RFC-0875 Rule G5.10: check 10 verifies signatures only. The consuming
/// handler must verify the capability itself (RFC-0957).
#[test]
fn tv_0875_12_a_capability_only_envelope_is_admitted() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x1e; 32]);
    let mut capability_only = env.clone();
    capability_only.authorization = vec![Authorization::Capability(CapabilityToken::from_bytes(
        vec![0xc0, 0xff, 0xee, 0xca, 0xfe],
    ))];
    dispatcher()
        .admit(&capability_only)
        .expect("a capability-only envelope is admitted");
}

/// TV-0875-13 — `admit()` refuses an envelope with an empty authorization
/// vector.
#[test]
fn tv_0875_13_admit_refuses_an_empty_authorization_vector() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x1f; 32]);
    let mut stripped = env.clone();
    stripped.authorization.clear();
    let err = dispatcher()
        .admit(&stripped)
        .expect_err("empty authorization");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
}

/// TV-0875-14 — an authorization-stripped copy of a captured envelope is
/// refused, and the envelope id it reserved is released.
///
/// The stripped copy carries the original's envelope id and nonce, because
/// `compute_envelope_id` clears the authorization before hashing.
#[test]
fn tv_0875_14_an_authorization_stripped_copy_is_refused_and_the_id_is_released() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x20; 32]);
    let mut stripped = env.clone();
    stripped.authorization.clear();
    assert_eq!(stripped.envelope_id, env.envelope_id);
    assert_eq!(stripped.nonce, env.nonce);

    let dispatcher = dispatcher();
    let err = dispatcher.admit(&stripped).expect_err("stripped copy");
    assert!(
        matches!(err, ProtocolError::AuthorizationFailed(_)),
        "got {err:?}"
    );
    // The rollback freed the id, so the legitimate signed copy is admitted.
    dispatcher
        .admit(&env)
        .expect("the legitimate copy is admitted");
}

/// The check set is what `dispatch` runs, and `dispatch` is `admit` followed
/// by the echo handler (RFC-0875 §Algorithms, "the admission step as an
/// additive API").
#[test]
fn tv_0875_dispatch_is_admit_plus_the_echo_handler() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x21; 32]);
    let out = dispatcher()
        .dispatch(&env)
        .expect("a well-formed envelope is dispatched");
    assert_eq!(
        out.response_payload.as_deref(),
        Some(&[0x01, 0x02, 0x03][..])
    );
    assert_eq!(out.response_payload_kind, Some(IDENTITY_RESOLVE));
}

/// Check 1b — `admit()` refuses an envelope whose `envelope_id` is not the id
/// its own fields derive.
///
/// Before this check the dispatcher used `envelope_id` as an opaque seen-set
/// key and as the signature preimage input, and never recomputed it. So the
/// signature covered a **claimed** digest and every field the id commits to —
/// `nonce`, `expires_at_unix_ms`, `to_node_id`, `payload_kind`, `version_tag`,
/// the payload — was unauthenticated. `DeterministicEnvelope`, the DOT
/// transport envelope, has always recomputed `derive_envelope_id` before
/// verifying; this is the `NodeEnvelope` path's equivalent.
#[test]
fn check_1b_admit_refuses_an_envelope_whose_id_does_not_match_its_fields() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x31; 32]);
    // Sanity: the untouched envelope is admitted, so the refusal below is
    // caused by the mutation and not by the fixture.
    dispatcher()
        .admit(&env)
        .expect("an untouched envelope is admitted");

    let mut mutated = env.clone();
    mutated.payload = vec![0xFF, 0xFF];
    let err = dispatcher().admit(&mutated).expect_err("mutated payload");
    assert!(
        matches!(err, ProtocolError::EnvelopeIdMismatch { .. }),
        "got {err:?}"
    );
}

/// Check 1b — a captured signed envelope cannot be re-addressed.
///
/// The signature still verifies under the original key; only the id
/// recomputation catches it.
#[test]
fn check_1b_admit_refuses_a_readdressed_envelope() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x32; 32]);
    let mut mutated = env.clone();
    mutated.to_node_id = RecipientRef::Direct([0x09; 32]);
    let err = dispatcher().admit(&mutated).expect_err("re-addressed");
    assert!(
        matches!(err, ProtocolError::EnvelopeIdMismatch { .. }),
        "got {err:?}"
    );
}

/// Check 1b — a captured signed envelope cannot be re-kinded.
#[test]
fn check_1b_admit_refuses_a_rekinded_envelope() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x33; 32]);
    let mut mutated = env.clone();
    mutated.payload_kind = WALLET_MINT_CAPABILITY;
    let err = dispatcher().admit(&mutated).expect_err("re-kinded");
    assert!(
        matches!(err, ProtocolError::EnvelopeIdMismatch { .. }),
        "got {err:?}"
    );
}

/// Check 1b — a captured signed envelope cannot have its expiry extended.
#[test]
fn check_1b_admit_refuses_an_envelope_with_a_rewritten_expiry() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x34; 32]);
    let mut mutated = env.clone();
    mutated.expires_at_unix_ms = NOW + 120_000;
    let err = dispatcher().admit(&mutated).expect_err("rewritten expiry");
    assert!(
        matches!(err, ProtocolError::EnvelopeIdMismatch { .. }),
        "got {err:?}"
    );
}

/// Check 1b — the refusal happens **before** the replay reservation, so a
/// forged id never occupies a seen-set slot.
#[test]
fn check_1b_refuses_before_the_id_is_reserved() {
    let env = signed_request(RecipientRef::Direct(LOCAL_NODE_ID), [0x35; 32]);
    let mut mutated = env.clone();
    mutated.payload = vec![0xAB];
    let dispatcher = dispatcher();
    dispatcher.admit(&mutated).expect_err("mismatched id");
    // The untouched envelope still admits, so the forged one consumed nothing.
    dispatcher
        .admit(&env)
        .expect("the forged id reserved no slot");
}

/// The seen-id set is bounded. It used to grow without bound — `evict_expired`
/// called `retain(|_| true)`, a no-op — so a receiver that answers one request
/// per response envelope grew it by one entry per message for the process
/// lifetime.
#[test]
fn the_seen_id_set_is_bounded_and_evicts_oldest_first() {
    let mut cache = ValidationCache::new();
    let overflow = 8;
    for i in 0..(MAX_SEEN_ENVELOPE_IDS + overflow) {
        let mut id = [0u8; 32];
        id[0..8].copy_from_slice(&(i as u64).to_be_bytes());
        cache.record_envelope_id(id, &IDENTITY_RESOLVE);
    }
    // The oldest `overflow` ids are gone and the newest is held.
    for i in 0..overflow {
        let mut id = [0u8; 32];
        id[0..8].copy_from_slice(&(i as u64).to_be_bytes());
        assert!(
            !cache.has_envelope_id(&id, &IDENTITY_RESOLVE),
            "id {i} should be evicted"
        );
    }
    let mut newest = [0u8; 32];
    newest[0..8].copy_from_slice(&((MAX_SEEN_ENVELOPE_IDS + overflow - 1) as u64).to_be_bytes());
    assert!(cache.has_envelope_id(&newest, &IDENTITY_RESOLVE));
}
