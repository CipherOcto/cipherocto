//! Test-only signing fixtures for `octo-ident`'s own unit tests.
//!
//! `octo-ident` deliberately carries no algorithm dependency: Layer E
//! algorithms (such as `octo-algo-ed25519`) register into the Layer B
//! registry, not the reverse. Unit tests that exercise a real proof therefore
//! need a small in-crate Ed25519 verifier backed by the dev-only
//! `ed25519-dalek` dependency, so the proof is genuinely signed and verified
//! rather than asserted.

use std::sync::Arc;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::signature_algorithm::{
    bootstrap_additional, AlgorithmId, SignatureAlgorithm, SignatureError, ZkSupport,
};
use crate::{identity_proof_body, IdentityProof, ProofContext, ProofPurpose};

const TEST_ED25519_NAME: &str = "test-ed25519";

#[must_use]
pub(crate) fn algorithm_id() -> AlgorithmId {
    AlgorithmId::derive(TEST_ED25519_NAME)
}

struct TestEd25519;

impl SignatureAlgorithm for TestEd25519 {
    fn id(&self) -> AlgorithmId {
        algorithm_id()
    }

    fn name(&self) -> &'static str {
        TEST_ED25519_NAME
    }

    fn public_key_len(&self) -> usize {
        32
    }

    fn signature_len(&self) -> usize {
        64
    }

    fn zk_support(&self) -> ZkSupport {
        ZkSupport::None
    }

    fn verify(
        &self,
        public_key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), SignatureError> {
        if public_key.len() != 32 {
            return Err(SignatureError::BadKeyLength {
                alg: TEST_ED25519_NAME,
                got: public_key.len(),
                expected: 32,
            });
        }
        if signature.len() != 64 {
            return Err(SignatureError::BadSignatureLength {
                alg: TEST_ED25519_NAME,
                got: signature.len(),
                expected: 64,
            });
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(public_key);
        let verifying = VerifyingKey::from_bytes(&key)
            .map_err(|_| SignatureError::Invalid(TEST_ED25519_NAME))?;
        let mut sig = [0u8; 64];
        sig.copy_from_slice(signature);
        verifying
            .verify_strict(message, &Signature::from_bytes(&sig))
            .map_err(|_| SignatureError::Invalid(TEST_ED25519_NAME))
    }
}

pub(crate) fn install() {
    let _ = bootstrap_additional(vec![Arc::new(TestEd25519)]);
}

#[must_use]
pub(crate) fn sample_signing_key(seed: u8) -> SigningKey {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    SigningKey::from_bytes(&bytes)
}

#[must_use]
pub(crate) fn sample_public_key(seed: u8) -> [u8; 32] {
    sample_signing_key(seed).verifying_key().to_bytes()
}

/// Produce a real proof over `purpose` and `context` for `seed`.
#[must_use]
pub(crate) fn proof_over(
    seed: u8,
    purpose: &ProofPurpose,
    context: &ProofContext,
) -> IdentityProof {
    let signing_key = sample_signing_key(seed);
    let public_key = signing_key.verifying_key().to_bytes();
    let identity = crate::DerivedIdentity::from_public_key(public_key);
    let algorithm = algorithm_id();
    let body = identity_proof_body(purpose, context, &identity, algorithm);
    IdentityProof {
        algorithm,
        signature: signing_key.sign(&body).to_bytes().to_vec(),
    }
}
