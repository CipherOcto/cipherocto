//! The DID string-form vocabulary (RFC-0873).
//!
//! One Ed25519 key can be named by several DID strings in this tree. RFC-0873
//! elects **one** of them as the identity form — the RFC-0010 canonical DID —
//! reserves the RFC-0872 signature form for envelope signature fields, and
//! retires the two legacy hex forms. This module is where those forms are
//! named, so that no crate carries its own spelling of the vocabulary.
//!
//! | Form | Shape | Carries |
//! | --- | --- | --- |
//! | canonical | `did:octo:z<base58btc(blake3(BINDING_DOMAIN_HASH ‖ pk))>` | a hash of the key |
//! | signature | `did:octo:z<base58btc(pk)>` | the key itself — envelope signature fields only |
//! | legacy hex (marked) | `did:octo:0x<64-hex>` | the key itself — retired |
//! | legacy hex (unmarked) | `did:octo:<64-hex>` | the key itself — retired |
//!
//! The canonical and the signature form are **syntactically identical** — same
//! prefix, same 43–44 character payload. A parser cannot tell them apart from
//! the bytes; only the field's meaning can (RFC-0872 Rule G1.1). The
//! signature form is therefore never produced by [`canonical_did_from_key`],
//! and a value that reaches an identity field through
//! [`parse_identity_did`] is only ever *compared*, never *recorded* by a
//! boundary that cannot distinguish it (RFC-0873 Rule F8).
//!
//! All functions here are pure and deterministic (RFC-0008 Class A).

use crate::{CanonicalCodec, DidCodec, DidError, WireDid};

/// The prefix every DID in this tree carries.
const DID_PREFIX: &str = "did:octo:";

/// The legacy marked hex prefix: `did:octo:0x`.
const LEGACY_MARKED_PREFIX: &str = "did:octo:0x";

/// The canonical DID of a public key (RFC-0010 §Algorithms).
///
/// `did:octo:z<base58btc(blake3(BINDING_DOMAIN_HASH ‖ public_key))>` — the
/// RFC-0010 canonical DID. This is the **identity form**: the only form in
/// which a key may be named as "which identity".
///
/// The derivation is the RFC-0010 one, unchanged: [`CanonicalCodec::mint`]
/// followed by [`CanonicalCodec::raw_to_wire`].
#[must_use]
pub fn canonical_did_from_key(public_key: &[u8; 32]) -> WireDid {
    let raw = CanonicalCodec::mint(public_key);
    CanonicalCodec::raw_to_wire(&raw).expect("canonical DID wire form is infallible")
}

/// The signature-form DID of a public key (RFC-0872 §Data Structures).
///
/// `did:octo:z<base58btc(public_key)>` — the payload is the key itself, so
/// the form is invertible. It exists for the envelope's `from_did` and
/// `signer_did` fields, where the verifying key is recovered from the bytes.
///
/// It MUST NOT be used as an identity identifier (RFC-0873 Rule F2).
#[must_use]
pub fn signature_did_from_key(public_key: &[u8; 32]) -> WireDid {
    WireDid::new(format!(
        "{DID_PREFIX}z{}",
        bs58::encode(public_key).into_string()
    ))
}

