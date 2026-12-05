//! Authorization enum (RFC-0871 §Data Structures).
//!
//! `Vec<Authorization>` with logical-AND verification semantics per RFC-0871
//! §Adversary Analysis A6. Each variant is one authorization mechanism;
//! callers may compose multiple (e.g., signature + capability token for
//! high-value transitions).
//!
//! `Raw { discriminator, body }` is the escape hatch for unknown future
//! authorization types — old code fails-closed if no handler is registered
//! (RFC-0871 §Compatibility, RFC-0965 §3.2 pattern). No handler registry
//! exists in this crate today, so a `Raw` authorization is always refused
//! (RFC-0875 Rule G5.10).
//!
//! ## Layer discipline
//!
//! `CapabilityToken`, `ProofBundle`, and `BlsSignature` are Layer-1 opaque
//! newtype wrappers around canonical bytes. Concrete structure
//! (RFC-0957 macaroon caveat chain, RFC-0958 ZK witness format, BLS12-381
//! point encoding) lives in downstream extension crates (mission
//! `0957-ext-macaroon-crate`, `0957-ext-zk-crate`); this crate owns only the
//! wire shape.

use borsh::{BorshDeserialize, BorshSerialize};
use ed25519_dalek::Signature as Ed25519Signature;
use octo_ident::{AlgorithmId, WireDid};

use crate::error::ProtocolError;

/// Ed25519 signature wrapper that owns borsh (de)serialization.
///
/// `ed25519_dalek::Signature` does not implement `BorshSerialize` directly,
/// so the wire form of `Authorization::Signature` is a flat 64-byte buffer.
/// Use [`Ed25519SignatureBytes::from_signature`] / [`to_signature`] to bridge
/// to the `ed25519_dalek` API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct Ed25519SignatureBytes(pub [u8; 64]);

impl Ed25519SignatureBytes {
    /// Wrap a `ed25519_dalek::Signature`.
    #[must_use]
    pub fn from_signature(sig: &Ed25519Signature) -> Self {
        Self(sig.to_bytes())
    }

    /// Borrow as `ed25519_dalek::Signature`.
    #[must_use]
    pub fn to_signature(&self) -> Ed25519Signature {
        Ed25519Signature::from_bytes(&self.0)
    }
}

/// Authorization mechanism carried by an envelope.
///
/// Per RFC-0871 §Adversary Analysis A6: ALL authorizations in `Vec<Authorization>`
/// MUST verify (logical AND, not OR).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Authorization {
    /// Ed25519 signature over `signature_preimage(envelope_id, from_did_wire, payload)`.
    Signature {
        /// DID of the signer.
        ///
        /// **Form (RFC-0872):** the signature-form DID —
        /// `did:octo:z<base58btc(public_key)>` — because the verifying key
        /// is recovered from this field's 32-byte payload. The RFC-0010
        /// canonical DID is a hash of the key and does not verify here.
        signer_did: WireDid,
        /// 64-byte Ed25519 signature bytes.
        sig: Ed25519SignatureBytes,
    },
    /// RFC-0957 capability token. Caveats gate what payload can do.
    Capability(CapabilityToken),
    /// RFC-0958 ZK proof bundle.
    Proof(ProofBundle),
    /// Threshold signature (BLS12-381 or equivalent).
    ThresholdSignature {
        /// Signer DIDs that participated.
        signers: Vec<WireDid>,
        /// BLS aggregate signature.
        sig: BlsSignature,
    },
    /// Escape hatch for unknown future authorization types (RFC-0871 §Data
    /// Structures + RFC-0965 §3.2 pattern). Old code fails-closed if no
    /// handler is registered for `discriminator`.
    Raw {
        /// 16-byte discriminator (UUID-shaped).
        discriminator: [u8; 16],
        /// Opaque body bytes.
        body: Vec<u8>,
    },
}

/// Opaque RFC-0957 capability token wrapper.
///
/// Wire form: 32-byte capability root + borsh-serialized caveat chain.
/// Concrete caveat type lives in `crates/octo-cap-macaroon/` (mission
/// `0957-ext-macaroon-crate`). This crate owns only the byte-level envelope.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct CapabilityToken(pub Vec<u8>);

