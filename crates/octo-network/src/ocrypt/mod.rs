//! Overlay Cryptography (OCrypt) — RFC-0853
//!
//! Sovereign cryptographic layer for CipherOcto overlay networking.
//!
//! Provides:
//! - Sovereign overlay identity (platform-independent)
//! - Deterministic envelope encryption (ChaCha20-Poly1305)
//! - Session key establishment (X25519 + HKDF-BLAKE3)
//! - Mission-scoped key hierarchy
//! - Gateway attestation
//! - Onion relay extension (`orr::`, RFC-0858)
//! - Deterministic randomness derivation
//!
//! Core invariant: External platforms MUST NEVER be trusted for
//! confidentiality, authenticity, ordering, or integrity.

pub mod attestation;
pub mod envelope;
pub mod error;
pub mod identity;
pub mod mission;
pub mod randomness;
pub mod session;
pub mod suite;

pub use attestation::GatewayAttestation;
pub use envelope::{EncryptedEnvelope, EncryptionContext};
pub use error::CryptoError;
pub use identity::{OverlayIdentity, PlatformBinding};
pub use mission::MissionKeyHierarchy;
pub use randomness::{derive_deterministic_nonce, derive_deterministic_random};
pub use session::{
    decrypt, derive_consensus_nonce, derive_envelope_key, derive_nonce, derive_session_key,
    encrypt, x25519_shared_secret, SessionKeyMaterial, KEY_SIZE, NONCE_SIZE, TAG_SIZE,
};
pub use suite::{CryptoSuiteId, DEFAULT_SUITE};

/// HKDF-BLAKE3 key derivation (RFC-0853 §1.1, RFC-0858 §4.1).
///
/// # This is a re-export, not an implementation
///
/// The construction lives in `cipherocto-hkdf-blake3`, its Layer A home. It
/// used to be implemented here, which put it **above** `octo-ident` and
/// `octo-sync` — neither of which can depend on this crate — and `octo-sync`
/// wrote its own derivation in consequence. See mission
/// `the-mission-key-ring-is-not-the-kdf-its-own-spec-names`.
///
/// The signature is unchanged so that every caller in this crate keeps
/// compiling; the error is mapped into this crate's [`CryptoError`].
///
/// # Errors
/// [`CryptoError::KeyDerivationFailure`] when the requested output exceeds what
/// the construction can produce — at most 255 blocks of 32 bytes. A Class A
/// derivation MUST NOT abort the process, so an over-long request is an error
/// rather than a panic.
pub fn hkdf_blake3(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    output: &mut [u8],
) -> Result<(), CryptoError> {
    cipherocto_hkdf_blake3::hkdf_blake3(salt, ikm, info, output).map_err(|_| {
        CryptoError::KeyDerivationFailure {
            stage: "hkdf_blake3_output_length",
        }
    })
}
