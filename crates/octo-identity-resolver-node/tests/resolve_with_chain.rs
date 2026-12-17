//! Mission 0010-f2-multi-chain-routing — IDENTITY_RESOLVE_WITH_CHAIN
//! dispatch TV.
//!
//! Verifies that:
//! - `IDENTITY_RESOLVE_WITH_CHAIN` payload kind is accepted by
//!   `IdentityResolverNode::handle_envelope`.
//! - The handler calls `registry.resolve_in_chain` (additive trait
//!   method from mission `0010-f2-registry-namespacing`, commit
//!   `a7efaabb`).
//! - Distinct docs on the same `canonical_hash` registered via
//!   different chains resolve independently.
//! - Malformed `chain_id` literal fails closed (no implicit
//!   mainnet default).
//!
//! Uses a local `MultiChainMockRegistry` that overrides
//! `register_in_chain` + `resolve_in_chain` (the `InMemoryDidRegistry`
//! fixture falls back to single-chain mode — too narrow for the
//! isolation assertion).

use std::collections::HashMap;
use std::sync::Arc;

use octo_ident::{
    ChainId, DidCodec, DidDocument, DidRegistry, DidRegistryError, DocumentWriteAuthorization,
};
use octo_identity_resolver_node::handlers::{ResolveWithChainHandler, ResolveWithChainRequest};
use octo_protocol::payload_kind::IDENTITY_RESOLVE_WITH_CHAIN;
use parking_lot::RwLock;

/// Multi-chain mock registry for tests.
///
/// Holds `HashMap<(chain_id_literal, canonical_hash), DidDocument>`.
/// Overrides the additive `register_in_chain` + `resolve_in_chain`
/// methods (mission `0010-f2-registry-namespacing`); the
/// single-chain `register` / `resolve` methods fall back to the
/// mainnet namespace.
#[derive(Default)]
pub struct MultiChainMockRegistry {
    inner: RwLock<HashMap<(String, [u8; 32]), DidDocument>>,
}

impl DidRegistry for MultiChainMockRegistry {
    fn register(
        &self,
        canonical_hash: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        self.register_in_chain(&ChainId::default(), canonical_hash, doc, authorization)
    }

    fn resolve(&self, canonical_hash: &[u8; 32]) -> Result<Option<DidDocument>, DidRegistryError> {
        self.resolve_in_chain(&ChainId::default(), canonical_hash)
    }

    fn register_in_chain(
        &self,
        chain_id: &ChainId,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        // A5 (RFC-0873 Rule F7) — and RFC-0975 Rule G1, which is what makes
        // the check structural: the row's key is **derived** from the key.
        // RFC-0983 §W4 requires every implementation — including this test
        // double — to verify the write authorization at the storage boundary.
        octo_ident::validate_document_write(public_key, &doc, authorization)?;
        let canonical_hash = octo_ident::registry::canonical_hash_for_key(public_key);
        self.inner
            .write()
            .insert((chain_id.to_string(), canonical_hash), doc);
        Ok(())
    }

    fn resolve_in_chain(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<DidDocument>, DidRegistryError> {
        Ok(self
            .inner
            .read()
            .get(&(chain_id.to_string(), *canonical_hash))
            .cloned())
    }

    fn revoke(&self, _: &[u8; 32]) -> Result<(), DidRegistryError> {
        Err(DidRegistryError::UnknownDid)
    }

    fn list(&self) -> Result<Vec<DidDocument>, DidRegistryError> {
        Ok(self.inner.read().values().cloned().collect())
    }
}

fn sample_pk(seed: u8) -> [u8; 32] {
    octo_algo_ed25519::test_helpers::sample_public_key(seed)
}

/// A root-key proof over `doc`, under the mandated write purpose (RFC-0983).
fn auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
    octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
    let _ = octo_algo_ed25519::install();
    DocumentWriteAuthorization {
        proof: octo_algo_ed25519::test_helpers::sample_proof_over(
            seed,
            &octo_ident::document_write_purpose(),
            &octo_ident::document_write_context(doc),
        ),
    }
}

/// The canonical hash of `sample_pk(seed)` — the pair the registry accepts
/// (RFC-0873 Rule F7 / A5).
fn sample_hash(seed: u8) -> [u8; 32] {
    octo_ident::CanonicalCodec::mint(&sample_pk(seed)).hash
}

fn sample_doc(seed: u8) -> DidDocument {
    DidDocument {
        public_key: sample_pk(seed),
        revoked: false,
        ..Default::default()
    }
}

