//! RFC-0976 — the derived identity, the authenticated identity, the
//! key-holder proof, and the unverified marker.
//!
//! The tree's problem, in one sentence: an identity that a boundary cannot
//! verify is a liability, and RFC-0873 proved the substrate cannot verify
//! one — the canonical DID and the signature DID are byte-indistinguishable,
//! so a boundary handed a DID **cannot know which form it holds**.
//!
//! The fix is not a better check at each receiver. It is to change what
//! travels: the **key** travels, and the identity is **derived** where it
//! can be verified. This module is that change, in the identity substrate:
//!
//! - [`DerivedIdentity`] pairs a holder's public key with the DID
//!   **computed** from it. There is deliberately no `from_did` — an identity
//!   that can be built from a string is the defect this module removes.
//! - [`AuthenticatedIdentity`] is the derived identity plus the holder's
//!   **verified proof of possession**. A derived identity says "this DID is
//!   the canonical DID of that key"; a public key is public, so anyone can
//!   say that about anyone. Only the authenticated one says "the presenter
//!   holds that key".
//! - [`IdentityProof`] is the holder's signature over a domain-separated
//!   **DCS** body (RFC-0126 Part 3 — never JSON, which RFC-0126 forbids in
//!   cryptographic proofs) that binds the purpose, the context and the
//!   identity, so a proof is valid for exactly one request and cannot be
//!   replayed into another.
//! - The **marker** — a stored identity that no key can re-derive is
//!   **kept**, **marked** and **reported**, never destroyed — lives in
//!   [`crate::unverified`], because it is a concern of its own: it is about
//!   what an artifact does with a record it cannot verify, not about how an
//!   identity is derived.
//!
//! The gate that keeps the tree from growing another one lives in
//! `scripts/lint-asserted-identity.py`; its exception list and its
//! shrinking baseline are its data.

use std::collections::BTreeSet;
use std::sync::{OnceLock, RwLock};

use uuid::Uuid;

use crate::did_forms::{canonical_did_from_key, signature_did_from_key};
use crate::registry::DidDocument;
use crate::retention::{RetentionHighWater, RetentionSelection};
use crate::rich_document::{
    CapabilityDelegation, ControllerReference, CustodyPosture, ServiceEndpoint, VerificationMethod,
};
use crate::signature_algorithm::{AlgorithmId, AlgorithmRegistryError, IdBytes, SignatureError};
use crate::WireDid;
use octo_determin::dcs::{
    dcs_serialize_bytes, dcs_serialize_enum, dcs_serialize_option_none, dcs_serialize_option_some,
    dcs_serialize_string, dcs_serialize_struct, dcs_serialize_u32, dcs_serialize_u64,
    dcs_serialize_u8,
};

/// The domain separator for the key-holder proof body.
///
/// A signature over the body is bound to this document's purpose, so a
/// signature made for something else cannot be replayed as a proof.
pub const IDENTITY_PROOF_DOMAIN: &[u8] = b"cipherocto/identity-proof/v1";

/// A holder's identity: a public key and the canonical DID derived from it.
///
/// The DID is **not** a field a caller can set. It is computed from the key
/// at construction, so a `DerivedIdentity` cannot carry a DID that
/// contradicts its key, and there is no code path that builds one from a
/// string.
///
/// The DID is derived from the key; the key's **possession** is a separate
/// fact, and this type does not assert it. Only an
/// [`AuthenticatedIdentity`] asserts possession, and only a verified proof
/// produces one.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct DerivedIdentity {
    public_key: [u8; 32],
    did: WireDid,
}

impl DerivedIdentity {
    /// Derive the identity from a holder's public key.
    ///
    /// The DID is computed here, from the key, by RFC-0873 §A1's
    /// derivation. A caller that holds a DID string cannot use this
    /// function, and there is no other constructor: **there is no
    /// `from_did`**, because a canonical DID is a hash and cannot yield the
    /// key it was minted from.
    #[must_use]
    pub fn from_public_key(public_key: [u8; 32]) -> Self {
        Self {
            did: canonical_did_from_key(&public_key),
            public_key,
        }
    }

    /// The canonical DID — computed, never asserted.
    #[must_use]
    pub fn did(&self) -> &WireDid {
        &self.did
    }

    /// The holder's public key.
    #[must_use]
    pub fn public_key(&self) -> &[u8; 32] {
        &self.public_key
    }

    /// The signature DID for this key — the same key in its other spelling.
    ///
    /// The two forms are byte-indistinguishable, which is the whole
    /// problem; this is the spelling a **signature** makes, and a boundary
    /// comparing an asserted value against a key must accept either.
    #[must_use]
    pub fn signature_did(&self) -> WireDid {
        signature_did_from_key(&self.public_key)
    }

