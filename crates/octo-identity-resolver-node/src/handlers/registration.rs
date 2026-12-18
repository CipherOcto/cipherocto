//! `IDENTITY_REGISTER` + `IDENTITY_REVOKE` handlers (RFC-0862
//! §DidWriteCoordinator, mission 0871e-f7-impl-resolver-mediation).
//!
//! Receives:
//! - `IDENTITY_REGISTER`: `(canonical_did: String, document: DidDocument)`
//! - `IDENTITY_REVOKE`:   `(canonical_did: String)`
//!
//! Mediation flow (per RFC-0862 R11 H2 + R13 M5 + mission
//! `0871e-f7-cross-instance-did-coordination`):
//!
//! 1. Validate `canonical_did` is a canonical wire form via
//!    `octo_ident::CanonicalCodec::parse(s, false)`.
//! 2. Decode canonical wire form → `RawDid`; use the leading 32-byte
//!    `hash` as the registry lookup key.
//! 3. Consult the injected `Arc<dyn DidWriteCoordinator>`. If no
//!    coordinator is configured, refuse with
//!    `IdentityResolveError::CoordinatorUnavailable` (fail-closed per
//!    RFC-0862 R12 — the same fail-closed default that the trait's
//!    `submit_register_local_fallback` enforces).
//! 4. Coordinator returns OK → delegate to local `DidRegistry::register`
//!    (or `revoke`).
//! 5. Return a `RegisterResponse` / `RevokeResponse` with the canonical
//!    DID + chain ID for caller observability.
//!
//! ## Layer discipline
//!
//! Per `docs/architecture/design-principles.md` §Layer discipline:
//! - `octo-ident` (Layer B) — `DidWriteCoordinator` trait + `ChainId`
//! - `octo-identity-resolver-node` (Layer C) — coordinator mediator
//! - `quota-router-storage` (Layer B-adjacent) — `StoolapDidRegistry`
//!   stays pure local persistence (no coordinator dep)
//!
//! The coordinator is injected at the resolver-node construction
//! boundary; the `DidRegistry` backend stays decoupled from coordinator
//! wiring (same DI shape as `IdentityResolverNodeConfig.registry`).

use std::sync::Arc;

use borsh::{BorshDeserialize, BorshSerialize};
use octo_ident::{
    ChainId, DidCodec, DidDocument, DidRegistry, DidWriteCoordinator, DocumentWriteAuthorization,
};

use super::{HandlerOutput, IdentityResolveError};

/// Request payload for `IDENTITY_REGISTER`.
///
/// Wire form: borsh `(canonical_did: String, public_key: [u8; 32],
/// revoked: bool, document_proof: IdentityProof)`. The wire form uses raw
/// fields rather than embedding `DidDocument` to keep
/// `octo-ident::DidDocument` free of borsh derives (Layer B substrate stays
/// decoupled from any specific wire codec). The handler constructs the
/// `DidDocument` from these fields before delegating to the local
/// `DidRegistry::register`.
///
/// RFC-0983 §W1: the request carries the identity's root-key proof over the
/// document being written, made under `document_write_purpose()`. The proof
/// travels with the request and is not stored in the document (§W2). The wire
/// shape breaks cleanly from the proof-less form (the tree is pre-production).
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RegisterRequest {
    /// Canonical DID wire form (`did:octo:z<base58btc>`).
    pub canonical_did: String,
    /// 32-byte Ed25519 public key to bind the DID to.
    pub public_key: [u8; 32],
    /// Revoked flag at registration time (typically `false`; reserved
    /// for future `restore` flows per RFC-0010 §Compatibility).
    pub revoked: bool,
    /// The root key's proof over the document being registered, under the
    /// mandated document-write purpose (RFC-0983 §W1, §W3).
    pub document_proof: octo_ident::IdentityProof,
}

impl RegisterRequest {
    /// Decode from borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, IdentityResolveError> {
        borsh::from_slice(bytes).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }

    /// Encode to borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, IdentityResolveError> {
        borsh::to_vec(self).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }

    /// Construct the `DidDocument` that will be passed to the registry.
    #[must_use]
    pub fn document(&self) -> DidDocument {
        DidDocument {
            public_key: self.public_key,
            revoked: self.revoked,
            ..Default::default()
        }
    }
}

