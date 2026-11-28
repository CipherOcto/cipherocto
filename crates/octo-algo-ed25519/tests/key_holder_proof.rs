//! RFC-0976 — a key-holder proof, end to end.
//!
//! The substrate's own tests can check the body's bytes and the
//! derivation, but they cannot check **possession**: verifying a signature
//! needs an algorithm, and the algorithm lives in `octo-algo-ed25519` —
//! which depends on `octo-ident`, so `octo-ident` cannot depend on it
//! back. The proof's whole point is that a signature under a real key
//! verifies against the identity that key derives, and that is what this
//! file checks.
//!
//! The negatives matter as much as the positive: a proof made for one
//! context must not verify in another, a proof made by another key must not
//! verify at all, and a proof must not verify for a purpose it was not
//! made for.

use ed25519_dalek::{Signer, SigningKey};
use octo_algo_ed25519::Ed25519Algorithm;
use octo_ident::{
    identity_proof_body, AlgorithmId, AuthenticatedIdentity, DerivedIdentity, IdentityError,
    IdentityProof, ProofContext, ProofPurpose,
};

fn install_algorithm() -> AlgorithmId {
    // The registry is process-wide and installs once. A second install of
    // the same set is accepted; a different set is not. The test binary
    // installs it once and every test reads it.
    let _ = octo_algo_ed25519::install();
    Ed25519Algorithm::shared().id()
}

fn signing_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn context(byte: u8) -> ProofContext {
    ProofContext::new(vec![byte; 32])
}

#[test]
fn a_holder_proves_possession_and_the_boundary_authenticates_it() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/possession");
    octo_ident::register_proof_purpose(purpose);

    let signing = signing_key(7);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let ctx = context(1);
    let body = identity_proof_body(&purpose, &ctx, &identity, algorithm);
    let signature = signing.sign(&body).to_bytes().to_vec();

    let proof = IdentityProof {
        algorithm,
        signature,
    };
    let authenticated: AuthenticatedIdentity = identity
        .authenticate(purpose, &ctx, &proof)
        .expect("a proof by the holder verifies");

    assert_eq!(authenticated.did(), identity.did());
    assert_eq!(authenticated.public_key(), &public_key);
    assert_eq!(authenticated.proof(), &proof);
}

#[test]
fn a_proof_made_for_another_context_does_not_verify() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/other-context");
    octo_ident::register_proof_purpose(purpose);

    let signing = signing_key(8);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let made_for = context(1);
    let presented_for = context(2);
    let body = identity_proof_body(&purpose, &made_for, &identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: signing.sign(&body).to_bytes().to_vec(),
    };

    let err = identity
        .authenticate(purpose, &presented_for, &proof)
        .expect_err("a proof bound to one context must not verify in another");
    assert_eq!(err, IdentityError::ProofInvalid);
}

#[test]
fn a_proof_made_by_another_key_does_not_verify() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/other-key");
    octo_ident::register_proof_purpose(purpose);

    let signing = signing_key(9);
    let other = signing_key(10);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let ctx = context(3);
    // Signed by the OTHER key, over the first key's body.
    let body = identity_proof_body(&purpose, &ctx, &identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: other.sign(&body).to_bytes().to_vec(),
    };

    let err = identity
        .authenticate(purpose, &ctx, &proof)
        .expect_err("a proof by another key must not verify");
    assert_eq!(err, IdentityError::ProofInvalid);
}

#[test]
fn a_proof_made_for_another_purpose_does_not_verify() {
    let algorithm = install_algorithm();
    let made_for = ProofPurpose::derive("octo/test/purpose-a");
    let presented_for = ProofPurpose::derive("octo/test/purpose-b");
    octo_ident::register_proof_purpose(made_for);
    octo_ident::register_proof_purpose(presented_for);

    let signing = signing_key(11);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let ctx = context(4);
    let body = identity_proof_body(&made_for, &ctx, &identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: signing.sign(&body).to_bytes().to_vec(),
    };

    let err = identity
        .authenticate(presented_for, &ctx, &proof)
        .expect_err("a proof made for one purpose must not verify for another");
    assert_eq!(err, IdentityError::ProofInvalid);
}

#[test]
fn an_unregistered_purpose_is_refused_before_the_signature_is_checked() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/never-registered");

    let signing = signing_key(12);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let ctx = context(5);
    let body = identity_proof_body(&purpose, &ctx, &identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: signing.sign(&body).to_bytes().to_vec(),
    };

    let err = identity
        .authenticate(purpose, &ctx, &proof)
        .expect_err("an unregistered purpose is refused, not assumed to be the default");
    assert!(matches!(err, IdentityError::PurposeNotRegistered(_)));
}

#[test]
fn the_signature_is_bound_to_the_algorithm_it_names() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/algorithm-binding");
    octo_ident::register_proof_purpose(purpose);

    let signing = signing_key(13);
    let public_key = signing.verifying_key().to_bytes();
    let identity = DerivedIdentity::from_public_key(public_key);

    let ctx = context(6);
    // The body commits to the algorithm, so a body built for a DIFFERENT
    // algorithm does not verify under this one. A verifier that dispatched
    // on an algorithm the signature does not commit to would accept it, and
    // that is the gap mission `0009-e10` closed for the macaroon.
    let other_algorithm = AlgorithmId::derive("octo/test/other-algorithm");
    let body = identity_proof_body(&purpose, &ctx, &identity, other_algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: signing.sign(&body).to_bytes().to_vec(),
    };

    let err = identity
        .authenticate(purpose, &ctx, &proof)
        .expect_err("a body built for another algorithm must not verify");
    assert_eq!(err, IdentityError::ProofInvalid);
}

#[test]
fn a_superseded_key_derives_a_different_identity_and_does_not_verify() {
    let algorithm = install_algorithm();
    let purpose = ProofPurpose::derive("octo/test/rotation");
    octo_ident::register_proof_purpose(purpose);

    let old = signing_key(14);
    let new = signing_key(15);
    let old_identity = DerivedIdentity::from_public_key(old.verifying_key().to_bytes());
    let new_identity = DerivedIdentity::from_public_key(new.verifying_key().to_bytes());

    let ctx = context(7);
    // The proof names the OLD key and the OLD identity.
    let body = identity_proof_body(&purpose, &ctx, &old_identity, algorithm);
    let proof = IdentityProof {
        algorithm,
        signature: old.sign(&body).to_bytes().to_vec(),
    };

    // The successor's request does not verify against the old proof,
    // because the successor derives a different DID. Rotation needs no
    // counter: the derivation carries it.
    assert_ne!(old_identity.did(), new_identity.did());
    let err = new_identity
        .authenticate(purpose, &ctx, &proof)
        .expect_err("a superseded key's proof must not verify against the successor's identity");
    assert_eq!(err, IdentityError::ProofInvalid);
}
