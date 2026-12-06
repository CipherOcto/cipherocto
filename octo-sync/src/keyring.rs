//! OCrypt mission-key ring (per RFC-0862 §4.3.1 + §Appendix B, mission 0862d).
//!
//! Derives the `transport_key` (for `SyncSummary.hmac`) and the `execution_key`
//! (for ChaCha20-Poly1305 AEAD) from the `mission_root_key` via
//! `HKDF-BLAKE3(salt="sync:v1", ikm=mission_root_key, info=mission_id)`.
//!
//! # The derivation is the RFC-0853 §1.1 primitive
//!
//! It used to be a hand-rolled two-stage BLAKE3 chain that claimed to be the
//! same construction and was not: its extract step was unkeyed, the salt and
//! ikm roles were swapped, and the salt was concatenated rather than padded to
//! 32 bytes. Every derived key differed from the normative one, and
//! `transport_key` is what `SyncSessionManager` installs as the adapter's
//! entry-integrity key — so a peer implementing the RFC could not verify
//! anything this node served. Mission
//! `the-mission-key-ring-is-not-the-kdf-its-own-spec-names`.
//!
//! It now calls `cipherocto_hkdf_blake3`, the primitive's one implementation,
//! which lives in Layer A precisely so that this crate can reach it.
//!
//! This module defines both the `KeyRing` trait (the interface the cipherocto
//! sync engine consumes via `Arc<dyn KeyRing>`) and the concrete
//! `MissionKeyRing` impl. The trait is the abstraction; the impl is the
//! v1 production implementation.

use blake3::Hasher;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

use crate::error::SyncError;
use crate::types::NodeId;

/// The `KeyRing` trait: the cipherocto sync engine's interface to per-mission
/// cryptographic material.
///
/// 5 methods:
/// - [`transport_key`](Self::transport_key) — for `SyncSummary.hmac`
/// - [`execution_key`](Self::execution_key) — for ChaCha20-Poly1305 AEAD
/// - [`summary_hmac`](Self::summary_hmac) — compute the summary HMAC
/// - [`encrypt`](Self::encrypt) — AEAD encrypt
/// - [`decrypt`](Self::decrypt) — AEAD decrypt
///
/// Implementers MUST hold the derived keys (not the mission root key) and MUST
/// be `Send + Sync` (the cipherocto sync engine uses `Arc<dyn KeyRing>` in a
/// multi-threaded async context).
pub trait KeyRing: Send + Sync + 'static {
    /// Return the 32-byte `transport_key` (first 32 bytes of HKDF-BLAKE3 OKM).
    fn transport_key(&self) -> &[u8; 32];

    /// Return the 32-byte `execution_key` (next 32 bytes of HKDF-BLAKE3 OKM).
    fn execution_key(&self) -> &[u8; 32];

    /// Compute `HMAC-BLAKE3(transport_key, summary_body || node_id)`.
    ///
    /// Used for the per-peer `SyncSummary.hmac` field. The `node_id` is the
    /// local node's [`NodeId`] (BLAKE3 of public_key || mission_id).
    fn summary_hmac(&self, summary_body: &[u8], node_id: &NodeId) -> [u8; 32];

    /// AEAD-encrypt `plaintext` with `aad` as the additional authenticated data.
    ///
    /// Returns `(ciphertext, nonce)`. The caller MUST ship the nonce alongside
    /// the ciphertext.
    fn encrypt(&self, plaintext: &[u8], aad: &[u8]) -> (Vec<u8>, [u8; 12]);

    /// AEAD-decrypt `ciphertext` with `aad` and `nonce`. Returns the plaintext
    /// on success, or [`SyncError::DecryptionFailed`] on AEAD tag mismatch.
    fn decrypt(
        &self,
        ciphertext: &[u8],
        nonce: &[u8; 12],
        aad: &[u8],
    ) -> Result<Vec<u8>, SyncError>;
}

/// The concrete `KeyRing` implementation.
///
/// Derives `transport_key` and `execution_key` from the mission root key via
/// HKDF-BLAKE3.
#[derive(Debug, Clone)]
pub struct MissionKeyRing {
    /// The mission ID (32 bytes).
    #[allow(dead_code)]
    mission_id: [u8; 32],
    /// The transport key (first 32 bytes of HKDF-BLAKE3 OKM).
    transport_key: [u8; 32],
    /// The execution key (next 32 bytes of HKDF-BLAKE3 OKM).
    execution_key: [u8; 32],
}