/// Publication request — builds a document carrying one verification method
/// and carries the root key's proof over that document (RFC-0983
/// §Implementation Phases Phase 2 item 7).
///
/// A publication is a document-content write, so it carries the same
/// root-key proof a registration does, over the document with the method
/// included. The method is expected to carry its derivation provenance
/// (`VerificationMethod::derived` / `ed25519_derived`, §W6).
///
/// The request is carried on the wire by `IDENTITY_PUBLISH_METHOD`
/// (RFC-0979 Q5/Q7/Q10, RFC-0983 §W1); `IdentityResolverNode::handle_envelope`
/// decodes it and dispatches to [`RegisterHandler::handle_publication`].
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct PublishMethodRequest {
    /// Canonical DID wire form (`did:octo:z<base58btc>`).
    pub canonical_did: String,
    /// The root public key the document belongs to.
    pub public_key: [u8; 32],
    /// The verification method being published.
    pub verification_method: octo_ident::VerificationMethod,
    /// The root key's proof over the document carrying this method.
    pub document_proof: octo_ident::IdentityProof,
}

impl PublishMethodRequest {
    /// Decode from borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, IdentityResolveError> {
        borsh::from_slice(bytes).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }

    /// Encode to borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, IdentityResolveError> {
        borsh::to_vec(self).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }

    /// Construct the `DidDocument` that will be passed to the registry.
    #[must_use]
    pub fn document(&self) -> DidDocument {
        DidDocument {
            public_key: self.public_key,
            revoked: false,
            verification_methods: vec![self.verification_method.clone()],
            ..Default::default()
        }
    }
}

/// Response payload for `IDENTITY_REGISTER`.
///
/// Wire form: borsh `(canonical_did: String, chain_id: String)`.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RegisterResponse {
    /// Canonical DID wire form (post-parse).
    pub canonical_did: String,
    /// Chain ID the coordinator mediated through (echoed for observability).
    pub chain_id: String,
}

/// The domain the revocation request's context digest is taken under.
pub const REVOKE_REQUEST_DOMAIN: &[u8] = b"cipherocto/identity-revoke/v1";

/// The purpose a revocation request's proof is made for.
#[must_use]
pub fn revoke_purpose() -> octo_ident::ProofPurpose {
    octo_ident::ProofPurpose::derive("identity-revoke/v1")
}

/// Request payload for `IDENTITY_REVOKE`.
///
/// Wire form: borsh `(canonical_did: String, revoker_public_key: [u8; 32],
/// revoker_proof: ...)`. The request was a **tuple struct holding one
/// string**, and the string named an identity the boundary could not check:
/// the handler parsed its shape, submitted the hash to the coordinator and
/// revoked it in the registry — and **no caller identity reached either
/// call**, so any admitted envelope could revoke any DID. That was a live
/// defect, not a design choice, and RFC-0975 Rule P3 closes it.
///
/// ## The key travels
///
/// The request now carries the revoking party's **public key** and a
/// **key-holder proof** over this request (RFC-0975 Rule P1). The
/// boundary derives the revoker's canonical DID from the key (RFC-0976
/// B1), verifies the proof (RFC-0976 B3), and **refuses a revocation
/// whose target is not that identity** (Rule P3).
///
/// RFC-0975 Rule P3 says the tree has **no other authority** that may
/// revoke an identity: only the holder revokes its own identity. Adding
/// one is a design decision this document does not make.
///
/// The `canonical_did` field is the target, and it is an echo of the
/// revoker's key in the sense that matters: it must name that key, and a
/// value that does not is refused (RFC-0976 Rule G5).
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RevokeRequest {
    /// The identity to revoke — the target.
    pub canonical_did: String,
    /// The revoking party's public key. The identity is **derived** from
    /// this, and the derivation happens inside the boundary.
    pub revoker_public_key: [u8; 32],
    /// The revoking party's key-holder proof over this request.
    ///
    /// It is **last** in the wire form on purpose: the request's authorized
    /// body is the bytes before it, so "the request without its proof" is
    /// a prefix of the wire form rather than an arithmetic exercise.
    pub revoker_proof: octo_ident::IdentityProof,
}