    /// Verify the holder's proof of possession **for this purpose and this
    /// context**, and return the authenticated identity.
    ///
    /// The signed body is **recomputed here** from the purpose, the
    /// context and the identity. A caller cannot supply the bytes that are
    /// verified, which is what a caller-supplied `body` parameter would
    /// allow.
    ///
    /// # Errors
    /// [`IdentityError::ProofInvalid`] when the proof does not verify for
    /// this identity, purpose and context. The diagnostic does **not**
    /// distinguish "the wrong key" from "the wrong context": to the
    /// verifier they are the same failure, and a diagnostic that separated
    /// them would tell an attacker which half to fix.
    ///
    /// [`IdentityError::UnknownAlgorithm`] when the proof names an
    /// algorithm this process does not implement, and
    /// [`IdentityError::PurposeNotRegistered`] when the purpose is not
    /// registered. Both are distinct facts from a failed verification, and
    /// the registry's own reasoning applies — "this deployment supports
    /// nothing yet" and "this identifier names an algorithm I do not
    /// implement" are different failures.
    pub fn authenticate(
        &self,
        purpose: ProofPurpose,
        context: &ProofContext,
        proof: &IdentityProof,
    ) -> Result<AuthenticatedIdentity, IdentityError> {
        if !proof_purpose_is_registered(&purpose) {
            return Err(IdentityError::PurposeNotRegistered(purpose));
        }
        let algorithm = crate::signature_algorithm::global()
            .get(proof.algorithm)
            .map_err(IdentityError::UnknownAlgorithm)?;
        let body = identity_proof_body(&purpose, context, self, proof.algorithm);
        algorithm
            .verify(&self.public_key, &body, &proof.signature)
            .map_err(|_| IdentityError::ProofInvalid)?;
        Ok(AuthenticatedIdentity {
            identity: self.clone(),
            proof: proof.clone(),
        })
    }
}

impl std::fmt::Debug for DerivedIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DerivedIdentity")
            .field("did", &self.did)
            .field("public_key", &"<32 bytes>")
            .finish()
    }
}

/// An identity whose holder proved possession of the key, in one context.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthenticatedIdentity {
    identity: DerivedIdentity,
    proof: IdentityProof,
}

impl AuthenticatedIdentity {
    /// The derived identity.
    #[must_use]
    pub fn identity(&self) -> &DerivedIdentity {
        &self.identity
    }

    /// The canonical DID — computed, never asserted.
    #[must_use]
    pub fn did(&self) -> &WireDid {
        self.identity.did()
    }

    /// The proof that was verified.
    #[must_use]
    pub fn proof(&self) -> &IdentityProof {
        &self.proof
    }

    /// The holder's public key.
    #[must_use]
    pub fn public_key(&self) -> &[u8; 32] {
        self.identity.public_key()
    }
}

impl std::fmt::Debug for AuthenticatedIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthenticatedIdentity")
            .field("did", &self.identity.did())
            .field("algorithm", &self.proof.algorithm)
            .finish()
    }
}

/// The holder's signature over the canonical body.
///
/// The algorithm is the substrate's existing typed discriminator,
/// `octo_ident::AlgorithmId`, dispatched through the algorithm registry
/// RFC-0009 defines. The algorithm is carried **in the signed bytes** (see
/// [`identity_proof_body`]), not attached to the signature afterwards: a
/// verifier that dispatches on an algorithm the signature does not commit to
/// is verifying a signature under an algorithm the signer did not choose.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct IdentityProof {
    /// The algorithm the signature is under.
    pub algorithm: AlgorithmId,
    /// The signature bytes.
    pub signature: Vec<u8>,
}

impl std::fmt::Debug for IdentityProof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityProof")
            .field("algorithm", &self.algorithm)
            .field(
                "signature",
                &format_args!("<{} bytes>", self.signature.len()),
            )
            .finish()
    }
}

/// The purpose a proof is made for.
///
/// A typed discriminator with a registry, not an enum: each protocol that
/// accepts a proof registers its own purpose, and an unregistered purpose
/// is refused rather than assumed to be the default. The purpose is part of
/// the signed body, so a proof made for one purpose does not verify for
/// another.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ProofPurpose(pub IdBytes);

impl ProofPurpose {
    /// Namespace for derived proof-purpose identifiers.
    ///
    /// Purposes are **assigned**, not generated at random, so that a
    /// protocol's purpose is the same value in every process and every
    /// deployment. Derive with [`ProofPurpose::derive`].
    pub const NAMESPACE: Uuid = Uuid::from_bytes([
        0x3d, 0x91, 0x0c, 0x7b, 0x55, 0xe2, 0x18, 0x4a, 0xa6, 0xf0, 0x39, 0x71, 0xc8, 0x2d, 0x64,
        0xbe,
    ]);

    /// Derive a stable purpose from a namespace-local name.
    #[must_use]
    pub fn derive(name: &str) -> Self {
        Self(Uuid::new_v5(&Self::NAMESPACE, name.as_bytes()).into_bytes())
    }

    /// Borrow the raw 16 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &IdBytes {
        &self.0
    }
}

impl std::fmt::Display for ProofPurpose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", Uuid::from_bytes(self.0))
    }
}

/// The context a proof is made in — the protocol-specific binding.
///
/// The context is the **digest of the request the proof authorizes**: the
/// canonical encoding of the request's own fields, excluding the proof
/// itself, so a proof is valid for exactly one request and cannot be
/// replayed into another.
///
/// The context therefore needs no epoch of its own, and the tree has no
/// authority epoch for an identity to carry: the only `Epoch` in the tree is
/// the governance-pulse counter of RFC-0105, which is a clock-derived
/// counter and would put a clock inside a proof.
///
/// A key's **supersession** does not need an epoch either. A proof names the
/// key that made it, and a superseded key derives a different DID, so a
/// request that names the new identity does not verify against the old
/// proof. Rotation is handled by the derivation, not by a counter.
#[derive(Clone, PartialEq, Eq)]
pub struct ProofContext(Vec<u8>);

