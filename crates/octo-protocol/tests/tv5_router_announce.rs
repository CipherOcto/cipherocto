//! RFC-0871 §Test Vectors TV5 — Wallet node announces payload kinds via
//! `RouterAnnouncePayload`.
//!
//! Per RFC-0871 §Wallet Node Lifecycle: `WalletNode::start()` registers
//! itself + emits `RouterAnnouncePayload` so mesh peers cache the
//! `(node_id, served_payload_kinds)` pair. The wallet-specific kinds are
//! carried by the announce body's `served_payload_kinds` field; peers then
//! route `RecipientRef::Domain(wallet_did)` envelopes to wallet nodes.
//!
//! The announce body is borsh-encoded and carries an explicit wire version;
//! its HMAC is computed over the canonical body with a key derived from the
//! mesh shared secret (RFC-0870 §Phase 2 Mesh Expansion).
//!
//! Phase 1 ships the payload-kind registry: the dispatcher records which
//! payload kinds it serves via `DispatcherConfig::served_kinds`. Mission
//! `0871a-wallet-node` will register the wallet payload kinds at startup.

use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
use octo_protocol::dispatch::{
    DispatcherConfig, EnvelopeDispatcher, ReferenceDispatcher, ValidationCache,
};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V2};
use octo_protocol::error::ProtocolError;
use octo_protocol::node::{
    derive_network_key, NetworkId, NodeAnnounceBuilder, NodeId, RouterAnnouncePayload,
    SignedPayload, ANNOUNCE_PAYLOAD_VERSION,
};
use octo_protocol::payload_kind::{
    IDENTITY_RESOLVE, WALLET_ANNOUNCE, WALLET_MINT_CAPABILITY, WALLET_SIGN_ED25519,
};
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;
use octo_time::wall::ManualClock;

use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;

fn signed_envelope(
    seed: u8,
    payload_kind: octo_protocol::payload_kind::PayloadKindId,
) -> NodeEnvelope {
    let seed_bytes = [seed; 32];
    let sk = SigningKey::from_bytes(&seed_bytes);
    let pk_bytes = sk.verifying_key().to_bytes();
    let from_did = octo_ident::WireDid::new(format!(
        "did:octo:z{}",
        bs58::encode(&pk_bytes).into_string()
    ));
    let payload = vec![0x01];
    let mut env = NodeEnvelope::build(
        from_did.clone(),
        RecipientRef::Direct([0x01; 32]),
        payload_kind,
        payload.clone(),
        vec![],
        [0x77; 32],
        1_735_689_600_000,
        VERSION_TAG_V2,
    )
    .unwrap();
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    env.authorization = vec![Authorization::Signature {
        signer_did: from_did,
        sig: Ed25519SignatureBytes::from_signature(&sk.sign(&preimage)),
    }];
    env
}

#[test]
fn tv5_wallet_node_advertises_served_kinds() {
    // A wallet-node dispatcher advertises its wallet-specific payload kinds.
    let wallet_dispatcher = ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(1_735_689_500_000)),
        DispatcherConfig {
            max_ttl_secs: 3600,
            served_kinds: vec![WALLET_SIGN_ED25519, WALLET_MINT_CAPABILITY],
            // RFC-0875 Rule G5.12: a dispatcher with no node id refuses every
            // inbound envelope, so the fixture names the node it stands for.
            // The envelopes below are addressed `Direct([0x01; 32])`.
            node_id: Some([0x01; 32]),
            // RFC-0981 D3: supplied at construction; this test is not the
            // router's strict set, so it keeps G5.10's delegation.
            authorization_signature_only_kinds: Vec::new(),
            broadcast_admitted_kinds: Vec::new(),
            broadcast_admission_enabled: false,
        },
    );
    // Identity-resolve is NOT in the wallet dispatcher's served_kinds; it
    // must reject per RFC-0871 §Adversary Analysis A5 (unknown kind handler).
    let env_identity = signed_envelope(15, IDENTITY_RESOLVE);
    let err = wallet_dispatcher.dispatch(&env_identity).unwrap_err();
    assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
    // A wallet-signed payload IS served → accept.
    let env_wallet = signed_envelope(15, WALLET_SIGN_ED25519);
    wallet_dispatcher
        .dispatch(&env_wallet)
        .expect("wallet kind served");
}

