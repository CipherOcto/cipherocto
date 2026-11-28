//! The holder a spend-ledger call names: the key, the proof that the key
//! is the holder's, the purpose the proof was made for, and the context
//! it was made in.
//!
//! ## Why this type exists
//!
//! The spend ledger's row is keyed by a holder DID, and the row's key is
//! the row's **primary key**: two spellings of one holder are two rows
//! and two balances, which is the split RFC-0873 Rule F9 exists to
//! prevent. So the ledger must never be handed a spelling.
//!
//! RFC-0975 Rule P1 closes that by making the **key** travel and the
//! identity **derived** at the boundary that can verify it. This type is
//! the carrier of that journey: it holds the key and the proof, and it
//! turns them into an [`AuthenticatedIdentity`] — or refuses.
//!
//! ## Why the context is part of the carrier and not of the ledger
//!
//! The context is the digest of the request the proof authorizes, and the
//! proof is recomputed over it at verification time. A ledger that took a
//! caller-supplied context would let the caller choose the bytes the proof
//! is checked against, and a proof captured from one request would then
//! verify in another. So the context is bound to the **request**, it is
//! computed by the protocol that owns the request, and it travels with
//! the proof inside this carrier.
//!
//! The carrier is therefore built by the protocol boundary (the
//! paid-query handler, the mint handler), never by the caller of the
//! ledger.

use std::sync::OnceLock;

use octo_ident::{AuthenticatedIdentity, IdentityError, IdentityProof, ProofContext, ProofPurpose};

/// The domain the paid-query request's context digest is taken under.
///
/// The domain separates this request's digest from every other digest in
/// the tree: a proof made for one request must not verify in another
/// (RFC-0976 Rule G4).
pub const PAID_QUERY_REQUEST_DOMAIN: &[u8] = b"cipherocto/paid-query-verify/v1";

/// The purpose a paid-query holder's proof is made for.
///
/// A proof is valid for exactly one purpose **and** one context, and the
/// purpose is what says the proof was made to drain a balance rather than
/// to mint a capability or to revoke an identity.
///
/// The purpose registers itself on first use. The registry is a set and a
/// register is an insert, so the register is idempotent — and a protocol
/// whose purpose had to be registered by a caller would have a purpose
/// that a caller could forget.
#[must_use]
pub fn paid_query_purpose() -> ProofPurpose {
    static PURPOSE: OnceLock<ProofPurpose> = OnceLock::new();
    *PURPOSE.get_or_init(|| {
        let purpose = ProofPurpose::derive("paid-query-verify/v1");
        octo_ident::register_proof_purpose(purpose);
        purpose
    })
}

/// Install what the paid-query path needs to verify a holder's proof.
///
/// The **purpose** is this protocol's own (RFC-0976's registry refuses an
/// unregistered purpose) and the **algorithm** is the one this deployment
/// verifies under (RFC-0009's registry fails closed on an algorithm it
/// does not know). Both installs are idempotent.
pub fn install_verification_requirements() {
    let _ = paid_query_purpose();
    let _ = octo_algo_ed25519::install();
}

/// The holder a ledger call names.
///
/// It holds the holder's **public key** and the holder's **key-holder
/// proof**. The identity is not a field: it is derived, by
/// [`LedgerHolder::authenticate`], from the key — and only a proof that
/// verifies produces one.
///
/// The key is optional because "a request that carries no key" is a
/// distinct refusal (RFC-0975 §Error Handling, `IdentityError::
/// NoKeySupplied`), and a refusal that cannot be represented cannot be
/// reported. The proof is **not** optional: possession is a precondition,
/// not a call (RFC-0975 Rule P1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerHolder {
    /// The holder's public key, or `None` when the request carries none.
    public_key: Option<[u8; 32]>,
    /// The holder's proof of possession, over the purpose and context
    /// below.
    proof: Option<IdentityProof>,
    /// The purpose the proof was made for.
    purpose: ProofPurpose,
    /// The context the proof was made in — the digest of the request the
    /// proof authorizes.
    context: ProofContext,
}

impl LedgerHolder {
    /// The holder of a request that carries a key and its proof.
    #[must_use]
    pub fn new(
        public_key: [u8; 32],
        proof: IdentityProof,
        purpose: ProofPurpose,
        context: ProofContext,
    ) -> Self {
        Self {
            public_key: Some(public_key),
            proof: Some(proof),
            purpose,
            context,
        }
    }

    /// A request that carries **no key**.
    ///
    /// The holder has no identity to derive, and the refusal is
    /// [`IdentityError::NoKeySupplied`] — not an unknown holder, and not a
    /// failed verification.
    #[must_use]
    pub fn without_key(purpose: ProofPurpose, context: ProofContext) -> Self {
        Self {
            public_key: None,
            proof: None,
            purpose,
            context,
        }
    }

    /// The holder's public key, if the request carried one.
    #[must_use]
    pub fn public_key(&self) -> Option<&[u8; 32]> {
        self.public_key.as_ref()
    }

    /// The purpose the proof was made for.
    #[must_use]
    pub fn purpose(&self) -> &ProofPurpose {
        &self.purpose
    }

    /// The context the proof was made in.
    #[must_use]
    pub fn context(&self) -> &ProofContext {
        &self.context
    }

    /// Derive the identity and verify the proof.
    ///
    /// This is the whole of the possession check: the identity is derived
    /// from the key (RFC-0976 B1) and the proof is verified against it
    /// (RFC-0976 B3). The signed body is **recomputed here**, so a caller
    /// cannot supply the bytes that are verified.
    ///
    /// # Errors
    /// - [`IdentityError::NoKeySupplied`] when the request carries no key.
    /// - [`IdentityError::NoProofSupplied`] when the request carries no
    ///   proof.
    /// - [`IdentityError::ProofInvalid`] when the proof does not verify
    ///   for this key, purpose and context. The diagnostic does **not**
    ///   distinguish the wrong key from the wrong context: to the verifier
    ///   they are the same failure.
    /// - [`IdentityError::UnknownAlgorithm`] and
    ///   [`IdentityError::PurposeNotRegistered`] when the process supports
    ///   neither the named algorithm nor the named purpose. Both are
    ///   fail-closed.
    pub fn authenticate(&self) -> Result<AuthenticatedIdentity, IdentityError> {
        let public_key = self.public_key.ok_or(IdentityError::NoKeySupplied)?;
        let proof = self.proof.as_ref().ok_or(IdentityError::NoProofSupplied)?;
        octo_ident::resolve_actor(public_key, &self.purpose, &self.context, proof)
    }
}
