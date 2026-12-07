//! RFC-0871 §Test Vectors TV7 — Cross-domain envelope (identity resolve from
//! quota node context).
//!
//! Quota node receives a forward request; to authorize the asker, it
//! dispatches `WALLET_RESOLVE_DID` envelope to the wallet node over
//! NodeTransport. The envelope carries the asker's claimed DID as `payload`.
//!
//! Phase 1 shape: payload carries a DID wire string and is echoed back.
//!
//! **What this test does not do:** it does not reach the wallet node. This
//! target has no dependency on `octo-wallet-node`, so `ResolveDIDHandler` is
//! unreachable from here, and the test dispatcher echoes rather than routing.
//! It covers envelope authorization, signing and dispatch — not DID resolution.
//! Resolution is covered at the node boundary in `octo-wallet-node`.
//!
//! **Migrated (RFC-0875 Rule G5.11 as amended by RFC-0876 Rule G5.20).** The
//! envelope in this vector is `RecipientRef::Domain`-addressed, and a domain
//! is a fan-out scope: the recipient rule is single and fail-closed, so a
//! node's envelope path refuses it with `ProtocolError::InvalidRecipient`.
//! The vector's outcome is therefore a refusal — the test asserts the new
//! outcome rather than the old one — and the echo it used to assert is
//! covered by the same file's `Direct`-addressed companion.
//!
//! The doc above previously said this dispatches "to the wallet node over
//! NodeTransport". It does not, and no transport is involved. Recorded rather
//! than quietly reworded, because the overclaim is what let the resolve
//! handler's substitution defect go unexamined.

// These integration tests exercise the substrate's test-only dispatcher helpers
// (`DispatcherConfig::permissive`, `test_dispatcher`, `test_dispatcher_for`),
// which RFC-0875 §Implementation Phases, Phase 1 marks as deprecated
// test-only helpers.
#![allow(deprecated)]

use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;
use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
use octo_protocol::dispatch::{test_dispatcher_for, EnvelopeDispatcher};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V2};
use octo_protocol::error::ProtocolError;
use octo_protocol::payload_kind::WALLET_RESOLVE_DID;
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;

/// The node this dispatcher stands in for (RFC-0875 Rule G5.12: a dispatcher
/// with no node id refuses every inbound envelope).
const LOCAL_NODE_ID: [u8; 32] = [0x01; 32];

/// Build the cross-domain envelope this vector is about.
/// Build a signed envelope for this vector.
///
/// `direct` selects the recipient: `false` is the vector's own
/// `RecipientRef::Domain` form, `true` is `RecipientRef::Direct` to this node.
/// The signature is always computed **after** the recipient is fixed, because
/// `envelope_id` is a commitment to every other field and the signature
/// preimage is built from that id — a sender that signs first and re-addresses
/// afterwards produces an envelope no conforming receiver can admit.
fn signed_envelope(direct: bool) -> (NodeEnvelope, octo_ident::WireDid) {
    // Sender DID (the quota node).
    let sender_seed = [33u8; 32];
    let sender_sk = SigningKey::from_bytes(&sender_seed);
    let sender_pk = sender_sk.verifying_key().to_bytes();
    let sender_did = octo_ident::WireDid::new(format!(
        "did:octo:z{}",
        bs58::encode(&sender_pk).into_string()
    ));

    // The payload is the asker's DID (canonical wire form) to be resolved.
    let asker_seed = [77u8; 32];
    let asker_sk = SigningKey::from_bytes(&asker_seed);
    let asker_pk = asker_sk.verifying_key().to_bytes();
    let asker_did = octo_ident::WireDid::new(format!(
        "did:octo:z{}",
        bs58::encode(&asker_pk).into_string()
    ));
    let payload = asker_did.as_str().as_bytes().to_vec();

    let recipient = if direct {
        RecipientRef::Direct(LOCAL_NODE_ID)
    } else {
        RecipientRef::Domain(asker_did.clone())
    };

    let mut env = NodeEnvelope::build(
        sender_did.clone(),
        recipient,
        WALLET_RESOLVE_DID,
        payload.clone(),
        vec![],
        [0x99; 32],
        1_735_689_600_000,
        VERSION_TAG_V2,
    )
    .unwrap();
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    env.authorization = vec![Authorization::Signature {
        signer_did: sender_did,
        sig: Ed25519SignatureBytes::from_signature(&sender_sk.sign(&preimage)),
    }];

    (env, asker_did)
}

/// TV7 — a `Domain`-addressed envelope is refused by the recipient rule.
///
/// RFC-0875 Rule G5.11 (as amended by RFC-0876 Rule G5.20): the recipient of
/// an inbound envelope is `Direct(this receiver's node id)`, or `Named(this
/// receiver's own canonical DID)` on a request. A domain is a fan-out scope
/// and is refused.
#[test]
fn tv7_cross_domain_envelope_is_refused_by_the_recipient_rule() {
    let (env, _asker_did) = signed_envelope(false);
    let dispatcher = test_dispatcher_for(LOCAL_NODE_ID, 1_735_689_500_000);
    let err = dispatcher
        .dispatch(&env)
        .expect_err("a domain-addressed envelope is not for this node");
    assert!(
        matches!(err, ProtocolError::InvalidRecipient(_)),
        "got {err:?}"
    );
}

/// TV7 — re-addressing a signed envelope is refused by the id recomputation.
///
/// This vector used to assert that the envelope above, re-addressed to this
/// node with `to_node_id` rewritten, was **echoed**. That assertion encoded the
/// defect: `envelope_id` is a commitment to every other field, and a receiver
/// that never recomputes it verifies a signature over a **claimed** digest, so
/// a captured signed envelope could be re-addressed and still pass the whole
/// check set. Check 1b now recomputes the id and refuses the mismatch, which is
/// the behaviour `DeterministicEnvelope` has always had on the DOT path.
#[test]
fn tv7_readdressed_envelope_is_refused_by_the_id_recomputation() {
    let (mut env, _asker_did) = signed_envelope(false);
    env.to_node_id = RecipientRef::Direct(LOCAL_NODE_ID);
    let dispatcher = test_dispatcher_for(LOCAL_NODE_ID, 1_735_689_500_000);
    let err = dispatcher
        .dispatch(&env)
        .expect_err("a re-addressed envelope no longer matches its own id");
    assert!(
        matches!(err, ProtocolError::EnvelopeIdMismatch { .. }),
        "got {err:?}"
    );
}

/// TV7 — the same envelope, built for this node and signed after addressing,
/// is echoed.
///
/// The refusal above is the id recomputation's doing: an envelope whose id
/// matches its own fields is admitted, and the reference dispatcher echoes the
/// payload.
#[test]
fn tv7_direct_addressed_envelope_echoes_payload() {
    let (env, asker_did) = signed_envelope(true);
    let dispatcher = test_dispatcher_for(LOCAL_NODE_ID, 1_735_689_500_000);
    let out = dispatcher
        .dispatch(&env)
        .expect("TV7 cross-domain dispatch");
    assert_eq!(
        out.response_payload.as_deref(),
        Some(asker_did.as_str().as_bytes()),
        "the reference dispatcher echoes the payload"
    );
}
