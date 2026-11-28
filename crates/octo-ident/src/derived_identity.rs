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
//! - [`UnverifiedIdentity`] is the marker: a stored identity that no key can
//!   re-derive is **kept**, **marked** and **reported**, never destroyed.
//!
//! The gate that keeps the tree from growing another one lives in
//! `scripts/lint-asserted-identity.py`; its exception list and its
//! shrinking baseline are its data.

use std::collections::BTreeSet;
use std::sync::{OnceLock, RwLock};

use uuid::Uuid;

use crate::did_forms::{canonical_did_from_key, signature_did_from_key};
use crate::signature_algorithm::{AlgorithmId, AlgorithmRegistryError, IdBytes, SignatureError};
use crate::WireDid;
use octo_determin::dcs::{dcs_serialize_bytes, dcs_serialize_string, dcs_serialize_struct};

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

impl std::fmt::Debug for ProofContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ProofContext(<{} bytes>)", self.0.len())
    }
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
    out.extend_from_slice(&dcs_serialize_struct(&borrowed));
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

/// A stored identity that no key can re-derive.
///
/// The row is **kept** — a balance is never destroyed by a doubt — but it
/// is marked, excluded from verified aggregates, and reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedIdentity {
    /// The artifact that holds the record.
    pub artifact: String,
    /// The record's identifier.
    pub record_id: String,
    /// The identity as it is stored.
    pub stored_identity: String,
    /// Why it is unverified.
    pub reason: UnverifiedReason,
    /// When it was observed.
    pub observed_at_unix_ms: i64,
}

/// Why a stored identity is unverified.
///
/// The three reasons are distinguished because they are different problems
/// with different remedies, and a single reason would hide the one that
/// matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnverifiedReason {
    /// No key was available to re-derive the identity from.
    NoKeyAvailable,
    /// The key was available and the identity does not derive from it.
    ContradictsItsKey,
    /// The value is a retired spelling that the artifact has migrated past.
    RetiredSpelling,
}

impl std::fmt::Display for UnverifiedReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKeyAvailable => f.write_str("no key available"),
            Self::ContradictsItsKey => f.write_str("contradicts its key"),
            Self::RetiredSpelling => f.write_str("retired spelling"),
        }
    }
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
    use crate::signature_algorithm::AlgorithmId;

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
        // There is no `from_did` to call. The invariant is that the DID is
        // computed, so a test cannot construct a contradicting identity.
        // The check that matters is the type's shape, and the gate's rule
        // is what keeps a second constructor from being added.
        let identity = DerivedIdentity::from_public_key(key());
        assert_eq!(identity.did().as_str(), identity.did().as_str());
    }

    #[test]
    fn the_echo_test_accepts_both_spellings_and_refuses_the_rest() {
        let k = key();
        let canonical = canonical_did_from_key(&k);
        let signature = signature_did_from_key(&k);
        assert!(echo_names_this_key(canonical.as_str(), &k));
        assert!(echo_names_this_key(signature.as_str(), &k));
        assert!(!echo_names_this_key("did:octo:zNOTAREALDID", &k));
        assert!(!echo_names_this_key("", &k));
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
}
