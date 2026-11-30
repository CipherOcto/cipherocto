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
//! | legacy base32 | `did:octo:b<52 base32 chars>` | retired — refused with `LegacyFormExpired` |
//!
//! The forms are told apart by **shape**, never by prefix (RFC-0874): a
//! payload of 64 hex characters is the legacy hex form whatever its first
//! digit is — including `b` — so the legacy hex branch is tested first. The
//! retired base32 spelling is a shape of its own (`did:octo:b` + 52 characters
//! of the RFC 4648 §6 lowercase, no-padding alphabet, total length 62, final
//! character `a` or `q`) and is refused with its own diagnostic,
//! [`DidError::LegacyFormExpired`], so a caller can tell a retired form from
//! a malformed string.
//!
//! The canonical and the signature form are **syntactically identical** — same
//! prefix, same 42–44 character payload. A parser cannot tell them apart from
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

/// Read an identity DID, by shape (RFC-0874 §A2).
///
/// Accepts the canonical form unchanged; accepts the signature form unchanged
/// (it cannot be distinguished from the canonical form — RFC-0873 Rule F8);
/// canonicalizes either legacy hex form by decoding the key it embeds and
/// re-minting it; refuses the retired base32 spelling with
/// [`DidError::LegacyFormExpired`]; refuses anything else with
/// [`DidError::UnrecognizedShape`].
///
/// The forms are discriminated by **shape**, in this order:
///
/// 1. the legacy hex form — a payload of 64 hex characters, marked
///    (`did:octo:0x`) or unmarked (`did:octo:`), whatever its first digit is.
///    The unmarked spelling begins `did:octo:b` whenever the key's first byte
///    is `0xb0`…`0xbf`, so this branch MUST come first: a prefix test here
///    would refuse one legacy identity in sixteen.
/// 2. the canonical and signature forms — `did:octo:z` with a 42–44 character
///    base58btc payload, returned unchanged.
/// 3. the retired base32 spelling — `did:octo:b` + exactly 52 characters of
///    the RFC 4648 §6 lowercase, no-padding alphabet, total length 62, whose
///    final character is `a` or `q`. Refused with
///    [`DidError::LegacyFormExpired`].
/// 4. anything else — [`DidError::UnrecognizedShape`].
///
/// Whether a legacy hex form may still be *accepted* at a given boundary is
/// RFC-0873 Rule F3's question, and it belongs to the artifact owner: this
/// function answers "can this be read", not "may this be accepted here".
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
    // 1. The legacy hex form, by shape: a payload of 64 hex characters is the
    //    legacy hex form whatever its first digit is — including "b". This
    //    branch MUST come first, or the unmarked spelling of a key whose
    //    first byte is 0xb0..=0xbf (i.e. one legacy identity in sixteen)
    //    would be refused as if it were malformed.
    if let Some(key) = legacy_hex_did_to_key(did) {
        return Ok(canonical_did_from_key(&key));
    }
    // 2. The canonical and signature forms. NOT `CanonicalCodec::parse`: the
    //    codec's `parse` requires a 43-44 character payload, but a 32-byte
    //    base58btc payload is 42-44 characters (42 when the value's leading
    //    byte is zero). `wire_to_raw` accepts the full range and requires the
    //    payload to decode to exactly 32 bytes, so a canonical DID is always
    //    parseable — including the ~1-in-256 whose payload is 42
    //    characters and which the codec's own `parse` rejects.
    if did.starts_with("did:octo:z") {
        let wire = WireDid::new(did.to_string());
        return CanonicalCodec::wire_to_raw(&wire)
            .map(|_| wire)
            .map_err(|_| DidError::UnrecognizedShape);
    }
    // 3. The retired base32 spelling, by shape: "did:octo:b" plus exactly 52
    //    characters of the RFC 4648 §6 lowercase, no-padding alphabet, total
    //    length 62, whose FINAL character is "a" or "q" (the last character of
    //    a 32-byte encoding carries ONE significant bit and four padding bits,
    //    so its alphabet index is 0 or 16). The terminal rule is explicit
    //    because the tree's decoder discards the trailing bits without
    //    checking them, so a decode test would over-accept (a payload ending
    //    in any alphabet character also decodes to 32 bytes).
    if is_retired_base32_shape(did) {
        return Err(DidError::LegacyFormExpired);
    }
    // 4. Anything else.
    Err(DidError::UnrecognizedShape)
}

