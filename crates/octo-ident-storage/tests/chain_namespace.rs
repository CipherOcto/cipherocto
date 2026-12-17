//! Mission 0010-f2-registry-namespacing — multi-chain registry TV.
//!
//! Verifies that `register_in_chain` + `resolve_in_chain` (new
//! additive `DidRegistry` methods from RFC-0010) isolate DIDs
//! across chain namespaces. The same 32-byte `canonical_hash`
//! registered on two different chains must resolve independently
//! under their respective chain.
//!
//! **NOTE:** Tests serialize via Mutex because stoolap `memory://`
//! shares global catalog state across threads.
//!
//! Moved from `crates/quota-router-storage/tests/stoolap_chain_namespace.rs`
//! in mission 0206-003 v3.0 (the DID registry adapter now lives in
//! `octo-ident-storage`).

use std::sync::{Mutex, PoisonError};

use octo_algo_ed25519::test_helpers::{sample_proof_over, sample_public_key};
use octo_ident::{
    document_write_context, document_write_purpose, register_proof_purpose, ChainId, DidRegistry,
    DocumentWriteAuthorization,
};
use octo_ident_storage::{StoolapDidRegistry, MAINNET_CHAIN_ID_BYTES};

static MIGRATION_LOCK: Mutex<()> = Mutex::new(());

fn sample_pk(seed: u8) -> [u8; 32] {
    sample_public_key(seed)
}

/// A root-key proof over `doc` under the mandated write purpose (RFC-0983).
fn auth(seed: u8, doc: &octo_ident::DidDocument) -> DocumentWriteAuthorization {
    octo_algo_ed25519::install().expect("ed25519 install");
    register_proof_purpose(document_write_purpose());
    DocumentWriteAuthorization {
        proof: sample_proof_over(
            seed,
            &document_write_purpose(),
            &document_write_context(doc),
        ),
    }
}

/// The canonical hash of `sample_pk(seed)` — the pair the registry accepts
/// (RFC-0873 Rule F7 / A5).
fn sample_hash(seed: u8) -> [u8; 32] {
    use octo_ident::DidCodec;
    octo_ident::CanonicalCodec::mint(&sample_pk(seed)).hash
}

fn sample_doc(seed: u8) -> octo_ident::DidDocument {
    octo_ident::DidDocument {
        public_key: sample_pk(seed),
        revoked: false,
        ..Default::default()
    }
}