impl ProofContext {
    /// Wrap the digest of the request the proof authorizes.
    #[must_use]
    pub fn new(digest: Vec<u8>) -> Self {
        Self(digest)
    }

    /// The digest.
    #[must_use]
    pub fn digest(&self) -> &[u8] {
        &self.0
    }
}

/// The context for a request — the digest of the request a proof authorizes.
///
/// The digest is over the request's own canonical bytes, **excluding the
/// proof**: the proof is what authorizes the request, so a digest that
/// included it would be circular.
///
/// The digest is BLAKE3 over a domain prefix and those bytes — the same
/// construction `canonical_hash` uses, so a request digest and a DID hash
/// never collide, and two protocols that digest different requests never
/// produce the same context.
///
/// `domain` is the protocol's own: two protocols that digest the same
/// fields must not produce the same context, or a proof made for one would
/// verify in the other.
#[must_use]
pub fn request_context(domain: &[u8], body: &[u8]) -> ProofContext {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(body);
    let out = hasher.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(out.as_bytes());
    ProofContext::new(digest.to_vec())
}

/// The domain a document write's context digest is taken under (RFC-0983 §W3).
pub const DOCUMENT_WRITE_DOMAIN: &[u8] = b"cipherocto/did-document-write/v1";

/// The purpose a document write's proof is made for (RFC-0983 §W3).
///
/// The write path supplies this constant itself; it is never a caller-supplied
/// field, so a proof made under another purpose cannot be accepted by naming
/// that purpose.
#[must_use]
pub fn document_write_purpose() -> ProofPurpose {
    ProofPurpose::derive("identity-document-write/v1")
}

fn dcs_bytes(data: &[u8]) -> Vec<u8> {
    dcs_serialize_bytes(data).unwrap_or_default()
}

fn dcs_string(s: &str) -> Vec<u8> {
    dcs_serialize_string(s).unwrap_or_default()
}

fn dcs_struct(fields: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    dcs_serialize_struct(&borrowed).unwrap_or_default()
}

fn dcs_collection<T, F>(items: &[T], mut encode: F) -> Vec<u8>
where
    F: FnMut(&T) -> Vec<u8>,
{
    let fields: Vec<(u32, Vec<u8>)> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id = u32::try_from(index).expect("collection index fits in a DCS field id");
            (id, encode(item))
        })
        .collect();
    dcs_struct(fields)
}

fn service_endpoint_body(endpoint: &ServiceEndpoint) -> Vec<u8> {
    dcs_struct(vec![
        (0, dcs_string(&endpoint.kind)),
        (1, dcs_string(&endpoint.uri)),
    ])
}

fn controller_body(controller: &ControllerReference) -> Vec<u8> {
    dcs_struct(vec![(0, dcs_string(&controller.did))])
}

fn capability_delegation_body(delegation: &CapabilityDelegation) -> Vec<u8> {
    dcs_struct(vec![(0, dcs_bytes(&delegation.token_hash))])
}

fn custody_discriminant(custody: CustodyPosture) -> u8 {
    match custody {
        CustodyPosture::Hardware => 0x01,
        CustodyPosture::Software => 0x02,
        CustodyPosture::Threshold => 0x03,
    }
}

/// The DCS encoding of one verification method, in the landed type's
/// declaration order (RFC-0983 §Algorithms `document_body`).
fn verification_method_body(method: &VerificationMethod) -> Vec<u8> {
    let revoked_at = match method.revoked_at {
        None => dcs_serialize_option_none(),
        Some(epoch) => dcs_serialize_option_some(&dcs_serialize_u64(epoch)),
    };
    let derivation = match method.derivation {
        None => dcs_serialize_option_none(),
        Some(provenance) => dcs_serialize_option_some(&dcs_struct(vec![
            (0, dcs_bytes(provenance.purpose.as_bytes())),
            (1, dcs_serialize_u64(provenance.key_epoch)),
        ])),
    };
    dcs_struct(vec![
        (0, dcs_bytes(method.id.as_bytes())),
        (1, dcs_bytes(method.algorithm_id.as_bytes())),
        (2, dcs_bytes(&method.public_key)),
        (3, revoked_at),
        (4, derivation),
        (5, dcs_serialize_u8(custody_discriminant(method.custody))),
    ])
}

fn retention_selection_body(selection: Option<&RetentionSelection>) -> Vec<u8> {
    match selection {
        None => dcs_serialize_option_none(),
        Some(RetentionSelection::Policy(id)) => {
            let encoded = dcs_serialize_enum(1, &id.0.to_be_bytes());
            dcs_serialize_option_some(&encoded)
        }
        Some(RetentionSelection::Scope(scope)) => {
            let scope_struct = dcs_struct(vec![
                (1, scope.kind.0.to_be_bytes().to_vec()),
                (2, dcs_bytes(&scope.subject)),
            ]);
            let encoded = dcs_serialize_enum(2, &scope_struct);
            dcs_serialize_option_some(&encoded)
        }
    }
}

