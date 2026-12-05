//! The RFC-0853 §1.1 HKDF-BLAKE3 primitive, in its one home.
//!
//! # Why this crate exists
//!
//! The primitive used to live in `octo-network`, a Layer C crate that depends on
//! `octo-ident`. That placed it **above** two crates that need it:
//! `octo-ident` cannot depend on `octo-network` because the arrow points the
//! other way, and `octo-sync` cannot depend on it because it is the leaf the
//! Stoolap fork consumes. So `octo-sync` wrote its own derivation, and the two
//! disagreed — see mission
//! `the-mission-key-ring-is-not-the-kdf-its-own-spec-names`.
//!
//! A crypto primitive belongs in Layer A, below every crate that uses it. This
//! is that home: one implementation, reachable by `octo-ident`, `octo-sync` and
//! `octo-network` alike.
//!
//! # The construction
//!
//! This is BLAKE3's **extract-and-expand**, not RFC 5869's HKDF, and the
//! substitution is forbidden (RFC-0853 §1.1 as corrected in v1.2.0, RFC-0858
//! §4.1). Neither step is an HMAC.
//!
//! ```text
//! salt_key = salt padded with 0x00 to 32 bytes (truncated to 32 if longer)
//! prk      = BLAKE3-keyed(salt_key, ikm)                  -- 32 bytes
//! T(1)     = BLAKE3-keyed(prk, info || 0x01)              -- XOF stream
//! T(2)     = BLAKE3-keyed(prk, info || 0x02)              -- XOF stream
//! output   = first `length` bytes of T(1) || T(2) || ...  -- truncated
//! ```
//!
//! The salt rule is the footgun RFC-0858 documents: a label longer than 32 bytes
//! is **truncated**, silently, and a caller that does not know that derives a
//! key from a prefix of its own label. A caller that needs a longer domain
//! string puts it in `info`, which is used exactly as given.
//!
//! # Layer
//!
//! Layer A: a crypto primitive. It depends on nothing in the tree, and nothing
//! may make it depend on anything.

/// Why a derivation was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HkdfError {
    /// The requested output exceeds what the construction can produce.
    ///
    /// The counter is a `u8`, so the construction yields at most 255 blocks of
    /// 32 bytes. A Class A derivation MUST NOT abort the process, so an
    /// over-long request is an error rather than a panic.
    #[error("requested {requested} bytes of output, which exceeds the {max} the construction can produce")]
    OutputTooLong {
        /// What the caller asked for.
        requested: usize,
        /// The most the construction can produce.
        max: usize,
    },
}

/// The most output the construction can produce: 255 blocks of 32 bytes.
pub const MAX_OUTPUT_LEN: usize = 255 * 32;