/// Register one identity per chain and verify each resolves **only** under
/// its own chain.
///
/// The chain namespace is a row selector, not a second identity space: RFC-0873
/// Rule F7 / A5 binds a stored hash to the key behind it, so a chain cannot
/// hold a second key under a hash that another chain already owns. The
/// isolation property is therefore observed with a distinct identity per
/// chain, and asserted by cross-resolving each identity under the *other*
/// chain's namespace.
#[test]
fn register_in_chain_isolates_dids_across_chains() {
    let _guard = MIGRATION_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mainnet = ChainId::default();
    let partner = ChainId::new("partner-mainnet").expect("valid partner chain");
    let config = std::sync::Arc::new(octo_ident::ChainConfigStore::new());
    let snapshot = octo_ident::EpochRetentionPolicySnapshot::of(
        &octo_ident::EpochRetentionPolicyRegistry::new(),
    );
    config
        .bind_genesis(
            octo_ident::test_helpers::chain_fixed_genesis(mainnet.clone()),
            &snapshot,
        )
        .expect("mainnet genesis");
    config
        .bind_genesis(
            octo_ident::test_helpers::chain_fixed_genesis(partner.clone()),
            &snapshot,
        )
        .expect("partner genesis");
    let reg = StoolapDidRegistry::open_in_memory()
        .expect("open")
        .with_chain_config(config);

    let hash_mainnet = sample_hash(0x10);
    let doc_mainnet = sample_doc(0x10);
    let hash_partner = sample_hash(0x20);
    let doc_partner = sample_doc(0x20);

    reg.register_in_chain(
        &mainnet,
        &sample_pk(0x10),
        doc_mainnet.clone(),
        Some(&auth(0x10, &doc_mainnet)),
    )
    .expect("register on mainnet");
    reg.register_in_chain(
        &partner,
        &sample_pk(0x20),
        doc_partner.clone(),
        Some(&auth(0x20, &doc_partner)),
    )
    .expect("register on partner");

    // Resolve on mainnet → mainnet doc.
    let resolved_mainnet = reg
        .resolve_in_chain(&mainnet, &hash_mainnet)
        .expect("resolve mainnet")
        .expect("present on mainnet");
    assert_eq!(resolved_mainnet.public_key, doc_mainnet.public_key);

    // Resolve on partner → partner doc (different from mainnet).
    let resolved_partner = reg
        .resolve_in_chain(&partner, &hash_partner)
        .expect("resolve partner")
        .expect("present on partner");
    assert_eq!(resolved_partner.public_key, doc_partner.public_key);

    // Cross-chain isolation: the partner row is NOT visible under the
    // mainnet namespace, and the mainnet row is NOT visible under the
    // partner namespace.
    assert!(
        reg.resolve_in_chain(&mainnet, &hash_partner)
            .expect("cross resolve mainnet")
            .is_none(),
        "a partner-chain identity must not resolve under the mainnet namespace"
    );
    assert!(
        reg.resolve_in_chain(&partner, &hash_mainnet)
            .expect("cross resolve partner")
            .is_none(),
        "a mainnet-chain identity must not resolve under the partner namespace"
    );

    // Single-chain resolve (`resolve`) on the mainnet hash returns the
    // mainnet doc (default namespace).
    let resolved_default = reg
        .resolve(&hash_mainnet)
        .expect("resolve default")
        .expect("present");
    assert_eq!(resolved_default.public_key, doc_mainnet.public_key);
}

/// The chain-scoped write path verifies the A5 pair (RFC-0873 Rule F7) just
/// like the single-chain path: a document that belongs to **another** key is
/// refused.
///
/// RFC-0975 Rule G1 is what makes the check structural. The write path
/// takes the key and derives the row's key from it, so there is no
/// spelling to supply — and a document whose contents belong to another
/// key is a record that does not match the identity it is filed under.
#[test]
fn register_in_chain_rejects_a_document_that_belongs_to_another_key() {
    let _guard = MIGRATION_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mainnet = ChainId::default();
    let reg = StoolapDidRegistry::open_in_memory()
        .expect("open")
        .with_chain_config(octo_ident::test_helpers::chain_fixed_chain_config(
            ChainId::default(),
        ));
    let key = sample_pk(0x42);
    let unrelated_doc = sample_doc(0x10);

    let err = reg
        .register_in_chain(
            &mainnet,
            &key,
            unrelated_doc.clone(),
            Some(&auth(0x10, &unrelated_doc)),
        )
        .expect_err("a document that belongs to another key must be refused");
    assert!(
        matches!(err, octo_ident::DidRegistryError::HashMismatch),
        "expected HashMismatch, got {err:?}"
    );

    // The row was not written.
    assert!(
        reg.resolve_in_chain(&mainnet, &sample_hash(0x42))
            .expect("resolve after refusal")
            .is_none(),
        "a refused write must not leave a row behind"
    );
}

/// Verify `MAINNET_CHAIN_ID_BYTES` matches the runtime derivation.
#[test]
fn mainnet_bytes_match_chain_id_default() {
    let mainnet = ChainId::default();
    let ns = mainnet.namespace().expect("namespace");
    let canonical = ns.canonical_bytes();
    assert_eq!(
        canonical, MAINNET_CHAIN_ID_BYTES,
        "MAINNET_CHAIN_ID_BYTES must match ChainId::default().namespace().canonical_bytes()"
    );
}