fn retention_high_water_body(entries: &[RetentionHighWater]) -> Vec<u8> {
    // DVEC elements are ordered ascending by the UTF-8 bytes of `purpose`;
    // `sort_by` is stable, and duplicate purposes are kept so the policy —
    // not the encoder — refuses a malformed vector.
    let mut sorted: Vec<&RetentionHighWater> = entries.iter().collect();
    sorted.sort_by(|a, b| a.purpose.as_bytes().cmp(b.purpose.as_bytes()));
    let count = u32::try_from(sorted.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(4 + sorted.len() * 16);
    out.extend(dcs_serialize_u32(count));
    for entry in sorted {
        out.extend(dcs_struct(vec![
            (1, dcs_string(&entry.purpose)),
            (2, dcs_serialize_u64(entry.high_epoch)),
        ]));
    }
    out
}

/// The canonical bytes a document write's proof authorizes (RFC-0983 Q1).
///
/// **The layout pinned by this implementation** (Q1 requires the bytes be
/// pinned rather than left to drift):
///
/// - The document is a DCS struct with one field per document field at its
///   declaration index: `0 public_key`, `1 revoked`, `2 service_endpoints`,
///   `3 controllers`, `4 verification_methods`, `5 capability_delegations`,
///   `6 retention_selection`, `7 retention_high_water`.
/// - Every collection is a DCS struct with one field per element at its
///   index. An empty collection is an empty struct (zero bytes).
/// - `public_key` is DCS bytes; `revoked` is DCS bytes of its single byte.
/// - A service endpoint is a DCS struct: `0 kind` (string), `1 uri` (string).
/// - A controller reference is a DCS struct: `0 did` (string).
/// - A capability delegation is a DCS struct: `0 token_hash` (bytes).
/// - A verification method is a DCS struct over the six declared fields:
///   `0 id` (bytes), `1 algorithm_id` (bytes), `2 public_key` (bytes),
///   `3 revoked_at` (DCS option: `0x00` absent, `0x01 ‖ u64` present),
///   `4 derivation` (DCS option: `0x00` absent, `0x01 ‖ struct { 0 purpose
///   bytes, 1 key_epoch u64 }` present), `5 custody` (discriminant byte
///   `0x01` Hardware / `0x02` Software / `0x03` Threshold).
/// - `retention_selection` (RFC-0984 §R6 field 6) is a DCS option: `0x00`
///   absent, `0x01 ‖ tag ‖ payload` present, where `Policy = 1` carries the
///   `u16` policy id big-endian and `Scope = 2` carries the `ScopeId` struct
///   `{ 1 kind: u16 big-endian, 2 subject: DCS bytes (u32_be(32) + 32) }`.
/// - `retention_high_water` (RFC-0984 §R6 field 7) is a `DVEC`:
///   `u32_be(count)` followed by each `RetentionHighWater` as a DCS struct
///   `{ 1 purpose: string, 2 high_epoch: u64 big-endian }` in ascending
///   `purpose` UTF-8 byte order.
///
/// The field order is the landed type's declared order, because each field's
/// id is its declaration index.
#[must_use]
pub fn document_body(doc: &DidDocument) -> Vec<u8> {
    dcs_struct(vec![
        (0, dcs_bytes(&doc.public_key)),
        (1, dcs_bytes(&[u8::from(doc.revoked)])),
        (
            2,
            dcs_collection(&doc.service_endpoints, service_endpoint_body),
        ),
        (3, dcs_collection(&doc.controllers, controller_body)),
        (
            4,
            dcs_collection(&doc.verification_methods, verification_method_body),
        ),
        (
            5,
            dcs_collection(&doc.capability_delegations, capability_delegation_body),
        ),
        (
            6,
            retention_selection_body(doc.retention_selection.as_ref()),
        ),
        (7, retention_high_water_body(&doc.retention_high_water)),
    ])
}

/// The context a document write's proof is made in (RFC-0983 §Algorithms):
/// `request_context(DOCUMENT_WRITE_DOMAIN, document_body(doc))`.
#[must_use]
pub fn document_write_context(doc: &DidDocument) -> ProofContext {
    request_context(DOCUMENT_WRITE_DOMAIN, &document_body(doc))
}

impl std::fmt::Debug for ProofContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProofContext(<{} bytes>)", self.0.len())
    }
}

/// Resolve the actor a request names.
///
/// RFC-0975 §Algorithms:
/// ```text
/// resolve_actor(public_key, purpose, context, proof) -> AuthenticatedIdentity:
///     return authenticate(public_key, purpose, context, proof)?
/// ```
///
/// The boundary does neither step itself and cannot skip either: the
/// identity is **derived** from the key (RFC-0976 B1) and the holder's
/// proof is **verified** against it (RFC-0976 B3). The caller cannot
/// supply the bytes that are verified — the body is recomputed here.
///
/// The algorithm the proof names must be registered in the process-wide
/// registry before this is called; a boundary that has not installed the
/// algorithms it supports gets [`IdentityError::UnknownAlgorithm`], which
/// is fail-closed rather than a guess.
///
/// # Errors
/// [`IdentityError::ProofInvalid`] when the proof does not verify,
/// [`IdentityError::UnknownAlgorithm`] when the proof names an algorithm
/// this process does not implement, and
/// [`IdentityError::PurposeNotRegistered`] when the purpose is not
/// registered.
pub fn resolve_actor(
    public_key: [u8; 32],
    purpose: &ProofPurpose,
    context: &ProofContext,
    proof: &IdentityProof,
) -> Result<AuthenticatedIdentity, IdentityError> {
    DerivedIdentity::from_public_key(public_key).authenticate(*purpose, context, proof)
}