impl MissionKeyRing {
    /// Derive the per-mission key ring from the `mission_root_key`.
    ///
    /// Per RFC-0862 §4.3.1 and §Appendix B:
    ///   `HKDF-BLAKE3(salt="sync:v1", ikm=mission_root_key, info=mission_id)`
    /// produces a 64-byte OKM split into:
    ///   - `transport_key` (first 32 bytes): used for `SyncSummary.hmac`
    ///   - `execution_key` (next 32 bytes): used for ChaCha20-Poly1305 AEAD
    ///
    /// # Implementation
    ///
    /// One call into the RFC-0853 §1.1 primitive. A 64-byte request cannot
    /// exceed the construction's 255-block limit, so the refusal is unreachable
    /// here and is stated as a panic rather than a silently wrong key: a key
    /// ring that returned a partially-derived pair would authenticate entries
    /// with a key the peer does not hold.
    pub fn derive(mission_root_key: &[u8; 32], mission_id: [u8; 32]) -> Self {
        let mut okm = [0u8; 64];
        cipherocto_hkdf_blake3::hkdf_blake3(b"sync:v1", mission_root_key, &mission_id, &mut okm)
            .expect("a 64-byte request is within the construction's 255-block limit");

        // Split the 64-byte OKM into transport_key (first 32) and execution_key (last 32).
        // copy_from_slice is infallible (source slice is exactly the destination size).
        let mut transport_key = [0u8; 32];
        let mut execution_key = [0u8; 32];
        transport_key.copy_from_slice(&okm[0..32]);
        execution_key.copy_from_slice(&okm[32..64]);

        Self {
            mission_id,
            transport_key,
            execution_key,
        }
    }
}

impl KeyRing for MissionKeyRing {
    fn transport_key(&self) -> &[u8; 32] {
        &self.transport_key
    }

    fn execution_key(&self) -> &[u8; 32] {
        &self.execution_key
    }

    fn summary_hmac(&self, summary_body: &[u8], node_id: &NodeId) -> [u8; 32] {
        // HMAC-BLAKE3(transport_key, summary_body || node_id)
        // Per RFC-0853, this is keyed_hash.
        let mut hasher = Hasher::new_keyed(&self.transport_key);
        hasher.update(summary_body);
        hasher.update(node_id);
        *hasher.finalize().as_bytes()
    }

