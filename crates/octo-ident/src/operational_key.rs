//! Operational keys derived from an identity's root key (RFC-0979).
//!
//! An identity's **root key** is cold: it derives operational keys and signs
//! rotation and revocation linkage, and it does not sign envelopes. An **operational key** is
//! what signs on the identity's behalf, and it rotates. The DID — and the
//! reputation anchored to it — does not move when an operational key rotates,
//! because the canonical hash covers the root and nothing else.
//!
//! # The derivation
//!
//! `HKDF-BLAKE3` from RFC-0853 §1.1, in its one implementation
//! (`cipherocto-hkdf-blake3`):
//!
//! ```text
//! salt   = "ocrypt:identity:v1:operational"        (30 bytes, the label)
//! ikm    = root private key                        (32 bytes, the Ed25519
//!                                                   seed — see R1 below)
//! info   = label ‖ key_epoch (u64 BE) ‖ purpose_tag
//! output = 32 bytes — a seed, consumed by the purpose's algorithm
//! ```
//!
//! `purpose_tag` is one byte of big-endian length followed by the purpose's
//! ASCII bytes, so the info string is `30 + 8 + 1 + len(purpose)`.
//!
//! # What is a type property here
//!
//! - **R1 — the input is the root private key.** The parameter is `&[u8; 32]`,
//!   so a caller cannot pass a truncated key or a key of another width. It
//!   **cannot** carry the private-versus-public distinction: a root public key
//!   is also 32 bytes, so R1 is a caller obligation with no enforcement point
//!   at this boundary. RFC-0976's discipline — a rule the type can carry should
//!   not be a runtime check a caller can forget — applies to the width, not to
//!   this.
//! - **R1 — the input's byte form is the Ed25519 seed.** `ikm` MUST be what
//!   `SigningKey::to_bytes` yields, and MUST NOT be the clamped scalar or any
//!   expanded form of it. Both are 32 bytes and both read as "the private
//!   key", so a caller that passes the scalar derives a different operational
//!   key from the same identity and cannot verify another implementation's
//!   signatures. The type cannot carry this either; it is a caller obligation,
//!   and the RFC's vectors are computed over a seed.
//! - **R4 — the purpose is allocated, not free-form.** [`OperationalPurpose`]
//!   is a closed set extended by an RFC amendment, so two callers cannot spell
//!   one purpose two ways and derive two keys for one intent.
//!
//! # What is not here
//!
//! R3's epoch discipline — monotonic, never reused, retired epochs retained as
//! a record in the identity's DID document — is state, and this module is a pure
//! function. It belongs with whatever holds an identity's key history, not here.
//! An earlier revision said RFC-0979 does not claim that a retained record lets
//! a verifier decide whether a signature was valid when it was made, because the
//! unit of `VerificationMethod::revoked_at` was undefined. **The unit is now an
//! epoch index** (RFC-0985 §C8), and `VerificationMethod::signature_validity`
//! implements the rule: valid iff the method's **published** epoch is strictly
//! less than `revoked_at`.
//!
//! **The epoch is not recoverable from a key this module derives.** `key_epoch`
//! is an HKDF input beside the root private key, and the expand destroys it:
//! neither the 32-byte seed nor the public key derived from it carries an epoch,
//! and a verifier cannot test candidate epochs without the root private key. The
//! epoch travels in `VerificationMethod::derivation.key_epoch`, which RFC-0983
//! §W6 requires a derived method to publish, so both values the rule compares
//! come from the signed document. A method with no provenance is undecidable
//! rather than valid.
//!
//! **R3 is satisfiable through the landed write path, with no non-test
//! producer.** The DID document is the retention home and `register` persists
//! methods into it through the root-authorized storage boundary
//! (`validate_document_write`, `validate_methods` and `enforce_epoch_rules`).
//! The publication route (`IDENTITY_PUBLISH_METHOD` to
//! `RegisterHandler::handle_publication`) and the derived constructors exist,
//! but no non-test caller constructs a derived method and the resolver node's
//! write coordinator defaults to `None`, so no running node holds a published
//! record through this module. See RFC-0979 Q5, Q6 and Q10.
//!
//! R2's prohibition — a root key MUST NOT sign an envelope — is enforced where
//! envelopes are signed, not where keys are derived.
//!
//! # Layer
//!
//! Layer B: a pure derivation over the Layer A primitive. No I/O, no clock, no
//! storage.

use cipherocto_hkdf_blake3::hkdf_blake3;

/// The derivation's label, which is also its salt (RFC-0979 §The family).
///
/// 30 bytes, and therefore **not** truncated by the primitive's 32-byte salt
/// rule. RFC-0858 documents that rule as a footgun for its two longer labels;
/// this one is deliberately short enough that the footgun cannot fire, and an
/// implementation MUST NOT introduce a longer label here without stating the
/// truncation explicitly.
pub const OPERATIONAL_LABEL: &[u8] = b"ocrypt:identity:v1:operational";

/// The width of an operational key's seed, and of the root key it derives from.
pub const OPERATIONAL_KEY_LEN: usize = 32;