/// The revocation request's fields that the revoker's proof authorizes.
///
/// This is the request **without** its proof. The proof is what authorizes
/// the request, so a digest over the request *including* the proof would be
/// circular.
///
/// The fields are listed twice — here and in [`RevokeRequest`] — and the
/// duplication is guarded: `the_request_and_its_body_agree` asserts that
/// the request's wire form is this body's bytes followed by the proof's, so
/// a field added to one and forgotten in the other fails the build.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct RevokeRequestBody {
    /// The identity to revoke.
    pub canonical_did: String,
    /// The revoking party's public key.
    pub revoker_public_key: [u8; 32],
}

impl RevokeRequest {
    /// The request's authorized body — the request without its proof.
    #[must_use]
    pub fn body(&self) -> RevokeRequestBody {
        RevokeRequestBody {
            canonical_did: self.canonical_did.clone(),
            revoker_public_key: self.revoker_public_key,
        }
    }

    /// The context a revoker's proof for this request must be made in.
    ///
    /// The digest is over the request's body (RFC-0976 §The context), so a
    /// proof made for one revocation request does not verify for another.
    #[must_use]
    pub fn context(&self) -> octo_ident::ProofContext {
        let body = borsh::to_vec(&self.body()).expect("the body's fields are borsh-encodable");
        octo_ident::request_context(REVOKE_REQUEST_DOMAIN, &body)
    }

    /// Decode from borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, IdentityResolveError> {
        borsh::from_slice(bytes).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }

    /// Encode to borsh wire form.
    ///
    /// # Errors
    /// Returns `IdentityResolveError::Serialization` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, IdentityResolveError> {
        borsh::to_vec(self).map_err(|e| IdentityResolveError::Serialization(e.to_string()))
    }
}

/// Response payload for `IDENTITY_REVOKE`.
///
/// Wire form: borsh `(canonical_did: String, chain_id: String)`.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RevokeResponse {
    /// Canonical DID wire form (post-parse).
    pub canonical_did: String,
    /// Chain ID the coordinator mediated through (echoed for observability).
    pub chain_id: String,
}

/// `IDENTITY_REGISTER` handler.
///
/// Mediates `register` through the injected `DidWriteCoordinator` before
/// delegating to the local `DidRegistry::register`. The coordinator
/// defaults to `None` (fail-closed per RFC-0862 R12) — operators
/// must inject a concrete coordinator for writes to succeed.
pub struct RegisterHandler {
    registry: Arc<dyn DidRegistry>,
    coordinator: Option<Arc<dyn DidWriteCoordinator>>,
    chain_id: ChainId,
}

impl RegisterHandler {
    /// Construct a new `RegisterHandler`.
    ///
    /// When `coordinator` is `None`, all register attempts are refused
    /// with `IdentityResolveError::CoordinatorUnavailable` (fail-closed
    /// per RFC-0862 R12). Production deployments pass
    /// `Some(Arc::new(<concrete-coordinator-impl>))`.
    #[must_use]
    pub fn new(
        registry: Arc<dyn DidRegistry>,
        coordinator: Option<Arc<dyn DidWriteCoordinator>>,
        chain_id: ChainId,
    ) -> Self {
        // RFC-0983 §W3, §Implementation Phases Phase 2 item 9: the handler
        // verifies a root-key proof under the mandated document-write purpose,
        // so it installs the purpose and the Ed25519 algorithm it verifies
        // with (both idempotent, both fail-closed).
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        Self {
            registry,
            coordinator,
            chain_id,
        }
    }

