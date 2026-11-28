//! Test fixtures for the Ed25519-backed identity substrate.
//!
//! ## Why this module exists
//!
//! An [`octo_ident::AuthenticatedIdentity`] cannot be **built** — it can
//! only be **earned**: the only constructor is the one a verified proof
//! reaches. That is the property the whole RFC-0975 family rests on, and
//! it means a test fixture cannot conjure an identity the way it conjures
//! a DID.
//!
//! So the fixture **signs**. This crate is the one that holds
//! `ed25519-dalek`, so it is the one place that can produce a proof that
//! verifies under the substrate's own rules: the body is built by
//! [`octo_ident::identity_proof_body`] (the substrate's canonical DCS
//! body, not a hand-rolled one), signed with the fixture's key, and then
//! checked by the substrate's own verification path. A fixture that
//! hand-assembled an `AuthenticatedIdentity` would be asserting the very
//! thing the tests exist to check.
//!
//! The same precedent as `octo_ident::test_helpers`: a plain module, not a
//! feature, so every crate in the tree can reach the same fixture.
//!
//! ## Usage
//!
//! ```ignore
//! use octo_algo_ed25519::test_helpers::sample_authenticated_identity;
//! use octo_ident::{ProofContext, ProofPurpose};
//!
//! let purpose = ProofPurpose::derive("test/purpose");
//! let context = ProofContext::new(vec![0u8; 32]);
//! let identity = sample_authenticated_identity(7, &purpose, &context).expect("signs");
//! assert_eq!(identity.did(), &octo_ident::canonical_did_from_key(identity.public_key()));
//! ```

use ed25519_dalek::{Signer, SigningKey};
use octo_ident::{
    identity_proof_body, AuthenticatedIdentity, DerivedIdentity, IdentityProof, ProofContext,
    ProofPurpose,
};

use crate::{ed25519_algorithm_id, install};

/// A holder's signing key, deterministic per `seed`.
///
/// The seed is expanded the same way `octo_ident::test_helpers::sample_did`
/// expands its own, so a fixture's key and its DID are stable across
/// processes and across runs.
#[must_use]
pub fn sample_signing_key(seed: u8) -> SigningKey {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    SigningKey::from_bytes(&bytes)
}

/// An **authenticated** identity: the holder's key, and a proof over the
/// given purpose and context that the substrate verifies.
///
/// The fixture installs the Ed25519 algorithm and registers the purpose
/// first — both are idempotent — so the verification that follows is the
/// substrate's real path, including its fail-closed refusals.
///
/// # Errors
/// Returns the install error if the algorithm cannot be registered, and
/// the identity error if the proof does not verify. A fixture that cannot
/// sign has nothing to offer a test, so both are errors rather than
/// panics.
pub fn sample_authenticated_identity(
    seed: u8,
    purpose: &ProofPurpose,
    context: &ProofContext,
) -> Result<AuthenticatedIdentity, String> {
    install().map_err(|e| format!("ed25519 install: {e}"))?;
    octo_ident::register_proof_purpose(*purpose);

    let signing_key = sample_signing_key(seed);
    let public_key = signing_key.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);
    let algorithm = ed25519_algorithm_id();
    let body = identity_proof_body(purpose, context, &identity, algorithm);
    let signature = signing_key.sign(&body).to_bytes().to_vec();
    let proof = IdentityProof {
        algorithm,
        signature,
    };
    identity
        .authenticate(*purpose, context, &proof)
        .map_err(|e| format!("the fixture's own proof did not verify: {e}"))
}

/// The holder's **public key** for the fixture at `seed`.
///
/// The same key `sample_authenticated_identity` uses, so a test can build
/// a request that names this holder.
#[must_use]
pub fn sample_public_key(seed: u8) -> [u8; 32] {
    sample_signing_key(seed).verifying_key().to_bytes()
}

/// A proof over the given purpose and context — made **without** being
/// checked.///
/// This is the fixture for a proof that must **not** verify: sign under
/// one context and present it under another, and the verification
/// recomputes the body and refuses. The proof is genuine (the key really
/// signed it) and it is still wrong for the request it is presented in,
/// which is exactly the case the substrate's context binding exists to
/// catch.
#[must_use]
pub fn sample_proof_over(
    seed: u8,
    purpose: &ProofPurpose,
    context: &ProofContext,
) -> IdentityProof {
    let signing_key = sample_signing_key(seed);
    let public_key = signing_key.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);
    let algorithm = ed25519_algorithm_id();
    let body = identity_proof_body(purpose, context, &identity, algorithm);
    IdentityProof {
        algorithm,
        signature: signing_key.sign(&body).to_bytes().to_vec(),
    }
}

/// An authenticated identity for a holder whose **seed** is `seed`.
///
/// The 32 bytes are the signing key's seed, so the holder's public key
/// is the one that seed derives — which is what a fixture that already
/// owns a key (a storage vector's fixed key, say) needs: it can hold
/// the identity of a key it chose rather than of a key the fixture
/// numbered.
///
/// # Errors
/// Returns the install error if the algorithm cannot be registered, and
/// the identity error if the proof does not verify.
pub fn sample_authenticated_identity_for_seed(
    seed: [u8; 32],
    purpose: &ProofPurpose,
    context: &ProofContext,
) -> Result<AuthenticatedIdentity, String> {
    install().map_err(|e| format!("ed25519 install: {e}"))?;
    octo_ident::register_proof_purpose(*purpose);

    let signing_key = SigningKey::from_bytes(&seed);
    let public_key = signing_key.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);
    let algorithm = ed25519_algorithm_id();
    let body = identity_proof_body(purpose, context, &identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: signing_key.sign(&body).to_bytes().to_vec(),
    };
    identity
        .authenticate(*purpose, context, &proof)
        .map_err(|e| format!("the fixture's own proof did not verify: {e}"))
}

/// The holder's **public key** for the fixture whose seed is `seed`.
#[must_use]
pub fn sample_public_key_for_seed(seed: [u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(&seed).verifying_key().to_bytes()
}