/// Whether the string has the shape of the retired base32 spelling:
/// `did:octo:b` + 52 characters of the RFC 4648 §6 lowercase, no-padding
/// base32 alphabet, total length 62, whose final character is `a` or `q`.
///
/// The terminal-character rule is RFC-0874 §A2's: a 32-byte value is 256 bits,
/// 52 base32 characters carry 260 bits, so the final character holds **one**
/// significant bit and four padding bits — its alphabet index is therefore `0`
/// (`a`) or `16` (`q`), and nothing else. The rule is tested explicitly rather
/// than by decoding, because the tree's decoder discards the trailing bits
/// without checking them, so a decode test would over-accept.
fn is_retired_base32_shape(did: &str) -> bool {
    const BASE32_PREFIX: &str = "did:octo:b";
    let Some(suffix) = did.strip_prefix(BASE32_PREFIX) else {
        return false;
    };
    // "did:octo:b" is 10 characters; 10 + 52 = 62.
    if did.len() != 62 || suffix.len() != 52 {
        return false;
    }
    if !suffix
        .bytes()
        .all(|c| crate::BASE32_LC_NOPAD_ALPHABET.contains(&c))
    {
        return false;
    }
    matches!(suffix.as_bytes()[51], b'a' | b'q')
}

/// Whether two identity DIDs name the same key, after canonicalizing both —
/// the **fallible** comparison (RFC-0874 §A3).
///
/// `Ok(false)` means "both were readable, and they name different
/// identities". `Err` means "at least one of them could not be read" — the
/// distinction the infallible form cannot make. A DID that cannot be read is
/// an error here, not "a different identity".
///
/// Prefer this form at a boundary that must tell a malformed input from a
/// genuine mismatch.
pub fn identity_dids_equal_checked(a: &str, b: &str) -> Result<bool, DidError> {
    let ca = parse_identity_did(a)?;
    let cb = parse_identity_did(b)?;
    Ok(ca == cb)
}