    /// Verify a document-write proof at the resolver boundary and build the
    /// authorization handed to the storage boundary (RFC-0983 §W1, §W3).
    ///
    /// The storage boundary re-verifies the same proof; this check exists so a
    /// bad request is refused before it reaches the coordinator.
    fn verify_document_proof(
        public_key: &[u8; 32],
        doc: &DidDocument,
        proof: &octo_ident::IdentityProof,
    ) -> Result<DocumentWriteAuthorization, IdentityResolveError> {
        let authorization = DocumentWriteAuthorization {
            proof: proof.clone(),
        };
        octo_ident::validate_document_write(public_key, doc, Some(&authorization)).map_err(
            |e| {
                IdentityResolveError::AuthorizationFailed(format!(
                    "document write authorization refused: {e}"
                ))
            },
        )?;
        Ok(authorization)
    }

    /// Shared write path for `register` and `publish`: validate the canonical
    /// DID echo, verify the root-key proof, mediate through the coordinator,
    /// and write through the storage boundary with the authorization.
    async fn write_document(
        &self,
        canonical_did: &str,
        doc: &DidDocument,
        proof: &octo_ident::IdentityProof,
        note: &str,
        response_kind: octo_protocol::payload_kind::PayloadKindId,
    ) -> Result<HandlerOutput, IdentityResolveError> {
        // 1. Validate canonical DID shape.
        let wire = octo_ident::CanonicalCodec::parse(canonical_did, false)
            .map_err(|e| IdentityResolveError::InvalidDid(e.to_string()))?;

        // 2. Decode canonical wire form → RawDid for the lookup key.
        let raw = octo_ident::CanonicalCodec::wire_to_raw(&wire)
            .map_err(|e| IdentityResolveError::InvalidDid(e.to_string()))?;

        // 3. **RFC-0975 Rule G1:** the identity is **derived** from the
        //    document's key, and the named DID must be that identity.
        let derived_hash = octo_ident::registry::canonical_hash_for_key(&doc.public_key);
        if derived_hash != raw.hash {
            let derived = octo_ident::did_forms::canonical_did_from_key(&doc.public_key);
            return Err(IdentityResolveError::AuthorizationFailed(format!(
                "the write names {}, but the document's key derives {}; a document \
                 belongs to the identity it is filed under",
                wire.as_str(),
                derived.as_str()
            )));
        }

        // 4. Resolver-boundary proof verification (RFC-0983 §W1, §W3).
        let authorization = Self::verify_document_proof(&doc.public_key, doc, proof)?;

        // 5. Coordinator mediation (fail-closed if not configured).
        let coordinator = self.coordinator.as_ref().ok_or_else(|| {
            IdentityResolveError::CoordinatorUnavailable(format!(
                "{note}: no coordinator configured"
            ))
        })?;
        coordinator
            .submit_register_validated(&derived_hash, &self.chain_id, doc)
            .await
            .map_err(|e| IdentityResolveError::Coordinator(format!("{e:?}")))?;

        // 6. Delegate to the local registry. The storage boundary re-verifies
        // the same authorization and enforces the method-set and epoch rules.
        self.registry
            .register(&doc.public_key, doc.clone(), Some(&authorization))
            .map_err(IdentityResolveError::from)?;

        let response = RegisterResponse {
            canonical_did: wire.as_str().to_owned(),
            chain_id: self.chain_id.to_string(),
        };
        let payload = borsh::to_vec(&response)
            .map_err(|e| IdentityResolveError::Serialization(e.to_string()))?;
        Ok(HandlerOutput::response(payload, response_kind)
            .with_note(format!("{note} {}", wire.as_str())))
    }

    /// Mediate `register` for the supplied request.
    ///
    /// # Errors
    /// - `IdentityResolveError::InvalidDid` if `canonical_did` is not a
    ///   canonical wire form.
    /// - `IdentityResolveError::AuthorizationFailed` if the root-key proof
    ///   over the document does not verify under the document-write purpose.
    /// - `IdentityResolveError::CoordinatorUnavailable` if no coordinator
    ///   is configured (fail-closed default).
    /// - `IdentityResolveError::Coordinator` if the coordinator returned
    ///   a `DidWriteCoordinatorError`.
    /// - `IdentityResolveError::Storage` if the local registry call
    ///   fails.
    pub async fn handle(
        &self,
        req: &RegisterRequest,
    ) -> Result<HandlerOutput, IdentityResolveError> {
        let doc = req.document();
        self.write_document(
            &req.canonical_did,
            &doc,
            &req.document_proof,
            "register",
            octo_protocol::payload_kind::IDENTITY_REGISTER_RESPONSE,
        )
        .await
    }