/// HKDF-BLAKE3 key derivation (RFC-0853 §1.1, RFC-0858 §4.1).
///
/// The output length is **fallible**: see [`MAX_OUTPUT_LEN`].
///
/// # Errors
/// [`HkdfError::OutputTooLong`] when `output` asks for more than
/// [`MAX_OUTPUT_LEN`] bytes.
pub fn hkdf_blake3(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    output: &mut [u8],
) -> Result<(), HkdfError> {
    if output.len() > MAX_OUTPUT_LEN {
        return Err(HkdfError::OutputTooLong {
            requested: output.len(),
            max: MAX_OUTPUT_LEN,
        });
    }

    // Extract: PRK = BLAKE3::keyed(salt, ikm)
    let mut salt_key = [0u8; 32];
    let len = salt.len().min(32);
    salt_key[..len].copy_from_slice(&salt[..len]);
    let mut extractor = blake3::Hasher::new_keyed(&salt_key);
    extractor.update(ikm);
    let prk = *extractor.finalize().as_bytes();

    // Expand: T(counter) = BLAKE3::keyed(PRK, info || counter), taken from the
    // XOF stream so a block can be truncated to the bytes still wanted.
    let mut offset = 0;
    let mut counter = 1u8;
    while offset < output.len() {
        let mut expander = blake3::Hasher::new_keyed(&prk);
        expander.update(info);
        expander.update(&[counter]);
        let mut xof_reader = expander.finalize_xof();
        let chunk_len = (output.len() - offset).min(32);
        let mut chunk = [0u8; 32];
        xof_reader.fill(&mut chunk[..chunk_len]);
        output[offset..offset + chunk_len].copy_from_slice(&chunk[..chunk_len]);
        offset += chunk_len;
        counter = counter.wrapping_add(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The byte-exact vector.
    ///
    /// The expected value was computed by an **independent** implementation —
    /// the `blake3` Python package — not by this code, so the test pins the
    /// construction rather than pinning this implementation against itself. A
    /// derivation whose only evidence is a determinism test is one that passes
    /// while disagreeing with the spec, which is how `octo-sync`'s key ring
    /// diverged.
    #[test]
    fn the_derivation_matches_an_independent_implementation() {
        let mut out = [0u8; 32];
        hkdf_blake3(b"cipherocto/test/salt", &[0x42; 32], b"vector-1", &mut out).unwrap();
        assert_eq!(
            hex(&out),
            "76a5ab54d9e5af964ea604e74525952767599af981dd55a0a5b5de1d3495d7ce",
            "RFC-0853 §1.1 for (salt, ikm=0x42*32, info=vector-1, 32 bytes)"
        );
    }

    /// The sync key ring's own vector, so the primitive and its most
    /// consequential caller are pinned by the same independent computation.
    #[test]
    fn the_sync_key_ring_inputs_derive_the_published_keys() {
        let mut out = [0u8; 64];
        hkdf_blake3(b"sync:v1", &[0x42; 32], &[0x11; 32], &mut out).unwrap();
        assert_eq!(
            hex(&out[0..32]),
            "e44831c527e5f8668bc2fa53a46922cc299d7ee483ca6868f35a2b35da442fd0",
            "transport_key"
        );
        assert_eq!(
            hex(&out[32..64]),
            "7f19c968856e7427b7b03dbfb416abd276ef391d1a545432560e9a7101ecff8d",
            "execution_key"
        );
    }

    #[test]
    fn a_salt_longer_than_32_bytes_is_truncated() {
        // RFC-0858's documented footgun, pinned: the two salts share their
        // first 32 bytes and therefore derive the same key.
        let long = [0x61u8; 40];
        let short = [0x61u8; 32];
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        hkdf_blake3(&long, b"ikm", b"info", &mut a).unwrap();
        hkdf_blake3(&short, b"ikm", b"info", &mut b).unwrap();
        assert_eq!(a, b, "a label past 32 bytes is silently truncated");
    }

    #[test]
    fn a_shorter_salt_is_zero_padded() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        hkdf_blake3(b"abc", b"ikm", b"info", &mut a).unwrap();
        let mut padded = [0u8; 32];
        padded[..3].copy_from_slice(b"abc");
        hkdf_blake3(&padded, b"ikm", b"info", &mut b).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn output_is_a_prefix_of_a_longer_request() {
        let mut short = [0u8; 16];
        let mut long = [0u8; 64];
        hkdf_blake3(b"s", b"i", b"n", &mut short).unwrap();
        hkdf_blake3(b"s", b"i", b"n", &mut long).unwrap();
        assert_eq!(short[..], long[..16]);
    }

    #[test]
    fn an_over_long_request_is_refused_rather_than_panicking() {
        let mut out = vec![0u8; MAX_OUTPUT_LEN + 1];
        assert_eq!(
            hkdf_blake3(b"s", b"i", b"n", &mut out),
            Err(HkdfError::OutputTooLong {
                requested: MAX_OUTPUT_LEN + 1,
                max: MAX_OUTPUT_LEN,
            })
        );
    }

    #[test]
    fn the_largest_request_the_construction_allows_succeeds() {
        let mut out = vec![0u8; MAX_OUTPUT_LEN];
        assert!(hkdf_blake3(b"s", b"i", b"n", &mut out).is_ok());
    }
}