/// Whether two identity DIDs name the same key, after canonicalizing both.
///
/// The only way two DIDs are compared for identity (RFC-0873 Rule F4). A
/// string comparison on the raw values is not equivalent: a legacy hex DID
/// and the canonical DID of the same key are different strings for the same
/// identity.
///
/// This is the **infallible** form: an unreadable DID compares as "not the
/// same identity", and the error is dropped. It is
/// [`identity_dids_equal_checked`] with that error mapped to `false`; use the
/// fallible form where the distinction matters (RFC-0874 §A3).
#[must_use]
pub fn identity_dids_equal(a: &str, b: &str) -> bool {
    identity_dids_equal_checked(a, b).unwrap_or(false)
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
        assert!(identity_dids_equal(
            &marked,
            canonical_did_from_key(&PK).as_str()
        ));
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
        assert_eq!(
            legacy_hex_did_to_key(&legacy_marked_hex_did_from_key(&PK)),
            Some(PK)
        );
        assert_eq!(
            legacy_hex_did_to_key(&legacy_unmarked_hex_did_from_key(&PK)),
            Some(PK)
        );
        // A canonical DID's payload is a hash — not a key.
        assert_eq!(
            legacy_hex_did_to_key(canonical_did_from_key(&PK).as_str()),
            None
        );
    }

    /// A non-hex, non-DID string is rejected, not guessed at.
    #[test]
    fn unrelated_strings_are_rejected() {
        assert_eq!(
            parse_identity_did("did:octo:determinism-abc"),
            Err(DidError::UnrecognizedShape)
        );
        assert_eq!(
            parse_identity_did("not-a-did"),
            Err(DidError::UnrecognizedShape)
        );
        assert_eq!(
            parse_identity_did("did:octo:0xzz"),
            Err(DidError::UnrecognizedShape)
        );
        assert!(!identity_dids_equal(
            "did:octo:determinism-abc",
            "did:octo:determinism-abc"
        ));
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

    /// The retired base32 spelling of a 32-byte value: `did:octo:b` + 52
    /// base32 characters whose terminal character is `a` (the shape RFC-0874
    /// §A2's third branch recognizes).
    fn retired_base32_did(bytes: &[u8; 32]) -> String {
        let encoded = base32_lc_nopad(bytes);
        assert_eq!(encoded.len(), 52);
        assert!(
            matches!(encoded.as_bytes()[51], b'a' | b'q'),
            "the vector's terminal character must be 'a' or 'q': {encoded}"
        );
        format!("did:octo:b{encoded}")
    }

    /// A 32-byte value whose base32 encoding terminates in `a` — the
    /// terminal character the RFC's third branch recognizes.
    fn b32_vector_value() -> [u8; 32] {
        let mut bytes = PK;
        bytes[31] &= !0x01;
        bytes
    }

    /// A 32-byte value whose base32 encoding terminates in `q` — the OTHER
    /// terminal character a valid 32-byte base32 encoding may end in. Half of
    /// all retired base32 DIDs end this way, so the branch must recognize it.
    fn b32_vector_value_ending_in_q() -> [u8; 32] {
        let mut bytes = PK;
        bytes[31] |= 0x01;
        bytes
    }

    /// A key whose first byte is `first` and whose remaining bytes are zero.
    fn key_with_first_byte(first: u8) -> [u8; 32] {
        let mut key = [0u8; 32];
        key[0] = first;
        key
    }

    /// TV-0874-1 — every legacy hex DID is readable, for every first byte.
    #[test]
    fn tv_0874_1_every_legacy_hex_did_is_readable_for_every_first_byte() {
        for first in 0u8..=0xff {
            let key = key_with_first_byte(first);
            let unmarked = legacy_unmarked_hex_did_from_key(&key);
            let marked = legacy_marked_hex_did_from_key(&key);
            assert_eq!(
                parse_identity_did(&unmarked).unwrap(),
                canonical_did_from_key(&key),
                "unmarked spelling, first byte {first:#04x}"
            );
            assert_eq!(
                parse_identity_did(&marked).unwrap(),
                canonical_did_from_key(&key),
                "marked spelling, first byte {first:#04x}"
            );
        }
    }

    /// TV-0874-2 — the retired base32 spelling is refused, by its own
    /// diagnostic; the near-miss is NOT a retired form.
    #[test]
    fn tv_0874_2_the_retired_base32_spelling_is_refused_by_its_own_diagnostic() {
        let retired = retired_base32_did(&b32_vector_value());
        assert_eq!(
            parse_identity_did(&retired),
            Err(DidError::LegacyFormExpired),
            "the retired spelling names itself"
        );
        // The OTHER terminal character: a 32-byte value's base32 encoding ends
        // in `a` or `q`, and half of the retired spellings end in `q`. Both are
        // retired forms.
        let retired_q = retired_base32_did(&b32_vector_value_ending_in_q());
        assert_ne!(retired_q, retired);
        assert_eq!(
            parse_identity_did(&retired_q),
            Err(DidError::LegacyFormExpired),
            "the `q`-terminated spelling is a retired form too"
        );
        // The near-miss: 52 base32 characters whose terminal character is
        // neither `a` nor `q`. It is not the encoding of any 32-byte value, so
        // it is a malformed string — not a retired form.
        let near_miss = format!("{}b", &retired[..retired.len() - 1]);
        assert_eq!(near_miss.len(), 62);
        assert_eq!(
            parse_identity_did(&near_miss),
            Err(DidError::UnrecognizedShape),
            "the near-miss is not a retired form"
        );
    }

    /// TV-0874-3 — the two hex spellings are one identity, for every first
    /// byte.
    #[test]
    fn tv_0874_3_the_two_hex_spellings_are_one_identity_for_every_first_byte() {
        for first in 0u8..=0xff {
            let key = key_with_first_byte(first);
            let unmarked = legacy_unmarked_hex_did_from_key(&key);
            let marked = legacy_marked_hex_did_from_key(&key);
            let canonical = canonical_did_from_key(&key);
            assert_eq!(
                identity_dids_equal_checked(&unmarked, &marked),
                Ok(true),
                "first byte {first:#04x}"
            );
            assert_eq!(
                identity_dids_equal_checked(&unmarked, canonical.as_str()),
                Ok(true),
                "first byte {first:#04x}"
            );
        }
    }

    /// TV-0874-4 — NEGATIVE CONTROL: a different key is a different
    /// identity, for every first byte. This vector passes before and after
    /// the amendment; it guards against a widening that makes two different
    /// keys compare equal.
    #[test]
    fn tv_0874_4_negative_control_a_different_key_is_a_different_identity() {
        for first in 0u8..=0xff {
            let key = key_with_first_byte(first);
            let mut other = key;
            other[0] ^= 0xff;
            let legacy = legacy_unmarked_hex_did_from_key(&key);
            assert_eq!(
                identity_dids_equal_checked(&legacy, canonical_did_from_key(&other).as_str()),
                Ok(false),
                "first byte {first:#04x}"
            );
        }
    }

    /// TV-0874-5 — the canonical and signature forms are untouched.
    #[test]
    fn tv_0874_5_the_canonical_and_signature_forms_are_untouched() {
        let canonical = canonical_did_from_key(&PK);
        let signature = signature_did_from_key(&PK);
        assert_eq!(parse_identity_did(canonical.as_str()).unwrap(), canonical);
        assert_eq!(parse_identity_did(signature.as_str()).unwrap(), signature);
        // The signature form still compares unequal to the canonical form
        // (RFC-0873 Rule F8).
        assert!(!identity_dids_equal(signature.as_str(), canonical.as_str()));
        assert_eq!(
            identity_dids_equal_checked(signature.as_str(), canonical.as_str()),
            Ok(false)
        );
    }

    /// TV-0874-6 — both entry points agree on the retired spelling: the
    /// infallible form drops the error, the fallible form names it.
    #[test]
    fn tv_0874_6_the_infallible_form_drops_the_error_and_the_fallible_form_names_it() {
        let retired = retired_base32_did(&b32_vector_value());
        let canonical = canonical_did_from_key(&PK);
        assert!(!identity_dids_equal(&retired, canonical.as_str()));
        assert_eq!(
            identity_dids_equal_checked(&retired, canonical.as_str()),
            Err(DidError::LegacyFormExpired)
        );
    }

    /// TV-0874-7 — an unreadable DID is an error, not "a different
    /// identity".
    #[test]
    fn tv_0874_7_an_unreadable_did_is_an_error_not_a_different_identity() {
        // base58btc excludes "0", "O", "I" and "l", so this payload cannot
        // decode.
        let unreadable = format!("did:octo:z0OIl{}", "x".repeat(39));
        let canonical = canonical_did_from_key(&PK);
        assert_eq!(
            identity_dids_equal_checked(&unreadable, canonical.as_str()),
            Err(DidError::UnrecognizedShape)
        );
        assert!(!identity_dids_equal(&unreadable, canonical.as_str()));
        // The complementary positive case — a 43-character payload that DOES
        // decode to 32 bytes parses, and compares as a different identity.
        let readable = "did:octo:z4uQeVj5tqViQh7yWWGStvkEG1Zmhx6uasJtWCJziofM";
        assert_eq!(readable.len() - "did:octo:z".len(), 43);
        assert_eq!(
            bs58::decode(&readable["did:octo:z".len()..])
                .into_vec()
                .unwrap()
                .len(),
            32
        );
        assert_eq!(
            parse_identity_did(readable).unwrap(),
            WireDid::new(readable.to_string())
        );
        let mut other = PK;
        other[0] ^= 0xff;
        assert_eq!(
            identity_dids_equal_checked(readable, canonical_did_from_key(&other).as_str()),
            Ok(false)
        );
    }

    /// TV-0874-8 — the regression that motivated this RFC, at the
    /// vocabulary layer: a key whose first byte is `0xb0` has an unmarked
    /// legacy spelling that begins `did:octo:b`, and it reads.
    ///
    /// The vector's end-to-end halves — the governance vote path and the
    /// role-selection path reading such a DID without error — live with the
    /// code they exercise:
    /// `crates/octo-governance/src/vote.rs` (TV-0874-8, vote path) and
    /// `crates/octo-role/src/select.rs` (TV-0874-8, role path).
    #[test]
    fn tv_0874_8_the_b0_regression_reads_in_the_unmarked_legacy_spelling() {
        let key = key_with_first_byte(0xb0);
        let legacy = legacy_unmarked_hex_did_from_key(&key);
        assert!(
            legacy.starts_with("did:octo:b"),
            "the case the old prefix test refused: {legacy}"
        );
        assert_eq!(
            parse_identity_did(&legacy).unwrap(),
            canonical_did_from_key(&key)
        );
        assert_eq!(
            identity_dids_equal_checked(&legacy, canonical_did_from_key(&key).as_str()),
            Ok(true)
        );
    }

    /// TV-0874-11 — the amended second branch's superset: a 42-character
    /// `did:octo:z` payload is accepted and returned unchanged.
    #[test]
    fn tv_0874_11_a_42_character_z_payload_is_accepted_and_returned_unchanged() {
        // Find a 32-byte value whose base58btc encoding is 42 characters
        // (the length a value takes when its leading byte is zero).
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
        // … and this module does not: it is accepted and returned unchanged.
        assert_eq!(parse_identity_did(canon.as_str()).unwrap(), canon);
        assert!(identity_dids_equal(canon.as_str(), canon.as_str()));
    }
}
