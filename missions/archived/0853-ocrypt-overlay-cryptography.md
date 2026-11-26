# Mission: OCrypt Overlay Cryptography

## Status

Implemented (8 files, 75 tests: suite, identity, session, mission keys, envelope, attestation, onion, randomness)

## RFC

RFC-0853: Overlay Cryptography (OCrypt)

## Amendment — 2026-11-26, after RFC-0858's acceptance

RFC-0853's amendments were **ratified on 2026-11-26**, the same day RFC-0858 was Accepted.
Two of this mission's statements do not match the ratified text or the shipped code, and they
are corrected here. The record is kept as a record of that work, and no criterion checkbox is
touched.

**The nonce width.**

- **"Nonce MUST be derived via HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", ...)[0..24]"** —
  **12 bytes, not 24.** RFC-0853's envelope derivation takes `[0..12]`, which is the
  ChaCha20-Poly1305 nonce width, and the shipped `crates/octo-network/src/ocrypt/session.rs`
  says so in its own constant: `NONCE_SIZE: usize = 12`, with the comment "Nonce size for
  ChaCha20-Poly1305 (12 bytes, not 24)". **A 24-byte nonce would be wrong for this AEAD**,
  and the note is the instruction an implementer would have read.

**The granularity of the forward secrecy.**

- **"Forward secrecy via ephemeral per-message keys"** — **per-session, not per-message.**
  RFC-0853 states the property as "Forward secrecy **for this RFC's own session layer**
  (ephemeral **per-session** keys, §3)", and says separately that the **onion path has none**
  of it, because there the hop agreement is ephemeral-static and the relay contributes its
  static long-term key. The shipped code matches the RFC and not the criterion: `derive_session_key`
  takes one X25519 shared secret and the two ephemerals and returns **one session key**, and
  `derive_envelope_key` derives a per-envelope key from that same shared secret rather than
  from a fresh ephemeral. **The property the criterion claims — a fresh key per message — is
  not the property that exists**; the property that exists is that a **session**'s compromise
  does not expose **past sessions**, and only if the ephemeral is erased.

## Summary

Implement the cryptographic layer with CryptoSuiteId, sovereign identity extension, session handshake (X25519 + HKDF-BLAKE3), mission key hierarchy, envelope encryption, and consensus boundary enforcement.

## Acceptance Criteria

- [x] `CryptoSuiteId` with hash_id, signature_id, kdf_id, aead_id, kex_id
- [x] Implement `OverlayIdentity` with peer_id, public_key, identity_epoch, capabilities_root, signature
- [x] PlatformBinding with platform_type, external_identifier_hash, proof_signature
- [x] Session handshake: X25519 → HKDF-BLAKE3 → ChaCha20-Poly1305
- [x] Forward secrecy via ephemeral per-message keys — **corrected 2026-11-26**: the keys are **per-session**, not per-message; RFC-0853 says "ephemeral per-session keys", and the shipped `derive_session_key` returns one session key per handshake. See the amendment above
- [x] Mission key hierarchy: mission_root_key, transport_keys_root, relay_keys_root, execution_keys_root
- [x] Envelope encryption/decryption with canonicalization before encryption
- [x] `CryptoError` enum with ConsensusBoundaryViolation variant
- [x] Unit tests: 15+ tests covering key derivation, encryption round-trip, nonce uniqueness
- [x] `cargo fmt -- --check` passes
- [x] `cargo test -p octo-network` passes (638 total)

## Claimant

@agent (Jcode)

## Location

`crates/octo-network/src/ocrypt/`

## Complexity

Very High

## Prerequisites

- Mission 0850: DOT Core Envelope and Native P2P

## Implementation Notes

- See `docs/07-developers/networking-implementation-guide.md` for concrete Rust code
- Use `x25519-dalek` for key exchange, `chacha20poly1305` for AEAD, `hkdf` for KDF
- Nonce MUST be derived via HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", ...)[0..12] — NEVER zero — **corrected 2026-11-26**: this said 24 bytes; RFC-0853 and the shipped `NONCE_SIZE` both say 12, which is the ChaCha20-Poly1305 nonce width
- Plaintext canonicalization happens BEFORE encryption (consensus boundary)
- CryptoError::ConsensusBoundaryViolation enforces RFC-0008 Class A/B/C separation

## Reference

- RFC-0853: Overlay Cryptography (§1, §3, §4, §5, §6, §7, §13, §14)
- `docs/07-developers/networking-implementation-guide.md` (Error Types, Cargo Dependencies)
- `crates/octo-core/src/identity.rs` (existing Identity to extend)