/// Why a derivation was refused.
///
/// The construction's own failure — an output longer than it can produce — is
/// unreachable for a 32-byte request, so it is not re-exported as a variant
/// here; see [`derive_operational_key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OperationalKeyError {
    /// The purpose's ASCII form is longer than the one-byte length prefix can
    /// state. This is a specification error in the allocated set, not something
    /// a caller can reach with an allocated purpose.
    #[error("the purpose tag is {len} bytes, which the one-byte length prefix cannot state")]
    PurposeTooLong {
        /// The purpose's length.
        len: usize,
    },
}

/// What an operational key is for (RFC-0979 R4).
///
/// The set is **allocated**: a new purpose is an RFC amendment, not a local
/// decision. Two callers choosing different spellings for one purpose would
/// derive two different keys for one intent, and a purpose tag is what carries
/// the separation inside the derivation rather than leaving it to a caller's
/// discipline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub enum OperationalPurpose {
    /// Signing node envelopes and responses.
    EnvelopeSign,
    /// Static key agreement where a long-lived key is needed.
    KeyAgreement,
}

impl OperationalPurpose {
    /// The purpose's ASCII bytes, as they appear in the info string.
    #[must_use]
    pub const fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::EnvelopeSign => b"envelope-sign",
            Self::KeyAgreement => b"key-agreement",
        }
    }

    /// The info string this purpose produces for one epoch.
    ///
    /// Exposed so a caller can record or compare what was derived without
    /// re-deriving the key, and so the layout is testable on its own.
    ///
    /// # Errors
    /// [`OperationalKeyError::PurposeTooLong`] when the purpose's ASCII form
    /// exceeds what a one-byte length prefix can state. Unreachable for the
    /// allocated set.
    pub fn info(self, key_epoch: u64) -> Result<Vec<u8>, OperationalKeyError> {
        let purpose = self.as_bytes();
        let len = u8::try_from(purpose.len())
            .map_err(|_| OperationalKeyError::PurposeTooLong { len: purpose.len() })?;
        let mut info = Vec::with_capacity(OPERATIONAL_LABEL.len() + 8 + 1 + purpose.len());
        info.extend_from_slice(OPERATIONAL_LABEL);
        info.extend_from_slice(&key_epoch.to_be_bytes());
        info.push(len);
        info.extend_from_slice(purpose);
        Ok(info)
    }
}