    fn encrypt(&self, plaintext: &[u8], aad: &[u8]) -> (Vec<u8>, [u8; 12]) {
        // Generate a fresh random nonce for every encrypt call. Reusing a nonce
        // with the same key under ChaCha20-Poly1305 is catastrophic (key
        // recovery). We sample 12 bytes from the OS CSPRNG via `rand::rngs::OsRng`.
        use rand::rngs::OsRng;
        use rand::RngCore;
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.execution_key));
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let nonce_obj = Nonce::from_slice(&nonce);
        let ciphertext = cipher
            .encrypt(
                nonce_obj,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .expect("ChaCha20-Poly1305 encrypt with random nonce is infallible");
        (ciphertext, nonce)
    }

    fn decrypt(
        &self,
        ciphertext: &[u8],
        nonce: &[u8; 12],
        aad: &[u8],
    ) -> Result<Vec<u8>, SyncError> {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.execution_key));
        cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| SyncError::DecryptionFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two nodes of **one mission** hold the **same** transport key, and two
    /// nodes of different missions do not.
    ///
    /// This is the property that decides RFC-0957-A2's R17. A check bound to this
    /// key authenticates mission membership and not a peer, and not a writer — so
    /// "an integrity check bound to the writer's key" cannot be satisfied by
    /// anything this hierarchy defines today. The derivation takes no peer input
    /// at all, which is why this gate can fail only if someone adds one.
    #[test]
    fn the_transport_key_is_per_mission_and_not_per_node() {
        let mission = sample_mission_id();
        let other_mission = {
            let mut m = mission;
            m[0] = 0xCD;
            m
        };

        // Two different nodes: the derivation is handed nothing that identifies
        // either of them, and the keys come out identical.
        let node_a = MissionKeyRing::derive(&sample_root_key(), mission);
        let node_b = MissionKeyRing::derive(&sample_root_key(), mission);
        assert_eq!(
            node_a.transport_key(),
            node_b.transport_key(),
            "two nodes of one mission must hold the same transport key"
        );
        assert_eq!(node_a.execution_key(), node_b.execution_key());

        // A different mission is a different key, so the scope is the mission.
        let elsewhere = MissionKeyRing::derive(&sample_root_key(), other_mission);
        assert_ne!(
            node_a.transport_key(),
            elsewhere.transport_key(),
            "a different mission must not share the transport key"
        );
    }

    fn sample_mission_id() -> [u8; 32] {
        let mut m = [0u8; 32];
        m[0] = 0xAB;
        m
    }

    fn sample_root_key() -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = i as u8;
        }
        k
    }

    #[test]
    fn derive_is_deterministic() {
        let k1 = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let k2 = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        assert_eq!(k1.transport_key, k2.transport_key);
        assert_eq!(k1.execution_key, k2.execution_key);
    }

    #[test]
    fn different_mission_yields_different_keys() {
        let k1 = MissionKeyRing::derive(&sample_root_key(), [0u8; 32]);
        let k2 = MissionKeyRing::derive(&sample_root_key(), [1u8; 32]);
        assert_ne!(k1.transport_key, k2.transport_key);
        assert_ne!(k1.execution_key, k2.execution_key);
    }

    #[test]
    fn different_root_key_yields_different_keys() {
        let mut k1_input = sample_root_key();
        k1_input[0] = 0;
        let mut k2_input = sample_root_key();
        k2_input[0] = 1;
        let k1 = MissionKeyRing::derive(&k1_input, sample_mission_id());
        let k2 = MissionKeyRing::derive(&k2_input, sample_mission_id());
        assert_ne!(k1.transport_key, k2.transport_key);
    }

    #[test]
    fn transport_and_execution_keys_differ() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        assert_ne!(k.transport_key, k.execution_key);
    }

    /// The byte-exact vector.
    ///
    /// The expected values were computed by an **independent** implementation —
    /// the `blake3` Python package — over
    /// `HKDF-BLAKE3(salt="sync:v1", ikm=0x42×32, info=0x11×32, 64 bytes)`, so
    /// this pins the RFC-0853 §1.1 construction rather than pinning this
    /// implementation against itself.
    ///
    /// Every other test in this module asserts determinism or difference, and
    /// all of them passed while the derivation was a hand-rolled chain that
    /// disagreed with the spec on every byte. A derivation whose only evidence
    /// is a determinism test is not pinned at all.
    #[test]
    fn the_keys_are_the_rfc_0853_derivation() {
        let k = MissionKeyRing::derive(&[0x42u8; 32], [0x11u8; 32]);
        assert_eq!(
            hex(&k.transport_key),
            "e44831c527e5f8668bc2fa53a46922cc299d7ee483ca6868f35a2b35da442fd0",
            "transport_key"
        );
        assert_eq!(
            hex(&k.execution_key),
            "7f19c968856e7427b7b03dbfb416abd276ef391d1a545432560e9a7101ecff8d",
            "execution_key"
        );
    }

    fn hex(bytes: &[u8; 32]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn summary_hmac_is_deterministic() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let h1 = k.summary_hmac(b"summary-body", &[1u8; 32]);
        let h2 = k.summary_hmac(b"summary-body", &[1u8; 32]);
        assert_eq!(h1, h2);
    }

    #[test]
    fn summary_hmac_binds_node_id() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let h1 = k.summary_hmac(b"body", &[1u8; 32]);
        let h2 = k.summary_hmac(b"body", &[2u8; 32]);
        assert_ne!(h1, h2);
    }

    #[test]
    fn encrypt_decrypt_round_trip() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let plaintext = b"hello world";
        let aad = b"some-aad";
        let (ct, nonce) = k.encrypt(plaintext, aad);
        let pt = k.decrypt(&ct, &nonce, aad).unwrap();
        assert_eq!(pt, plaintext);
    }

    #[test]
    fn decrypt_with_wrong_aad_fails() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let (ct, nonce) = k.encrypt(b"hello", b"aad-1");
        let err = k.decrypt(&ct, &nonce, b"aad-2").unwrap_err();
        assert_eq!(err, SyncError::DecryptionFailed);
    }

    #[test]
    fn decrypt_with_tampered_ciphertext_fails() {
        let k = MissionKeyRing::derive(&sample_root_key(), sample_mission_id());
        let (mut ct, nonce) = k.encrypt(b"hello", b"aad");
        // Tamper with the last byte (the AEAD tag)
        let last = ct.len() - 1;
        ct[last] ^= 1;
        let err = k.decrypt(&ct, &nonce, b"aad").unwrap_err();
        assert_eq!(err, SyncError::DecryptionFailed);
    }
}