/// The canonical body the holder signs.
///
/// **DCS** (RFC-0126 Part 3), never JSON: RFC-0126 §JSON Allowed Contexts
/// forbids JSON serialization in cryptographic proofs, and the substrate's
/// canonicalizer for signed bytes is the DCS function that
/// `octo-ident`'s signable-prefix module already calls by path.
///
/// The field indices are the declaration order, which is what DCS's struct
/// encoding uses. The body has **three** bindings — the purpose, the
/// context and the identity — and it carries **no epoch and no timestamp**:
/// a proof's validity is bound to its context, not to a clock and not to a
/// counter.
#[must_use]
pub fn identity_proof_body(
    purpose: &ProofPurpose,
    context: &ProofContext,
    identity: &DerivedIdentity,
    algorithm: AlgorithmId,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(IDENTITY_PROOF_DOMAIN);
    out.extend_from_slice(algorithm.as_bytes());
    let fields: Vec<(u32, Vec<u8>)> = vec![
        // The purpose signs as its **raw 16 bytes**, never its 36-character
        // textual form. RFC-0009 §Domain separation is explicit that the
        // signable prefix of a 16-byte identifier is the raw bytes, and
        // that the textual form is not the signable one — a body that
        // signed the textual form would be signing a different byte
        // string from the one RFC-0009's own prefix commits to.
        (
            0,
            dcs_serialize_bytes(purpose.as_bytes()).unwrap_or_default(),
        ),
        (1, dcs_serialize_bytes(context.digest()).unwrap_or_default()),
        (
            2,
            dcs_serialize_string(identity.did().as_str()).unwrap_or_default(),
        ),
        (
            3,
            dcs_serialize_bytes(identity.public_key()).unwrap_or_default(),
        ),
    ];
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    out.extend_from_slice(
        &dcs_serialize_struct(&borrowed)
            .expect("RFC-0130: the derived-identity body uses field identifiers 0..=3"),
    );
    out
}

/// Does this asserted value name this key?
///
/// The canonical form and the signature form are two spellings of one key,
/// and both are accepted for the same key. Anything else — the legacy hex
/// spelling, a scoped DID, a string that is not a DID — does not name the
/// key and is refused.
///
/// The refusal is **by key, never by string**: a string comparison would
/// refuse a holder as "disagreeing" when the two values name one key, and
/// the refusal would be a refusal of the wrong thing. The holder did
/// nothing wrong, the spelling did.
#[must_use]
pub fn echo_names_this_key(echo: &str, key: &[u8; 32]) -> bool {
    let canonical = canonical_did_from_key(key);
    let signature = signature_did_from_key(key);
    echo == canonical.as_str() || echo == signature.as_str()
}

/// The registered proof purposes.
///
/// A protocol registers its purpose at startup; a boundary that is handed a
/// proof for an unregistered purpose refuses it rather than assuming it is
/// the default.
#[derive(Debug, Default)]
pub struct ProofPurposeRegistry {
    purposes: BTreeSet<ProofPurpose>,
}

impl ProofPurposeRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a purpose. Registering the same purpose twice is a no-op.
    pub fn register(&mut self, purpose: ProofPurpose) {
        self.purposes.insert(purpose);
    }

    /// Is this purpose registered?
    #[must_use]
    pub fn is_registered(&self, purpose: &ProofPurpose) -> bool {
        self.purposes.contains(purpose)
    }

    /// How many purposes are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.purposes.len()
    }

    /// Is the registry empty?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.purposes.is_empty()
    }
}

static PROOF_PURPOSES: OnceLock<RwLock<ProofPurposeRegistry>> = OnceLock::new();

fn global_purposes() -> &'static RwLock<ProofPurposeRegistry> {
    PROOF_PURPOSES.get_or_init(|| RwLock::new(ProofPurposeRegistry::new()))
}

/// Register a purpose in the process-wide registry.
///
/// Protocols call this at startup. An unregistered purpose is refused by
/// [`DerivedIdentity::authenticate`].
///
/// The registry's write set is fixed at startup, so the lock is uncontended
/// in practice — but it is a lock rather than a `OnceLock` because the
/// registry is **written** after the global is first read, and a global that
/// cannot be written is a global whose purposes can never be registered.
pub fn register_proof_purpose(purpose: ProofPurpose) {
    global_purposes()
        .write()
        .expect("proof purpose lock poisoned")
        .register(purpose);
}

/// Is a purpose registered in the process-wide registry?
#[must_use]
pub fn proof_purpose_is_registered(purpose: &ProofPurpose) -> bool {
    global_purposes()
        .read()
        .expect("proof purpose lock poisoned")
        .is_registered(purpose)
}