/// Derive the operational key an identity uses for `purpose` at `key_epoch`.
///
/// The result is a 32-byte **seed**, and the purpose decides which algorithm
/// consumes it: [`OperationalPurpose::EnvelopeSign`] seeds an Ed25519 signing
/// key, and [`OperationalPurpose::KeyAgreement`] seeds an X25519 static secret,
/// clamped as RFC 7748 requires. A caller MUST NOT feed one purpose's seed to
/// the other purpose's algorithm. The return type is a bare `[u8; 32]`, so this
/// rule has no enforcement point here.
///
/// # Errors
/// [`OperationalKeyError::PurposeTooLong`] when the purpose's ASCII form
/// exceeds what a one-byte length prefix can state. Unreachable for the
/// allocated set, and stated rather than panicked because a derivation that
/// cannot be performed must not abort the process.
///
/// # Panics
/// The body calls `.expect` on the primitive's refusal, so this function **can**
/// panic in principle. A 32-byte request is two orders of magnitude inside the
/// primitive's 255-block limit, so the refusal is unreachable for every caller
/// of this function today. The panic is deliberate rather than a returned
/// error: a partially-derived key would sign with material no peer holds, and
/// that is worse than aborting. The contract is therefore "unreachable in
/// practice", not "never".
#[must_use = "an operational key that is dropped signs nothing"]
pub fn derive_operational_key(
    root_private_key: &[u8; OPERATIONAL_KEY_LEN],
    key_epoch: u64,
    purpose: OperationalPurpose,
) -> Result<[u8; OPERATIONAL_KEY_LEN], OperationalKeyError> {
    let info = purpose.info(key_epoch)?;
    let mut out = [0u8; OPERATIONAL_KEY_LEN];
    hkdf_blake3(OPERATIONAL_LABEL, root_private_key, &info, &mut out)
        .expect("a 32-byte request is within the construction's 255-block limit");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: [u8; 32] = [0x42; 32];

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn derive(epoch: u64, purpose: OperationalPurpose) -> String {
        hex(&derive_operational_key(&ROOT, epoch, purpose).expect("the derivation succeeds"))
    }

    /// TV-0979-1.
    ///
    /// The expected value was computed by an implementation independent of the
    /// tree's — the `blake3` Python package — so this pins RFC-0979's
    /// construction rather than pinning this implementation against itself.
    ///
    /// The output is a **seed**, consumed by the purpose's algorithm; it is not
    /// itself a signing key.
    #[test]
    fn tv_0979_1_envelope_sign_at_epoch_one() {
        assert_eq!(
            derive(1, OperationalPurpose::EnvelopeSign),
            "047dc4809cae09cab25817fa829be9e67ae51703bdf082e1c68384fdbabacd45"
        );
    }

    /// TV-0979-2: a different epoch derives a different seed.
    #[test]
    fn tv_0979_2_a_different_epoch_derives_a_different_key() {
        assert_eq!(
            derive(2, OperationalPurpose::EnvelopeSign),
            "27bf8768de98c0d44092491cec3470b2a1261ff24d91f380d059bf9baf9dd31f"
        );
        assert_ne!(
            derive(1, OperationalPurpose::EnvelopeSign),
            derive(2, OperationalPurpose::EnvelopeSign)
        );
    }

    /// TV-0979-3: a different purpose derives a different key.
    #[test]
    fn tv_0979_3_a_different_purpose_derives_a_different_key() {
        assert_eq!(
            derive(1, OperationalPurpose::KeyAgreement),
            "b25a5023bc7fd4ac8fa221eb6548624542c066e0131d1bdbd43fe42c4d293bd7"
        );
        assert_ne!(
            derive(1, OperationalPurpose::EnvelopeSign),
            derive(1, OperationalPurpose::KeyAgreement)
        );
    }

    /// The info string is the 30-byte label, the 8-byte big-endian epoch, a
    /// one-byte length and the purpose's ASCII bytes.
    #[test]
    fn the_info_string_layout_is_what_the_rfc_pins() {
        let info = OperationalPurpose::EnvelopeSign.info(1).expect("info");
        assert_eq!(info.len(), 30 + 8 + 1 + 13, "52 bytes for envelope-sign");
        assert_eq!(&info[0..30], OPERATIONAL_LABEL);
        assert_eq!(&info[30..38], &1u64.to_be_bytes());
        assert_eq!(info[38], 13, "the length prefix is one byte");
        assert_eq!(&info[39..], b"envelope-sign");

        let other = OperationalPurpose::KeyAgreement.info(1).expect("info");
        assert_eq!(other.len(), 52, "key-agreement is also 13 bytes");
        assert_eq!(other[38], 13);
        assert_ne!(other[39..], info[39..], "the purpose is the last field");
    }

    /// A mutated label derives a different seed for TV-0979-1's inputs.
    ///
    /// R4 and the label's role in the salt are load-bearing: a one-byte change
    /// to the domain label must change the output, so the vector turns red if
    /// an implementation substitutes its own label.
    #[test]
    fn tv_0979_1_a_mutated_label_derives_a_different_seed() {
        let mut label = OPERATIONAL_LABEL.to_vec();
        label[0] ^= 1;
        let info = OperationalPurpose::EnvelopeSign.info(1).expect("info");
        let mut out = [0u8; OPERATIONAL_KEY_LEN];
        hkdf_blake3(&label, &ROOT, &info, &mut out).expect("derives");
        assert_ne!(
            hex(&out),
            "047dc4809cae09cab25817fa829be9e67ae51703bdf082e1c68384fdbabacd45"
        );
    }

    /// A root key that differs in one bit derives a different operational key.
    #[test]
    fn a_different_root_key_derives_a_different_operational_key() {
        let mut other_root = ROOT;
        other_root[0] ^= 1;
        let a = derive_operational_key(&ROOT, 1, OperationalPurpose::EnvelopeSign).unwrap();
        let b = derive_operational_key(&other_root, 1, OperationalPurpose::EnvelopeSign).unwrap();
        assert_ne!(a, b);
    }

    /// The derivation is a pure function of its inputs.
    #[test]
    fn the_derivation_is_deterministic() {
        assert_eq!(
            derive_operational_key(&ROOT, 7, OperationalPurpose::KeyAgreement).unwrap(),
            derive_operational_key(&ROOT, 7, OperationalPurpose::KeyAgreement).unwrap()
        );
    }

    /// The DID does not move when an operational key is derived, rotated or
    /// retired — because the canonical DID is derived from the root's **public**
    /// key, and none of this touches it.
    ///
    /// Mission `0979-operational-key-derivation` item 5. The property is
    /// trivially true of a pure function, and that is the point: rotation is
    /// cheap precisely because nothing in the derivation can reach the DID.
    #[test]
    fn rotating_an_operational_key_does_not_move_the_did() {
        let root_pub = [0x24u8; 32];
        let did_before = crate::did_forms::canonical_did_from_key(&root_pub);
        for epoch in 1..=5u64 {
            let _ = derive_operational_key(&ROOT, epoch, OperationalPurpose::EnvelopeSign)
                .expect("derives");
        }
        assert_eq!(
            did_before,
            crate::did_forms::canonical_did_from_key(&root_pub),
            "an operational key's rotation must not reach the DID"
        );
    }

    /// R1: a peer that knows only the root's **public** key cannot derive the
    /// operational key. The derivation takes the private key as its input, so
    /// feeding the public key derives an unrelated value rather than
    /// reproducing the key.
    #[test]
    fn the_root_public_key_does_not_derive_the_operational_key() {
        let root_pub = [0x24u8; 32];
        let from_private =
            derive_operational_key(&ROOT, 1, OperationalPurpose::EnvelopeSign).unwrap();
        let from_public =
            derive_operational_key(&root_pub, 1, OperationalPurpose::EnvelopeSign).unwrap();
        assert_ne!(
            from_private, from_public,
            "a public input makes the derivation public"
        );
    }
}