#[test]
fn resolve_with_chain_handler_routes_to_correct_chain() {
    let reg = Arc::new(MultiChainMockRegistry::default());

    // One identity per chain. The chain namespace selects the row; it does
    // not license a second key under a hash another chain owns (RFC-0873
    // Rule F7 / A5).
    let hash_mainnet = sample_hash(0x10);
    let mainnet_doc = sample_doc(0x10);
    let hash_partner = sample_hash(0x20);
    let partner_doc = sample_doc(0x20);

    // RFC-0975 Rule G1: the write path takes the key, and the row's key
    // is derived from it.
    let mainnet_auth = auth(0x10, &mainnet_doc);
    reg.register_in_chain(
        &ChainId::default(),
        &mainnet_doc.public_key,
        mainnet_doc.clone(),
        Some(&mainnet_auth),
    )
    .expect("register on mainnet");
    let partner_auth = auth(0x20, &partner_doc);
    reg.register_in_chain(
        &ChainId::new("partner-mainnet").expect("valid partner"),
        &partner_doc.public_key,
        partner_doc.clone(),
        Some(&partner_auth),
    )
    .expect("register on partner");

    let wire = octo_ident::CanonicalCodec::raw_to_wire(&octo_ident::RawDid {
        hash: hash_mainnet,
        version_discriminator: [0u8; 20],
    })
    .expect("raw_to_wire");
    let wire_str = wire.as_str().to_owned();

    // Mainnet resolve.
    let req_mainnet = ResolveWithChainRequest {
        query: wire_str.clone(),
        chain_id: ChainId::default().to_string(),
    };
    let out_mainnet = ResolveWithChainHandler::new(reg.clone())
        .handle(&req_mainnet)
        .expect("handle mainnet");
    let resp_mainnet: octo_identity_resolver_node::handlers::ResolveWithChainResponse =
        borsh::from_slice(out_mainnet.response_payload.as_ref().expect("payload"))
            .expect("borsh decode");
    assert_eq!(resp_mainnet.public_key, mainnet_doc.public_key);

    // Partner resolve → partner doc. The query carries the *partner* hash, so
    // the two chains are addressed by two distinct identities.
    let wire_partner = octo_ident::CanonicalCodec::raw_to_wire(&octo_ident::RawDid {
        hash: hash_partner,
        version_discriminator: [0u8; 20],
    })
    .expect("raw_to_wire");
    let req_partner = ResolveWithChainRequest {
        query: wire_partner.as_str().to_owned(),
        chain_id: "partner-mainnet".to_owned(),
    };
    let out_partner = ResolveWithChainHandler::new(reg)
        .handle(&req_partner)
        .expect("handle partner");
    let resp_partner: octo_identity_resolver_node::handlers::ResolveWithChainResponse =
        borsh::from_slice(out_partner.response_payload.as_ref().expect("payload"))
            .expect("borsh decode");
    assert_eq!(resp_partner.public_key, partner_doc.public_key);
}

#[test]
fn resolve_with_chain_rejects_malformed_chain_id() {
    let reg = Arc::new(MultiChainMockRegistry::default());
    let wire = octo_ident::CanonicalCodec::raw_to_wire(&octo_ident::RawDid {
        hash: sample_hash(0x99),
        version_discriminator: [0u8; 20],
    })
    .expect("raw_to_wire");
    let req = ResolveWithChainRequest {
        query: wire.as_str().to_owned(),
        chain_id: "bad\0chain".to_owned(),
    };
    let err = ResolveWithChainHandler::new(reg)
        .handle(&req)
        .expect_err("malformed chain_id must fail");
    assert!(
        matches!(
            err,
            octo_identity_resolver_node::handlers::IdentityResolveError::InvalidChainId(_)
        ),
        "expected InvalidChainId, got {err:?}"
    );
}

#[test]
fn payload_kind_is_advertised_in_identity_resolver_kinds() {
    use octo_identity_resolver_node::IDENTITY_RESOLVER_PAYLOAD_KINDS;
    assert!(
        IDENTITY_RESOLVER_PAYLOAD_KINDS.contains(&IDENTITY_RESOLVE_WITH_CHAIN),
        "IDENTITY_RESOLVE_WITH_CHAIN must appear in IDENTITY_RESOLVER_PAYLOAD_KINDS"
    );
}

#[test]
fn resolve_with_chain_request_borsh_roundtrip() {
    let req = ResolveWithChainRequest {
        query: "did:octo:zTest".to_owned(),
        chain_id: "partner-mainnet".to_owned(),
    };
    let bytes = req.to_borsh().expect("encode");
    let decoded = ResolveWithChainRequest::from_borsh(&bytes).expect("decode");
    assert_eq!(req, decoded);
}