    /// Publish one verification method as a document-content write
    /// (RFC-0983 §Implementation Phases Phase 2 item 7).
    ///
    /// # Errors
    /// Same classes as [`RegisterHandler::handle`]. In addition the storage
    /// boundary refuses an invalid method set (`InvalidMethodSet`) or an epoch
    /// rule violation (`EpochViolation`), both surfaced as
    /// `IdentityResolveError::AuthorizationFailed`.
    pub async fn handle_publication(
        &self,
        req: &PublishMethodRequest,
    ) -> Result<HandlerOutput, IdentityResolveError> {
        let doc = req.document();
        self.write_document(
            &req.canonical_did,
            &doc,
            &req.document_proof,
            "publish",
            octo_protocol::payload_kind::IDENTITY_PUBLISH_METHOD_RESPONSE,
        )
        .await
    }
}

/// `IDENTITY_REVOKE` handler.
///
/// Mediates `revoke` through the injected `DidWriteCoordinator` before
/// delegating to the local `DidRegistry::revoke`. Same fail-closed
/// semantics as `RegisterHandler` when no coordinator is configured.
pub struct RevokeHandler {
    registry: Arc<dyn DidRegistry>,
    coordinator: Option<Arc<dyn DidWriteCoordinator>>,
    chain_id: ChainId,
}

impl RevokeHandler {
    /// Construct a new `RevokeHandler`.
    ///
    /// The construction **installs** what the handler needs to verify a
    /// revoker's proof: the protocol's proof purpose (RFC-0976's registry
    /// refuses an unregistered purpose) and the signature algorithms this
    /// deployment supports (RFC-0009's registry fails closed on an
    /// unregistered algorithm). A handler that could not verify a proof
    /// would be a handler that revokes an identity it cannot check.
    #[must_use]
    pub fn new(
        registry: Arc<dyn DidRegistry>,
        coordinator: Option<Arc<dyn DidWriteCoordinator>>,
        chain_id: ChainId,
    ) -> Self {
        octo_ident::register_proof_purpose(revoke_purpose());
        let _ = octo_algo_ed25519::install();
        Self {
            registry,
            coordinator,
            chain_id,
        }
    }