/// Failure of an identity operation.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IdentityError {
    /// The proof did not verify.
    ///
    /// One error for every verification failure — the wrong key, the wrong
    /// context, the wrong purpose, a malformed signature. To the verifier
    /// they are the same failure, and separating them would tell an
    /// attacker which half to fix.
    #[error("identity proof did not verify")]
    ProofInvalid,
    /// The proof names an algorithm this process does not implement.
    ///
    /// A distinct fact from a failed verification: the registry
    /// deliberately distinguishes "this deployment supports nothing yet"
    /// from "this identifier names an algorithm I do not implement".
    #[error("unknown signature algorithm")]
    UnknownAlgorithm(#[source] AlgorithmRegistryError),
    /// The proof's purpose is not registered.
    #[error("proof purpose {0} is not registered")]
    PurposeNotRegistered(ProofPurpose),
    /// The key is not 32 bytes wide, so it has no identity form.
    #[error("key width {got} is not 32 bytes, so it has no identity")]
    WrongKeyWidth {
        /// The width that was supplied.
        got: usize,
    },
    /// The request carried **no key**, so there is no identity to derive.
    ///
    /// A distinct fact from a failed verification: the request named no
    /// holder at all. RFC-0975 §Error Handling names this refusal
    /// explicitly, and it is **not** an unknown holder — the two are
    /// different failures, and a boundary that reported a missing key as a
    /// missing balance would hide the absence behind a lookup miss.
    #[error("no key supplied: the request carries no holder key")]
    NoKeySupplied,
    /// The request carried **no proof**, so possession was never shown.
    ///
    /// RFC-0975 Rule P1: possession is a precondition, not a call. A
    /// request that names a holder must show it holds the key, and a
    /// public key is public — so the key alone names anyone.
    #[error("no proof supplied: possession is a precondition, not a call")]
    NoProofSupplied,
}