/// The public key embedded in a legacy hex DID, in either of its two
/// spellings.
///
/// Returns `None` for anything else — a canonical DID (whose payload is a
/// hash, not a key), a signature-form DID (indistinguishable from a canonical
/// one at the byte level), a scoped DID, or a malformed string.
#[must_use]
pub fn legacy_hex_did_to_key(did: &str) -> Option<[u8; 32]> {
    let rest = did
        .strip_prefix(LEGACY_MARKED_PREFIX)
        .or_else(|| did.strip_prefix(DID_PREFIX))?;
    // The unmarked spelling is 64 hex characters; the marked one is the same
    // payload behind a `0x` marker, so the length check is identical.
    if rest.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, chunk) in rest.as_bytes().chunks(2).enumerate() {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

/// The legacy marked hex DID of a public key: `did:octo:0x<hex>`.
///
/// Retired by RFC-0873 Rule F3. Producers MUST NOT call this.
#[must_use]
#[deprecated(note = "retired by RFC-0873; use canonical_did_from_key")]
pub fn legacy_marked_hex_did_from_key(public_key: &[u8; 32]) -> String {
    format!("{LEGACY_MARKED_PREFIX}{}", hex::encode(public_key))
}

/// The legacy unmarked hex DID of a public key: `did:octo:<hex>`.
///
/// Retired by RFC-0873 Rule F3. Producers MUST NOT call this.
#[must_use]
#[deprecated(note = "retired by RFC-0873; use canonical_did_from_key")]
pub fn legacy_unmarked_hex_did_from_key(public_key: &[u8; 32]) -> String {
    format!("{DID_PREFIX}{}", hex::encode(public_key))
}

/// Canonicalize a DID that is known by the caller's field semantics to be an
/// identity DID.
///
/// Accepts the canonical form unchanged; accepts the **signature form**
/// unchanged too, because it cannot be distinguished from the canonical form
/// at the byte level (it is returned unchanged, and the caller MUST treat it
/// as unverified — RFC-0873 Rule F8); and canonicalizes either legacy hex
/// form by decoding the public key it embeds and re-minting it. Rejects
/// everything else with [`DidError::UnrecognizedShape`].
///
/// See A2's note in RFC-0873: a legacy hex input canonicalizes to the same
/// DID as the canonical spelling of the same key, which is what makes a
/// comparison across the form change correct without a data migration.
///
/// A signature-form DID is accepted, because it is byte-identical to the
/// canonical form and the codec cannot tell them apart. That is not a hole:
/// a signature-form DID names the key and a canonical DID names a hash of it,
/// so the two never compare equal for the same key (RFC-0873 Rule F8). A
/// boundary that cannot distinguish them MUST NOT record the result as an
/// identity — it must obtain the identity form from the key holder instead.
pub fn parse_identity_did(did: &str) -> Result<WireDid, DidError> {
    // The legacy base32 form (`did:octo:b<52>`) is not an identity form.
    // The codec accepts it unconditionally and maps it onto the *same*
    // canonical DID as the canonical spelling, so a parser built on the
    // codec alone silently accepts a second spelling of one identity — which
    // is how the spend ledger's rows split today. Reject it before the
    // codec sees it.
    if did.starts_with("did:octo:b") {
        return Err(DidError::UnrecognizedShape);
    }
    if did.starts_with("did:octo:z") {
        // NOT `CanonicalCodec::parse`: the codec's `parse` requires a
        // 43-44 character payload, but a 32-byte base58btc payload is
        // 42-44 characters (42 when the value's leading byte is zero).
        // `wire_to_raw` accepts the full range and requires the payload to
        // decode to exactly 32 bytes, so a canonical DID is always
        // parseable — including the ~1-in-256 whose payload is 42
        // characters and which the codec's own `parse` rejects.
        let wire = WireDid::new(did.to_string());
        return CanonicalCodec::wire_to_raw(&wire)
            .map(|_| wire)
            .map_err(|_| DidError::UnrecognizedShape);
    }
    match legacy_hex_did_to_key(did) {
        Some(key) => Ok(canonical_did_from_key(&key)),
        None => Err(DidError::UnrecognizedShape),
    }
}

/// Whether two identity DIDs name the same key, after canonicalizing both.
///
/// The only way two DIDs are compared for identity (RFC-0873 Rule F4). A
/// string comparison on the raw values is not equivalent: a legacy hex DID
/// and the canonical DID of the same key are different strings for the same
/// identity.
#[must_use]
pub fn identity_dids_equal(a: &str, b: &str) -> bool {
    match (parse_identity_did(a), parse_identity_did(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Parse one lowercase hex digit.
fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    // The retired producers are exercised here on purpose: the tests pin
    // that both legacy spellings canonicalize to one identity.
    #![allow(deprecated)]
    use super::*;

    /// A fixed test key.
    const PK: [u8; 32] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
        0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
        0x1e, 0x1f,
    ];

    /// TV-0873-1 — the canonical DID is a pure function of the key and has the
    /// RFC-0010 shape.
    #[test]
    fn canonical_did_is_the_rfc0010_derivation() {
        let a = canonical_did_from_key(&PK);
        let b = canonical_did_from_key(&PK);
        assert_eq!(a, b, "derivation must be pure");
        let s = a.as_str();
        assert!(s.starts_with("did:octo:z"), "{s}");
        // 43-44 base58btc characters after the prefix.
        assert!((43..=44).contains(&(s.len() - "did:octo:z".len())), "{s}");
        // The payload is 32 bytes of hash.
        let decoded = bs58::decode(&s["did:octo:z".len()..]).into_vec().unwrap();
        assert_eq!(decoded.len(), 32);
    }

    /// TV-0873-2 — both legacy hex spellings canonicalize to the same DID.
    #[test]
    fn both_legacy_hex_forms_canonicalize_to_one_identity() {
        let marked = legacy_marked_hex_did_from_key(&PK);
        let unmarked = legacy_unmarked_hex_did_from_key(&PK);
        assert_ne!(marked, unmarked, "the two spellings differ");
        assert_eq!(
            parse_identity_did(&marked).unwrap(),
            canonical_did_from_key(&PK)
        );
        assert_eq!(
            parse_identity_did(&unmarked).unwrap(),
            canonical_did_from_key(&PK)
        );
        assert!(identity_dids_equal(&marked, &unmarked));
        assert!(identity_dids_equal(&marked, canonical_did_from_key(&PK).as_str()));
    }

    /// TV-0873-3 — the signature form is not the canonical form.
    #[test]
    fn signature_form_differs_from_canonical_form() {
        let sig = signature_did_from_key(&PK);
        let canon = canonical_did_from_key(&PK);
        assert_ne!(sig, canon);
        assert!(sig.as_str().starts_with("did:octo:z"));
        // Both payloads decode to the same width. Their *lengths* need not
        // match: a 32-byte base58btc payload is 42-44 characters depending on
        // the value's leading bytes, so the two forms can differ in length
        // while remaining the same shape.
        for form in [sig.as_str(), canon.as_str()] {
            let payload = &form["did:octo:z".len()..];
            assert_eq!(bs58::decode(payload).into_vec().unwrap().len(), 32);
            assert!((42..=44).contains(&payload.len()), "{form}");
        }
        // A signature-form DID never equals the canonical DID of the same key.
        assert!(!identity_dids_equal(sig.as_str(), canon.as_str()));
    }

    /// The legacy forms embed the key; the canonical form does not.
    #[test]
    fn legacy_forms_embed_the_key() {
        assert_eq!(legacy_hex_did_to_key(&legacy_marked_hex_did_from_key(&PK)), Some(PK));
        assert_eq!(legacy_hex_did_to_key(&legacy_unmarked_hex_did_from_key(&PK)), Some(PK));
        // A canonical DID's payload is a hash — not a key.
        assert_eq!(legacy_hex_did_to_key(canonical_did_from_key(&PK).as_str()), None);
    }

    /// A non-hex, non-DID string is rejected, not guessed at.
    #[test]
    fn unrelated_strings_are_rejected() {
        assert_eq!(
            parse_identity_did("did:octo:determinism-abc"),
            Err(DidError::UnrecognizedShape)
        );
        assert_eq!(parse_identity_did("not-a-did"), Err(DidError::UnrecognizedShape));
        assert_eq!(parse_identity_did("did:octo:0xzz"), Err(DidError::UnrecognizedShape));
        assert!(!identity_dids_equal("did:octo:determinism-abc", "did:octo:determinism-abc"));
    }

    /// A comparison between two different keys is false, in every spelling.
    #[test]
    fn different_keys_are_never_equal() {
        let mut other = PK;
        other[0] ^= 0xff;
        let a = legacy_marked_hex_did_from_key(&PK);
        let b = legacy_marked_hex_did_from_key(&other);
        assert!(!identity_dids_equal(&a, &b));
        assert!(!identity_dids_equal(
            &a,
            canonical_did_from_key(&other).as_str()
        ));
    }
    /// A canonical DID is parseable even when its base58 payload is 42
    /// characters — the length a 32-byte value takes when its leading byte
    /// is zero. The codec's own `parse` rejects that length; this module
    /// does not, so the canonical form is always parseable.
    #[test]
    fn a_42_character_canonical_did_is_parseable() {
        // The canonical payload is the *hash*, so it is 42 characters when
        // the hash's leading byte is zero — one key in 256.
        // Find a 32-byte value whose base58btc encoding is 42 characters
        // (the length a value takes when its magnitude is small enough).
        let mut payload = String::new();
        for seed in 0u32..0x0010_0000 {
            let mut bytes = [0u8; 32];
            bytes[..4].copy_from_slice(&seed.to_be_bytes());
            let encoded = bs58::encode(bytes).into_string();
            if encoded.len() == 42 {
                payload = encoded;
                break;
            }
        }
        assert_eq!(payload.len(), 42);
        let canon = WireDid::new(format!("did:octo:z{payload}"));
        // The codec's own `parse` rejects it …
        assert!(matches!(
            CanonicalCodec::parse(canon.as_str(), false),
            Err(DidError::InvalidLength(_))
        ));
        // … and this module does not.
        assert_eq!(parse_identity_did(canon.as_str()).unwrap(), canon);
        assert!(identity_dids_equal(canon.as_str(), canon.as_str()));
    }

    /// The canonical codec accepts the **signature form** — it cannot tell
    /// the two apart, because `wire_to_raw` verifies only the payload's
    /// length. That is why a boundary that copies a caller-supplied DID
    /// into a storage key can file one identity under two spellings, and
    /// why RFC-0873 Rule F8 puts the rejection at such a boundary.
    #[test]
    fn the_canonical_codec_accepts_the_signature_form() {
        // A key whose base58 payload is 43-44 characters — every key except
        // the ~1-in-256 whose base58 form starts with a zero byte and is
        // therefore two characters shorter.
        let pk = [0x33u8; 32];
        let sig = signature_did_from_key(&pk);
        assert_eq!(CanonicalCodec::parse(sig.as_str(), false).unwrap(), sig);
        // The payload length is what the codec's `parse` checks; the
        // signature form is not distinguished from the canonical form.
        assert!((43..=44).contains(&(sig.as_str().len() - "did:octo:z".len())));
    }

    /// The legacy base32 spelling is **not** accepted by the codec: the
    /// legacy path decodes 52 base32 characters into 32 bytes and then
    /// demands 52, so it always fails with `InvalidLength`. The base32
    /// spelling is therefore not a live second spelling of one identity.
    #[test]
    fn the_canonical_codec_rejects_the_base32_spelling() {
        let raw = CanonicalCodec::mint(&PK);
        let legacy = format!("did:octo:b{}", base32_lc_nopad(&raw.hash));
        assert!(matches!(
            CanonicalCodec::parse(&legacy, false),
            Err(DidError::InvalidLength(_))
        ));
    }

    /// Base32 lowercase-no-padding encoding (RFC 4648 §6).
    fn base32_lc_nopad(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
        let mut out = String::new();
        let mut acc: u32 = 0;
        let mut bits: u32 = 0;
        for b in bytes {
            acc = (acc << 8) | u32::from(*b);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                out.push(ALPHABET[((acc >> bits) & 0x1f) as usize] as char);
            }
        }
        if bits > 0 {
            out.push(ALPHABET[((acc << (5 - bits)) & 0x1f) as usize] as char);
        }
        out
    }
}
