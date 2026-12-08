//! The carrier-envelope signing boundary (Layer D substrate).
//!
//! `octo-transport` is substrate only: it owns no key and does not interpret
//! envelope semantics — `request_response`'s module doc already records that
//! signing is a consumer responsibility at Layer A/B. A bridge that must put a
//! signed carrier envelope on the wire therefore takes a signer from its
//! caller rather than reaching past the layer boundary to a crypto crate.

use crate::sender::TransportError;

/// Signs the carrier envelope a bridge puts on the wire.
///
/// RFC-0850's `DeterministicEnvelope` carries a 64-byte Ed25519 signature, and
/// every verifying adapter checks it against **`envelope.source_peer`** — see
/// `octo-adapter-webrtc` and `octo-adapter-reddit`, which both call
/// `env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)`.
/// So the key this trait exposes is the value the bridge writes into
/// `source_peer`: it is the **verification key**, not a free-form identifier,
/// and a bridge cannot substitute a key id for it.
///
/// An implementation must produce a signature that
/// `DeterministicEnvelope::verify` accepts for [`EnvelopeSigner::public_key`]
/// over exactly the bytes it is handed. A consumer typically wraps its Layer-B
/// `octo_wallet::identity::IdentityKey`, whose `sign` output already verifies
/// through `octo_algo_ed25519::verify_dispatch` on the node-envelope path.
pub trait EnvelopeSigner: Send + Sync {
    /// The Ed25519 public key this signer signs with.
    ///
    /// The bridge writes this into `source_peer`, **overriding** whatever the
    /// caller's `SendContext` named. `derive_envelope_id` covers
    /// `source_peer`, so the override is bound into the envelope id rather
    /// than being a label beside it.
    fn public_key(&self) -> [u8; 32];

    /// Sign `msg`, returning the 64-byte Ed25519 signature.
    ///
    /// # Errors
    /// Any failure to sign. The bridge fails closed on it and sends nothing:
    /// an unsigned frame is refused by every verifying adapter, and accepted
    /// by the two adapters that do not verify at all.
    fn sign(&self, msg: &[u8]) -> Result<[u8; 64], TransportError>;
}

/// Real signers for the crate's own unit tests.
///
/// A real Ed25519 key rather than a stub, so the bridge's frames are proven to
/// verify through the same call the adapters make, instead of the test merely
/// asserting that signing was attempted.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use ed25519_dalek::{Signer, SigningKey};

    use super::EnvelopeSigner;
    use crate::sender::TransportError;

    /// Signs with a real key derived from a fixed seed.
    pub(crate) struct TestSigner {
        key: SigningKey,
    }

    impl TestSigner {
        /// A shared signer for a bridge under test.
        pub(crate) fn shared(seed: [u8; 32]) -> Arc<dyn EnvelopeSigner> {
            Arc::new(Self {
                key: SigningKey::from_bytes(&seed),
            })
        }

        /// The public key `shared` will report for `seed`.
        pub(crate) fn public_key(seed: [u8; 32]) -> [u8; 32] {
            SigningKey::from_bytes(&seed).verifying_key().to_bytes()
        }
    }

    impl EnvelopeSigner for TestSigner {
        fn public_key(&self) -> [u8; 32] {
            self.key.verifying_key().to_bytes()
        }

        fn sign(&self, msg: &[u8]) -> Result<[u8; 64], TransportError> {
            Ok(self.key.sign(msg).to_bytes())
        }
    }

    /// A signer that always refuses, so a test can prove the bridge fails
    /// closed rather than putting an unsigned frame on the wire.
    pub(crate) struct RefusingSigner;

    impl EnvelopeSigner for RefusingSigner {
        fn public_key(&self) -> [u8; 32] {
            [0xEEu8; 32]
        }

        fn sign(&self, _msg: &[u8]) -> Result<[u8; 64], TransportError> {
            Err(TransportError::EnvelopeConstruction(
                "test signer refuses".to_owned(),
            ))
        }
    }
}