impl CapabilityToken {
    /// Wrap canonical bytes. No validation — caller must ensure the bytes
    /// were sourced from a valid RFC-0957 mint.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Borrow the canonical bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Opaque RFC-0958 ZK proof bundle wrapper.
///
/// Wire form: `bundled_casm_hash || public_inputs || proof_bytes`. Concrete
/// format lives in `crates/octo-cap-zk/` (mission `0957-ext-zk-crate`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct ProofBundle(pub Vec<u8>);

impl ProofBundle {
    /// Wrap canonical bytes.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Borrow the canonical bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// 96-byte BLS12-381 G2 signature.
///
/// Wire form: little-endian 96-byte buffer (per BLS12-381 §Signature encoding
/// in IETF draft-irtf-cfrg-bls-signature-05). Concrete threshold-signature
/// semantics (BLS aggregate, key registration) land in
/// `crates/octo-cap-threshold-mpc/` per RFC-0871 §Future Work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct BlsSignature(pub [u8; 96]);

impl BlsSignature {
    /// Wrap a 96-byte signature.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 96]) -> Self {
        Self(bytes)
    }

    /// Borrow the 96-byte signature.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 96] {
        &self.0
    }
}

/// The 32-byte payload a DID wire form carries.
///
/// `did:octo:z<base58btc(payload)>` — the payload is 32 bytes in **both**
/// forms (RFC-0872 Rule G1.2: the canonical form's payload is a hash of the
/// key, the signature form's payload is the key, and the two are
/// syntactically identical). This function therefore does not say which form
/// it decoded; the caller decides what the bytes mean from the field they came
/// from.
///
/// This is the one place an envelope DID is decoded. The signature path, the
/// sender-binding check and the key-binding check all go through it, so a
/// second spelling of the decoding rule cannot appear and drift.
pub fn did_payload(did: &WireDid) -> Result<[u8; 32], ProtocolError> {
    let prefix = "did:octo:z";
    let s = did.as_str();
    let suffix = s.strip_prefix(prefix).ok_or_else(|| {
        ProtocolError::InvalidDid(format!("did must start with did:octo:z; got {s:?}"))
    })?;
    let bytes = bs58::decode(suffix)
        .into_vec()
        .map_err(|_| ProtocolError::InvalidDid("did base58btc decode failed".into()))?;
    if bytes.len() != 32 {
        return Err(ProtocolError::InvalidDid(format!(
            "did payload must be 32 bytes; got {}",
            bytes.len()
        )));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// Verify a signature over `msg` with the public key derived from `signer_did`
/// (32-byte payload after `did:octo:z` prefix base58btc-decode per RFC-0010),
/// dispatching on `algorithm` (RFC-0009 AC#11).
///
/// Used by `EnvelopeDispatcher` to verify each `Authorization::Signature`.
/// Also exposed publicly so downstream consumers (e.g. quota-router-core
/// per RFC-0870 §NodeEnvelope Adoption) can verify RFC-0871 signatures
/// without round-tripping through the full dispatcher.
///
/// **On the algorithm parameter.** The DID payload is a bare 32 bytes and
/// names no algorithm, which is the whole reason this needs one: the caller is
/// the only party that knows which algorithm the signer's key belongs to.
/// An unregistered algorithm fails closed.
///
/// The wire newtype is still `Ed25519SignatureBytes` because the borsh wire
/// form is a flat 64-byte buffer. That is a statement about the format, not
/// about how it is verified — renaming it is an RFC-0871 format change and is
/// deliberately not done here.
pub fn verify_authorization_signature(
    algorithm: &AlgorithmId,
    signer_did: &WireDid,
    msg: &[u8],
    sig_bytes: &Ed25519SignatureBytes,
) -> Result<(), ProtocolError> {
    let pk_arr = did_payload(signer_did)?;
    octo_algo_ed25519::verify_dispatch(algorithm, &pk_arr, msg, &sig_bytes.0)
        .map_err(|e| ProtocolError::AuthorizationFailed(format!("signature verify: {e}")))
}

/// Minimal base58btc decoder (Bitcoin alphabet). No allocation beyond output.
///
/// Per RFC-0871, the signer DID payload must decode to exactly 32 bytes
/// before the verifying key can be reconstructed.
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::Signer;
    use ed25519_dalek::SigningKey;

    fn sample_pubkey(seed: u8) -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = seed.wrapping_add(i as u8);
        }
        k
    }

    #[test]
    fn borsh_round_trip_signature_variant() {
        let pk_bytes = sample_pubkey(7);
        let wire = format!("did:octo:z{}", bs58_encode(&pk_bytes));
        let sk = SigningKey::from_bytes(&pk_bytes);
        let sig = Ed25519SignatureBytes::from_signature(&sk.sign(b"hello"));
        let did = WireDid::new(wire);
        let auth = Authorization::Signature {
            signer_did: did.clone(),
            sig,
        };
        let bytes = borsh::to_vec(&auth).unwrap();
        let back: Authorization = borsh::from_slice(&bytes).unwrap();
        match back {
            Authorization::Signature { signer_did, sig: s } => {
                assert_eq!(signer_did, did);
                assert_eq!(s, sig);
            }
            _ => panic!("expected Signature variant"),
        }
    }

    #[test]
    fn borsh_round_trip_capability_token() {
        let token = CapabilityToken::from_bytes(vec![0xaa; 64]);
        let bytes = borsh::to_vec(&token).unwrap();
        let back: CapabilityToken = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, token);
    }

    #[test]
    fn borsh_round_trip_proof_bundle() {
        let proof = ProofBundle::from_bytes(vec![0xbb; 128]);
        let bytes = borsh::to_vec(&proof).unwrap();
        let back: ProofBundle = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, proof);
    }

    #[test]
    fn borsh_round_trip_threshold_signature() {
        let sk_bytes = sample_pubkey(11);
        let wire = format!("did:octo:z{}", bs58_encode(&sk_bytes));
        let did = WireDid::new(wire);
        let sig = BlsSignature::from_bytes([0xcc; 96]);
        let auth = Authorization::ThresholdSignature {
            signers: vec![did.clone()],
            sig,
        };
        let bytes = borsh::to_vec(&auth).unwrap();
        let back: Authorization = borsh::from_slice(&bytes).unwrap();
        match back {
            Authorization::ThresholdSignature { signers, sig: s } => {
                assert_eq!(signers, vec![did]);
                assert_eq!(s, sig);
            }
            _ => panic!("expected ThresholdSignature variant"),
        }
    }

    #[test]
    fn borsh_round_trip_raw() {
        let mut disc = [0u8; 16];
        disc[0] = 0xff;
        let auth = Authorization::Raw {
            discriminator: disc,
            body: vec![1, 2, 3, 4],
        };
        let bytes = borsh::to_vec(&auth).unwrap();
        let back: Authorization = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, auth);
    }

    #[test]
    fn ed25519_round_trip_via_did() {
        // The 32-byte value carried by the DID wire form is the *verifying
        // key* (public key), not the seed. Derive the verifying key from a
        // seed, encode that into the wire form, then sign with the matching
        // signing key.
        let seed = sample_pubkey(42);
        let sk = SigningKey::from_bytes(&seed);
        let pk_bytes = sk.verifying_key().to_bytes();
        let wire = format!("did:octo:z{}", bs58_encode(&pk_bytes));
        let did = WireDid::new(wire);
        let msg = b"the quick brown fox";
        let sig = Ed25519SignatureBytes::from_signature(&sk.sign(msg));
        assert!(verify_authorization_signature(
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &did,
            msg,
            &sig
        )
        .is_ok());
        // Tampered message must fail
        let bad = Ed25519SignatureBytes::from_signature(&sk.sign(b"the quick brown cat"));
        assert!(verify_authorization_signature(
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &did,
            msg,
            &bad
        )
        .is_err());
    }

    // ── Mission 0009-ca: dispatch vectors ──────────────────────────────────
    //
    // The fail-closed control is the only one that can tell dispatch from a
    // hardcoded Ed25519. The happy path and the tampered-message check are both
    // satisfied by a verifier that ignores the algorithm argument entirely.

    fn signed_did_and_sig(seed: u8) -> (WireDid, Ed25519SignatureBytes) {
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let pk_bytes = sk.verifying_key().to_bytes();
        let wire = format!("did:octo:z{}", bs58_encode(&pk_bytes));
        let msg = b"the quick brown fox";
        (
            WireDid::new(wire),
            Ed25519SignatureBytes::from_signature(&sk.sign(msg)),
        )
    }

    #[test]
    fn authorization_signature_dispatches_on_the_declared_algorithm() {
        let (did, sig) = signed_did_and_sig(0x31);
        assert!(verify_authorization_signature(
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &did,
            b"the quick brown fox",
            &sig
        )
        .is_ok());
    }

    #[test]
    fn authorization_signature_refuses_an_unregistered_algorithm() {
        let (did, sig) = signed_did_and_sig(0x32);
        let bogus = octo_ident::AlgorithmId::derive("not-a-registered-auth-algorithm");
        assert_ne!(bogus, octo_algo_ed25519::ed25519_algorithm_id());
        assert!(
            verify_authorization_signature(&bogus, &did, b"the quick brown fox", &sig).is_err(),
            "an unregistered algorithm must fail closed"
        );
    }

    /// Minimal base58btc encoder for tests (uses the `bs58` crate so the
    /// encode/decode pair is symmetric with the production verifier).
    fn bs58_encode(input: &[u8]) -> String {
        bs58::encode(input).into_string()
    }
}