    /// Mediate `revoke` for the supplied request.
    ///
    /// # Errors
    /// - `IdentityResolveError::InvalidDid` if `canonical_did` is not a
    ///   canonical wire form.
    /// - `IdentityResolveError::CoordinatorUnavailable` if no coordinator
    ///   is configured.
    /// - `IdentityResolveError::Coordinator` if the coordinator returned
    ///   a `DidWriteCoordinatorError`.
    /// - `IdentityResolveError::Storage` if the local registry call
    ///   fails.
    pub async fn handle(&self, req: &RevokeRequest) -> Result<HandlerOutput, IdentityResolveError> {
        let wire = octo_ident::CanonicalCodec::parse(&req.canonical_did, false)
            .map_err(|e| IdentityResolveError::InvalidDid(e.to_string()))?;
        let raw = octo_ident::CanonicalCodec::wire_to_raw(&wire)
            .map_err(|e| IdentityResolveError::InvalidDid(e.to_string()))?;

        // ---- The revoker's identity is derived, never asserted ----
        //
        // RFC-0975 Rule P3: a revocation names its actor. Before this, no
        // caller identity reached either the coordinator or the registry, so
        // any admitted envelope could revoke any DID. The request now
        // carries the revoking party's key and a proof of possession, and
        // the boundary refuses a revocation whose target is not the
        // identity that key derives.

        // 1. Derive (RFC-0976 B1).
        let derived = octo_ident::DerivedIdentity::from_public_key(req.revoker_public_key);
        let derived_did = derived.did().clone();

        // 2. The target must be the derived identity. **Only the holder
        //    revokes its own identity** (RFC-0975 Rule P3); the tree has no
        //    other authority that may revoke one.
        //
        //    The refusal names **both** values, because the operator
        //    reading it has to see which identity was claimed and which
        //    identity was proved.
        if derived_did.as_str() != wire.as_str() {
            return Err(IdentityResolveError::AuthorizationFailed(format!(
                "the revocation names {}, but the revoking party's key derives {}; only the \
                 holder may revoke its own identity",
                wire.as_str(),
                derived_did
            )));
        }

        // 3. Verify the revoker's proof (RFC-0976 B3). The body is
        //    recomputed here, so a caller cannot supply the bytes that are
        //    verified.
        let context = req.context();
        let authenticated = octo_ident::resolve_actor(
            req.revoker_public_key,
            &revoke_purpose(),
            &context,
            &req.revoker_proof,
        )
        .map_err(|e| {
            IdentityResolveError::AuthorizationFailed(format!("revoker proof did not verify: {e}"))
        })?;
        // The authenticated identity's DID **is** the derived one.
        debug_assert_eq!(authenticated.did().as_str(), derived_did.as_str());

        let coordinator = self.coordinator.as_ref().ok_or_else(|| {
            IdentityResolveError::CoordinatorUnavailable(
                "revoke: no coordinator configured".to_owned(),
            )
        })?;

        coordinator
            .submit_revoke(&raw.hash, &self.chain_id)
            .await
            .map_err(|e| IdentityResolveError::Coordinator(format!("{e:?}")))?;

        // The registry's write path takes the key too, so the binding is
        // discharged at the boundary that **stores** the record and not
        // only in the handler (RFC-0975 Rule P3). The row it names is the
        // **derived** identity — the revoker's own — so there is no
        // spelling to supply and no spelling to get wrong.
        self.registry
            .revoke(&req.revoker_public_key)
            .map_err(IdentityResolveError::from)?;

        let response = RevokeResponse {
            canonical_did: wire.as_str().to_owned(),
            chain_id: self.chain_id.to_string(),
        };
        let payload = borsh::to_vec(&response)
            .map_err(|e| IdentityResolveError::Serialization(e.to_string()))?;
        Ok(HandlerOutput::response(
            payload,
            octo_protocol::payload_kind::IDENTITY_REVOKE_RESPONSE,
        )
        .with_note(format!("revoked {}", wire.as_str())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_ident::InMemoryDidRegistry;

    fn sample_did() -> String {
        let mut pk = [0u8; 32];
        for (i, b) in pk.iter_mut().enumerate() {
            *b = i as u8;
        }
        let raw = octo_ident::CanonicalCodec::mint(&pk);
        let wire = octo_ident::CanonicalCodec::raw_to_wire(&raw).unwrap();
        wire.as_str().to_owned()
    }

    /// The revoker's signing key — a fixed seed, so the fixture is the
    /// same on every run.
    fn revoker_signing_key() -> octo_wallet::ed25519_dalek::SigningKey {
        use octo_wallet::ed25519_dalek::SigningKey;
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x31);
        }
        SigningKey::from_bytes(&seed)
    }

    /// The revoker's public key.
    fn revoker_key() -> [u8; 32] {
        revoker_signing_key().verifying_key().to_bytes()
    }

    /// The revoker's canonical DID — the identity the key derives.
    fn revoker_canonical_did() -> String {
        octo_ident::did_forms::canonical_did_from_key(&revoker_key()).to_string()
    }

    /// A revocation request whose proof verifies.
    fn signed_revoke_request(canonical_did: String) -> RevokeRequest {
        use octo_wallet::ed25519_dalek::Signer;
        let revoker_public_key = revoker_key();
        let body = RevokeRequestBody {
            canonical_did: canonical_did.clone(),
            revoker_public_key,
        };
        let context = octo_ident::request_context(
            REVOKE_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &revoke_purpose(),
            &context,
            &octo_ident::DerivedIdentity::from_public_key(revoker_public_key),
            algorithm,
        );
        let signature = revoker_signing_key().sign(&to_sign).to_bytes().to_vec();
        RevokeRequest {
            canonical_did,
            revoker_public_key,
            revoker_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    /// A register request carrying a real root-key proof over its document.
    fn signed_register_request(seed: u8) -> RegisterRequest {
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let doc = octo_ident::DidDocument {
            public_key: pk,
            revoked: false,
            ..Default::default()
        };
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        let proof = octo_algo_ed25519::test_helpers::sample_proof_over(
            seed,
            &octo_ident::document_write_purpose(),
            &octo_ident::document_write_context(&doc),
        );
        RegisterRequest {
            canonical_did: octo_ident::did_forms::canonical_did_from_key(&pk).to_string(),
            public_key: pk,
            revoked: false,
            document_proof: proof,
        }
    }

    #[test]
    fn register_request_borsh_round_trip() {
        let req = signed_register_request(0x71);
        let bytes = req.to_borsh().unwrap();
        let back = RegisterRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    #[test]
    fn publish_method_request_builds_a_document_carrying_the_method() {
        let seed = 0x72;
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let method = octo_ident::VerificationMethod::ed25519_derived(
            octo_ident::VerificationMethodId::derive("operational:envelope-sign:1"),
            octo_algo_ed25519::test_helpers::sample_public_key(0x73),
            octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
            1,
            octo_ident::CustodyPosture::Software,
        );
        let req = PublishMethodRequest {
            canonical_did: octo_ident::did_forms::canonical_did_from_key(&pk).to_string(),
            public_key: pk,
            verification_method: method.clone(),
            document_proof: octo_ident::IdentityProof {
                algorithm: octo_algo_ed25519::ed25519_algorithm_id(),
                signature: vec![0u8; 64],
            },
        };
        let doc = req.document();
        assert_eq!(doc.public_key, pk);
        assert_eq!(doc.verification_methods, vec![method]);
        assert_eq!(
            doc.verification_methods[0].derivation,
            Some(octo_ident::rich_document::OperationalKeyProvenance {
                purpose: octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
                key_epoch: 1,
            }),
            "the derived method carries RFC-0983 §W6 provenance"
        );
        let bytes = req.to_borsh().unwrap();
        let back = PublishMethodRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    #[test]
    fn revoke_request_borsh_round_trip() {
        let req = signed_revoke_request(sample_did());
        let bytes = req.to_borsh().unwrap();
        let back = RevokeRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    /// The request and its authorized body must agree.
    ///
    /// The body is the request without its proof, and the two are listed
    /// separately — the duplication is guarded here. A field added to one
    /// and forgotten in the other would make the proof authorize a request
    /// nobody sent.
    #[test]
    fn the_request_and_its_body_agree() {
        let req = signed_revoke_request(revoker_canonical_did());
        let body_bytes = borsh::to_vec(&req.body()).expect("borsh");
        let proof_bytes = borsh::to_vec(&req.revoker_proof).expect("borsh");
        let wire = req.to_borsh().expect("borsh");
        assert_eq!(
            wire,
            [body_bytes.clone(), proof_bytes].concat(),
            "the wire form must be the body followed by the proof"
        );
    }

    /// A caller that does not hold the target's key cannot revoke it.
    ///
    /// This is the live defect the gate's tuple-struct support surfaced:
    /// before this, no caller identity reached either the coordinator or
    /// the registry, so any admitted envelope could revoke any DID.
    ///
    /// The test is **mutation-checked**: it fails if the boundary's
    /// comparison is removed, because the request would then proceed and
    /// the refusal would not be there to assert on.
    #[tokio::test]
    async fn a_caller_that_does_not_hold_the_targets_key_cannot_revoke_it() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RevokeHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        // The target is somebody else's identity; the revoker's key is the
        // revoker's own.
        let other_key = [0x77u8; 32];
        let other_did = octo_ident::did_forms::canonical_did_from_key(&other_key).to_string();
        let req = signed_revoke_request(other_did.clone());
        let err = handler.handle(&req).await.unwrap_err();
        let IdentityResolveError::AuthorizationFailed(msg) = err else {
            panic!("a revocation of another identity must be refused: {err:?}");
        };
        assert!(
            msg.contains(&other_did) && msg.contains(&revoker_canonical_did()),
            "the refusal must name both values: {msg}"
        );
    }

    /// A proof made for one revocation request does not verify for another.
    #[tokio::test]
    async fn a_proof_made_for_another_request_does_not_verify() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RevokeHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        // The same revoker and the same proof bytes, a different target.
        let mut other = signed_revoke_request(revoker_canonical_did());
        other.canonical_did =
            octo_ident::did_forms::canonical_did_from_key(&[0x78u8; 32]).to_string();
        let err = handler.handle(&other).await.unwrap_err();
        assert!(
            matches!(err, IdentityResolveError::AuthorizationFailed(_)),
            "a proof for another request must not verify: {err:?}"
        );
    }

    #[tokio::test]
    async fn register_handler_refuses_without_coordinator() {
        // Mission 0871e-f7-impl-resolver-mediation fail-closed TV:
        // with no coordinator configured, register MUST refuse.
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RegisterHandler::new(
            registry.clone(),
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        let req = signed_register_request(0x74);
        let err = handler.handle(&req).await.unwrap_err();
        assert!(matches!(
            err,
            IdentityResolveError::CoordinatorUnavailable(_)
        ));
    }

    #[tokio::test]
    async fn register_handler_refuses_a_register_without_a_valid_proof() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RegisterHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        let mut req = signed_register_request(0x75);
        // A tampered signature is refused before the coordinator step.
        req.document_proof.signature[0] ^= 0xFF;
        let err = handler.handle(&req).await.unwrap_err();
        assert!(
            matches!(err, IdentityResolveError::AuthorizationFailed(_)),
            "a register with a bad proof must be refused: {err:?}"
        );
    }

    #[tokio::test]
    async fn publication_handler_reaches_the_coordinator_with_a_valid_proof() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RegisterHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        let seed = 0x76;
        let pk = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let method = octo_ident::VerificationMethod::ed25519_derived(
            octo_ident::VerificationMethodId::derive("operational:envelope-sign:1"),
            octo_algo_ed25519::test_helpers::sample_public_key(0x77),
            octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
            1,
            octo_ident::CustodyPosture::Software,
        );
        let doc = DidDocument {
            public_key: pk,
            revoked: false,
            verification_methods: vec![method.clone()],
            ..Default::default()
        };
        octo_ident::register_proof_purpose(octo_ident::document_write_purpose());
        let _ = octo_algo_ed25519::install();
        let proof = octo_algo_ed25519::test_helpers::sample_proof_over(
            seed,
            &octo_ident::document_write_purpose(),
            &octo_ident::document_write_context(&doc),
        );
        let req = PublishMethodRequest {
            canonical_did: octo_ident::did_forms::canonical_did_from_key(&pk).to_string(),
            public_key: pk,
            verification_method: method,
            document_proof: proof,
        };
        let err = handler.handle_publication(&req).await.unwrap_err();
        assert!(
            matches!(err, IdentityResolveError::CoordinatorUnavailable(_)),
            "a valid publication request must reach the coordinator step: {err:?}"
        );
    }

    #[tokio::test]
    async fn revoke_handler_refuses_without_coordinator() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RevokeHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        // The revoker's own identity: the actor check passes, so the
        // refusal that follows is the missing coordinator's.
        let req = signed_revoke_request(revoker_canonical_did());
        let err = handler.handle(&req).await.unwrap_err();
        assert!(matches!(
            err,
            IdentityResolveError::CoordinatorUnavailable(_)
        ));
    }

    #[tokio::test]
    async fn register_handler_rejects_invalid_did() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RegisterHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        let mut req = signed_register_request(0x78);
        req.canonical_did = "did:octo:bad".to_owned();
        let err = handler.handle(&req).await.unwrap_err();
        assert!(matches!(err, IdentityResolveError::InvalidDid(_)));
    }

    #[tokio::test]
    async fn revoke_handler_rejects_invalid_did() {
        let registry: Arc<dyn DidRegistry> = Arc::new(InMemoryDidRegistry::default());
        let handler = RevokeHandler::new(
            registry,
            None,
            ChainId::new("test-chain").expect("static test literal"),
        );
        let req = signed_revoke_request("did:octo:bad".to_owned());
        let err = handler.handle(&req).await.unwrap_err();
        assert!(matches!(err, IdentityResolveError::InvalidDid(_)));
    }
}