/// TV5 — the wallet's announce declares the payload kinds it serves.
///
/// The role declaration IS the served-kind set (RFC-0871 §Node Role). A
/// wallet that serves no LLM model still announces, and its announce is
/// still meaningful: the router caches it against the kinds it serves.
#[test]
fn tv5_announce_declares_the_served_kinds() {
    let network_id = NetworkId([0x11; 32]);
    let secret = [0x5Au8; 32];
    let network_key = derive_network_key(&secret, &network_id).expect("hkdf");

    let announce = NodeAnnounceBuilder::new(NodeId([0x22; 32]), network_id)
        .served_payload_kinds(vec![WALLET_SIGN_ED25519, WALLET_MINT_CAPABILITY])
        .timestamp_ms(1_735_689_500_000)
        .build(&network_key);

    assert_eq!(announce.version, ANNOUNCE_PAYLOAD_VERSION);
    assert!(announce.serves(&WALLET_SIGN_ED25519));
    assert!(announce.serves(&WALLET_MINT_CAPABILITY));
    assert!(!announce.serves(&IDENTITY_RESOLVE));
    assert!(announce.verify_hmac(&network_key));
}

/// TV5 — the announce HMAC key comes from the mesh shared secret.
///
/// Deriving the key from public data (the network id alone) would let
/// anyone who knew the network id forge an announce.
#[test]
fn tv5_announce_hmac_is_bound_to_the_shared_secret() {
    let network_id = NetworkId([0x11; 32]);
    let network_key = derive_network_key(&[0x5Au8; 32], &network_id).expect("hkdf");
    let announce = NodeAnnounceBuilder::new(NodeId([0x22; 32]), network_id)
        .served_payload_kinds(vec![WALLET_SIGN_ED25519])
        .timestamp_ms(1_735_689_500_000)
        .build(&network_key);

    // A key derived from public data must not verify the announce.
    let public_key = derive_network_key(&[], &network_id).expect("hkdf");
    assert!(!announce.verify_hmac(&public_key));
    // Neither must a different network's key.
    let other = derive_network_key(&[0x5Au8; 32], &NetworkId([0x33; 32])).expect("hkdf");
    assert!(!announce.verify_hmac(&other));
}

/// TV5 — the announce body has exactly one codec (borsh) and an explicit
/// wire version.
#[test]
fn tv5_announce_body_is_borsh_and_versioned() {
    let network_id = NetworkId([0x11; 32]);
    let network_key = derive_network_key(&[0x5Au8; 32], &network_id).expect("hkdf");
    let announce = NodeAnnounceBuilder::new(NodeId([0x22; 32]), network_id)
        .served_payload_kinds(vec![WALLET_SIGN_ED25519])
        .timestamp_ms(1_735_689_500_000)
        .build(&network_key);

    let bytes = borsh::to_vec(&announce).expect("borsh");
    let back: RouterAnnouncePayload = borsh::from_slice(&bytes).expect("decode");
    assert_eq!(back, announce);
    assert_eq!(back.version, ANNOUNCE_PAYLOAD_VERSION);
}

/// TV5 — the wallet announce travels under the wallet namespace's own
/// announce payload kind, never under a service kind.
#[test]
fn tv5_wallet_announce_uses_the_wallet_announce_kind() {
    assert!(octo_protocol::payload_kind::is_node_announce_payload_kind(
        &WALLET_ANNOUNCE
    ));
    assert!(
        !octo_protocol::payload_kind::is_node_announce_payload_kind(&WALLET_SIGN_ED25519),
        "a service kind is not an announce kind"
    );
}