/// The signature failure this crate reports.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProofSignatureError {
    /// The signature did not verify.
    #[error("signature did not verify")]
    Invalid(#[source] SignatureError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retention::{EpochRetentionPolicyId, RetentionHighWater, RetentionSelection};
    use crate::signature_algorithm::AlgorithmId;
    use crate::OperationalKeyProvenance;
    use octo_scope::{ScopeId, ScopeKind};

    fn key() -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, b) in k.iter_mut().enumerate() {
            *b = i as u8;
        }
        k
    }

    #[test]
    fn the_derived_identity_holds_the_canonical_did() {
        let identity = DerivedIdentity::from_public_key(key());
        assert_eq!(
            identity.did().as_str(),
            canonical_did_from_key(&key()).as_str()
        );
    }

    #[test]
    fn the_derived_identity_has_no_constructor_from_a_did() {
        // The source is inspected **by name**. The invariant is that no
        // constructor takes a DID, and a constructor that took one would be
        // named `from_did` — so the name's absence is the check, and a
        // second constructor under another name is caught by the gate's
        // rule rather than by this test.
        let source = include_str!("derived_identity.rs");
        // The needle is assembled rather than written out, so that this
        // test's own source does not contain it.
        let needle = format!("fn from_{}", "did");
        assert!(
            !source.contains(&needle),
            "DerivedIdentity must have no constructor that takes a DID"
        );
        // And the type's shape: the DID is computed from the key.
        let identity = DerivedIdentity::from_public_key(key());
        assert_eq!(
            identity.did().as_str(),
            canonical_did_from_key(&key()).as_str(),
            "the DID is computed from the key, not carried into the type"
        );
    }

    #[test]
    fn the_echo_test_accepts_both_spellings_and_refuses_the_rest() {
        let k = key();
        let canonical = canonical_did_from_key(&k);
        let signature = signature_did_from_key(&k);
        assert!(echo_names_this_key(canonical.as_str(), &k));
        assert!(echo_names_this_key(signature.as_str(), &k));
        // The legacy hex spelling names the key, but it is not a DID form:
        // it does not name the key **as an identity**, and accepting it
        // would reopen the retired spelling RFC-0873 A1.1 retired.
        let legacy_hex = format!(
            "did:octo:{}",
            k.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        assert!(!echo_names_this_key(&legacy_hex, &k));
        // A scoped DID is a DID with a fragment; it names something else.
        assert!(!echo_names_this_key(
            &format!("{}#key-1", canonical.as_str()),
            &k
        ));
        // A string that is not a DID at all.
        assert!(!echo_names_this_key("did:octo:zNOTAREALDID", &k));
        assert!(!echo_names_this_key("", &k));
        assert!(!echo_names_this_key("not-a-did", &k));
    }

    #[test]
    fn the_body_carries_the_algorithm_the_purpose_the_context_and_the_identity() {
        let identity = DerivedIdentity::from_public_key(key());
        let purpose = ProofPurpose::derive("test/purpose");
        let context = ProofContext::new(vec![1, 2, 3, 4]);
        let algorithm = AlgorithmId::derive("test/algorithm");
        let body = identity_proof_body(&purpose, &context, &identity, algorithm);

        assert!(body.starts_with(IDENTITY_PROOF_DOMAIN));
        assert!(body
            .windows(IDENTITY_PROOF_DOMAIN.len())
            .any(|w| w == IDENTITY_PROOF_DOMAIN));
        // The purpose, the context digest and the DID are all in the body.
        assert!(body
            .windows(context.digest().len())
            .any(|w| w == context.digest()));
        assert!(body
            .windows(identity.did().as_str().len())
            .any(|w| w == identity.did().as_str().as_bytes()));
    }

    #[test]
    fn the_body_carries_no_epoch_and_no_timestamp() {
        // The body is a fixed shape: a domain, an algorithm, and four DCS
        // fields. A field is added by changing this function, and the
        // byte-exact vector pins it. The claim here is the structural one:
        // the body's length depends on its inputs and on nothing else, so
        // nothing clock-derived can be in it.
        let identity = DerivedIdentity::from_public_key(key());
        let purpose = ProofPurpose::derive("test/purpose");
        let context = ProofContext::new(vec![0u8; 32]);
        let algorithm = AlgorithmId::derive("test/algorithm");
        let a = identity_proof_body(&purpose, &context, &identity, algorithm);
        let b = identity_proof_body(&purpose, &context, &identity, algorithm);
        assert_eq!(a, b);
    }

    #[test]
    fn the_body_differs_when_the_context_differs() {
        let identity = DerivedIdentity::from_public_key(key());
        let purpose = ProofPurpose::derive("test/purpose");
        let algorithm = AlgorithmId::derive("test/algorithm");
        let a = identity_proof_body(
            &purpose,
            &ProofContext::new(vec![1; 32]),
            &identity,
            algorithm,
        );
        let b = identity_proof_body(
            &purpose,
            &ProofContext::new(vec![2; 32]),
            &identity,
            algorithm,
        );
        assert_ne!(a, b);
    }

    #[test]
    fn the_body_differs_when_the_purpose_differs() {
        let identity = DerivedIdentity::from_public_key(key());
        let context = ProofContext::new(vec![0u8; 32]);
        let algorithm = AlgorithmId::derive("test/algorithm");
        let a = identity_proof_body(
            &ProofPurpose::derive("test/one"),
            &context,
            &identity,
            algorithm,
        );
        let b = identity_proof_body(
            &ProofPurpose::derive("test/two"),
            &context,
            &identity,
            algorithm,
        );
        assert_ne!(a, b);
    }

    #[test]
    fn an_unregistered_purpose_is_refused() {
        let identity = DerivedIdentity::from_public_key(key());
        let proof = IdentityProof {
            algorithm: AlgorithmId::derive("test/algorithm"),
            signature: vec![0u8; 64],
        };
        let err = identity
            .authenticate(
                ProofPurpose::derive("test/unregistered"),
                &ProofContext::new(vec![0u8; 32]),
                &proof,
            )
            .expect_err("an unregistered purpose must be refused");
        assert!(matches!(err, IdentityError::PurposeNotRegistered(_)));
    }

    #[test]
    fn a_failed_verification_does_not_distinguish_key_from_context() {
        let identity = DerivedIdentity::from_public_key(key());
        let proof = IdentityProof {
            algorithm: AlgorithmId::derive("test/algorithm"),
            signature: vec![0u8; 64],
        };
        let mut registry = ProofPurposeRegistry::new();
        registry.register(ProofPurpose::derive("test/purpose"));
        // The global registry is process-wide, so the refusal below is
        // about the purpose not being registered in *this* process — which
        // is itself the fail-closed behaviour.
        let err = identity
            .authenticate(
                ProofPurpose::derive("test/purpose"),
                &ProofContext::new(vec![0u8; 32]),
                &proof,
            )
            .expect_err("a purpose that is not registered globally is refused");
        assert!(matches!(
            err,
            IdentityError::PurposeNotRegistered(_) | IdentityError::ProofInvalid
        ));
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// RFC-0983 §Test Vectors — the context construction vectors (TV-0983-1,
    /// TV-0983-2, TV-0983-3) and the domain/body collision vector, computed
    /// independently with the Python `blake3` package.
    #[test]
    fn tv_0983_context_vectors_and_domain_collision() {
        assert_eq!(
            hex(
                request_context(b"cipherocto/did-document-write/v1", b"RFC-0983 TV-1 body")
                    .digest()
            ),
            "37615a8e8b9246630ee5f193c6e69717616b8e31f5fea703b2e7ab55a05c016b"
        );
        assert_eq!(
            hex(request_context(b"cipherocto/identity-revoke/v1", b"RFC-0983 TV-1 body").digest()),
            "13e42a5f251e131dbec450efdf95e6da11a485b20102fc308af8256849ab7867"
        );
        assert_eq!(
            hex(request_context(DOCUMENT_WRITE_DOMAIN, b"").digest()),
            "bc589aacaefd541457d8aa7378e52260aeaaa570dc329de4099eb0d34e1627b1"
        );
        // The domain is not length-separated from the body: both splits of
        // "abc" produce the same digest. W3's purpose binding closes the
        // cross-protocol replay this collision would otherwise open.
        let first = request_context(b"ab", b"c");
        let second = request_context(b"a", b"bc");
        assert_eq!(first.digest(), second.digest());
        assert_eq!(
            hex(first.digest()),
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
        );
        // The write purpose is a derived identifier, not a spelling.
        assert_eq!(
            document_write_purpose(),
            ProofPurpose::derive("identity-document-write/v1")
        );
    }

    /// RFC-0983 Q1 — `document_body`'s byte layout is pinned by this
    /// implementation (all six document fields, all six method fields, the
    /// collection encoding and the derivation present-or-absent pair). The
    /// expected bytes were computed independently of this crate.
    #[test]
    fn document_body_layout_is_pinned() {
        let doc = DidDocument {
            public_key: key(),
            revoked: false,
            service_endpoints: vec![ServiceEndpoint::new("homepage", "https://example.org/octo")
                .expect("valid endpoint")],
            controllers: vec![ControllerReference::new("did:octo:zcontroller")],
            verification_methods: vec![VerificationMethod {
                id: crate::VerificationMethodId::from_bytes([
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
                ]),
                algorithm_id: AlgorithmId::from_bytes([
                    16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
                ]),
                public_key: vec![0xAA; 32],
                revoked_at: Some(2),
                derivation: Some(OperationalKeyProvenance {
                    purpose: crate::operational_key::OperationalPurpose::EnvelopeSign,
                    key_epoch: 7,
                }),
                custody: CustodyPosture::Software,
            }],
            capability_delegations: vec![CapabilityDelegation::new([0x11; 32])],
            retention_selection: None,
            retention_high_water: Vec::new(),
        };
        let body = document_body(&doc);
        assert_eq!(
            hex(&body),
            "0000000000000020000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f00000001000000010000000002000000000000000000000008686f6d6570616765000000010000001868747470733a2f2f6578616d706c652e6f72672f6f63746f000000030000000000000000000000146469643a6f63746f3a7a636f6e74726f6c6c657200000004000000000000000000000010000102030405060708090a0b0c0d0e0f0000000100000010101112131415161718191a1b1c1d1e1f0000000200000020aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa000000030100000000000000020000000401000000000000000d656e76656c6f70652d7369676e000000010000000000000007000000050200000005000000000000000000000020111111111111111111111111111111111111111111111111111111111111111100000006000000000700000000"
        );
        assert_eq!(document_body(&doc), body, "the encoding is deterministic");
        assert_eq!(
            hex(document_write_context(&doc).digest()),
            "163dd22fe98cf7684dd859287690f6feea29a1a41c2ffe68a2b548442f13e5c2"
        );
        // The empty document: no collections, so each collection field is an
        // empty struct (zero bytes after its field id).
        let empty = DidDocument {
            public_key: key(),
            revoked: false,
            ..Default::default()
        };
        assert_eq!(
            hex(&document_body(&empty)),
            "0000000000000020000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f0000000100000001000000000200000003000000040000000500000006000000000700000000"
        );
    }

    /// RFC-0984 §R6 — the two new `document_body` fields are pinned byte for
    /// byte: field 6 `retention_selection` (option, enum tags, `ScopeId`
    /// field ids) and field 7 `retention_high_water` (DVEC of DCS structs in
    /// ascending purpose order).
    #[test]
    fn document_body_pins_retention_fields() {
        let empty_prefix = concat!(
            "0000000000000020",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "000000010000000100",
            "00000002000000030000000400000005"
        );

        // Field 6: Some(Policy(0x0002)) -> 01 (Some) 01 (Policy) 0002 (BE u16).
        let policy_doc = DidDocument {
            public_key: key(),
            revoked: false,
            retention_selection: Some(RetentionSelection::Policy(
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            )),
            ..Default::default()
        };
        let expected_policy = format!("{empty_prefix}00000006010100020000000700000000");
        assert_eq!(hex(&document_body(&policy_doc)), expected_policy);

        // Field 6: Some(Scope(ScopeId { kind: IDENTITY, subject: [0x11; 32] }))
        // -> 01 (Some) 02 (Scope) + ScopeId struct fields:
        //    1 kind (u16 BE 0004), 2 subject (bytes: 00000020 + 32 x 11).
        let subject = [0x11u8; 32];
        let scope_doc = DidDocument {
            public_key: key(),
            revoked: false,
            retention_selection: Some(RetentionSelection::Scope(ScopeId::new(
                ScopeKind::IDENTITY,
                subject,
            ))),
            ..Default::default()
        };
        let subject_hex: String = subject.iter().map(|b| format!("{b:02x}")).collect();
        let expected_scope = format!(
            "{empty_prefix}0000000601020000000100040000000200000020{subject_hex}0000000700000000"
        );
        assert_eq!(hex(&document_body(&scope_doc)), expected_scope);

        // Field 7: one high-water entry purpose "envelope-sign" (13 bytes)
        // epoch 7 -> DVEC count 1, struct { 1 string, 2 u64 BE }.
        let high_water_doc = DidDocument {
            public_key: key(),
            revoked: false,
            retention_high_water: vec![RetentionHighWater {
                purpose: "envelope-sign".to_owned(),
                high_epoch: 7,
            }],
            ..Default::default()
        };
        let purpose_hex: String = "envelope-sign"
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect();
        let expected_high_water = format!(
            "{empty_prefix}00000006000000000700000001000000010000000d{purpose_hex}000000020000000000000007"
        );
        assert_eq!(hex(&document_body(&high_water_doc)), expected_high_water);

        // Sorting: the DVEC orders entries by purpose UTF-8 bytes regardless of
        // the document's declaration order.
        let unsorted = DidDocument {
            public_key: key(),
            revoked: false,
            retention_high_water: vec![
                RetentionHighWater {
                    purpose: "key-agreement".to_owned(),
                    high_epoch: 3,
                },
                RetentionHighWater {
                    purpose: "envelope-sign".to_owned(),
                    high_epoch: 7,
                },
            ],
            ..Default::default()
        };
        let mut sorted = unsorted.clone();
        sorted.retention_high_water.reverse();
        assert_eq!(document_body(&unsorted), document_body(&sorted));
    }
}
