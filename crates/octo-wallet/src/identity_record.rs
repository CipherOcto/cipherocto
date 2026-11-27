//! Layer B `[ADD]` substrate for RFC-0011 §Subcommand Taxonomy.
//!
//! New types consumed by the `octo-cli` (Layer C/D) `identity` subcommand
//! tree. Pure additions to the existing identity substrate — does NOT modify
//! any existing `IdentityKey` fields, methods, or behavior.
//!
//! **The canonical DID form is `did:octo:z<base58btc>`** — the RFC-0010
//! canonical codec's wire form over the hash of the key. It is **not**
//! `did:octo:<encoded-pubkey>`: the payload is the canonical codec's
//! base58btc encoding, and the encoded bytes are a **hash** of the key, not
//! the key itself. RFC-0873 §A1 elected this form as the one identity form
//! and retired the legacy hex forms, and RFC-0874 §A2 tells the forms apart
//! by their **shape** rather than by their prefix.
//!
//! This module exposes a `Did` newtype wrapper that the CLI composes into
//! `IdentityShowOutput` rows.

use serde::{Deserialize, Serialize};

/// Serde adapter for a variable-length key. The fixed-width `serde_bytes_32`
/// module serialises the same way — `serde_bytes::Bytes` over JSON is a plain
/// sequence — so a 32-byte key round-trips byte-identically through this and an
/// existing `store.json` reads unchanged. Widened by mission 0009-cd.
mod serde_bytes_key {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        serde_bytes::Bytes::new(bytes).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        Ok(serde_bytes::ByteBuf::deserialize(d)?.into_vec())
    }
}

/// Serde adapter for `[u8; 32]` fields (matches the `market_delivery`
/// pattern; serde's derive does not auto-implement for fixed arrays).
mod serde_bytes_32 {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        serde_bytes::Bytes::new(bytes).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let v: serde_bytes::ByteArray<32> = serde_bytes::ByteArray::deserialize(d)?;
        Ok(v.into_array())
    }
}

/// Serde adapter for `LifecycleState`.
///
/// `LifecycleState` is `#[repr(u8)]` with cross-implementation-deterministic
/// discriminants (RFC-0009 Appendix A). We serialize/deserialize as the raw
/// `u8` byte so the wire form matches the RFC-0009 Appendix A table exactly
/// (forward-compat: unknown discriminants fail closed via `from_u8` returning
/// `None`).
mod serde_lifecycle_state {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::lifecycle::{from_u8, LifecycleState};

    // Serde's `#[serde(with = ...)]` calls `serialize(&value, serializer)`;
    // the reference is required by serde's contract. Clippy's
    // `trivially_copy_pass_by_ref` lint fires because `LifecycleState` is a
    // single-byte `Copy` enum — the signature is dictated by serde.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn serialize<S: Serializer>(state: &LifecycleState, s: S) -> Result<S::Ok, S::Error> {
        // SAFETY: `LifecycleState` is `#[repr(u8)]` with defined variants
        // (Designated=0x00, Active=0x01, Rotating=0x02, Revoked=0x03).
        let byte = *state as u8;
        byte.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<LifecycleState, D::Error> {
        let byte = u8::deserialize(d)?;
        from_u8(byte).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown LifecycleState discriminant: 0x{byte:02x}"))
        })
    }
}

/// The canonical DID. Newtype wrapper for `String`.
///
/// The wrapped string is the canonical wire form `did:octo:z<base58btc>` —
/// the RFC-0010 canonical codec's encoding of the key's hash. Validation
/// against `octo_ident::CanonicalCodec` is intentionally NOT done
/// here — the CLI decides whether to accept legacy forms based on its own
/// policy. The substrate just carries the bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Did(pub String);

impl Did {
    /// Borrow the inner DID string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Did {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Did {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&str> for Did {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// Identity record (Layer B `[ADD]` — exposed by `identity_record`).
///
/// Snapshot of an identity as stored in the on-disk wallet. Distinct from
/// the live `IdentityKey` (which holds the HSM adapter + lifecycle fields);
/// this is the persisted, serializable view that `octo-cli identity show`
/// reads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityRecord {
    /// The canonical DID — the RFC-0010 canonical codec's wire form
    /// `did:octo:z<base58btc>` over the key's hash (RFC-0873 §A1).
    pub did: Did,
    /// The identity's public key, whatever length its algorithm uses.
    ///
    /// Widened by mission 0009-cd. `serde_bytes_32` deserialised through
    /// `ByteArray<32>`, which refuses any length but 32 outright.
    #[serde(with = "serde_bytes_key")]
    pub pubkey_bytes: Vec<u8>,
    /// Lifecycle state at snapshot time.
    #[serde(with = "serde_lifecycle_state")]
    pub lifecycle: crate::lifecycle::LifecycleState,
    /// HSM slot id (None for `InMemorySigner`-backed identities).
    pub hsm_slot: Option<u32>,
    /// Unix timestamp (seconds) of registration.
    pub registered_at_unix: i64,
    /// Rotation history (newest first or insertion order — TBD by consumer).
    /// Distinct from the live `IdentityKey::successor_key` linkage.
    pub rotation_history: Vec<IdentityRotationEvent>,
    /// True after `complete_rotation()` succeeds so a completed rotation
    /// is visible in the index rather than inferable (mission
    /// 0011-x-s-a-wallet-store-identity §AC-36). Additive with a serde
    /// default of `false`, so a `store.json` written before this field
    /// existed still parses. Distinct from `Revoked` lifecycle state:
    /// a deprecated record is still in `Active` lifecycle and can
    /// still sign during the grace window per RFC-0009 §Lifecycle
    /// row 3, but the rotation handoff is complete.
    #[serde(default)]
    pub deprecated: bool,
    /// The verification-method id this identity signs under, as the 16 raw
    /// bytes of its `Uuid` (RFC-0009 §Domain separation).
    ///
    /// Persisted rather than derived, and `None` when the record predates
    /// the prefix. Both matter:
    ///
    /// - **Persisting it** is what stops rotation from succeeding on a live
    ///   key and failing after the store is reopened. Without this field the
    ///   key context exists only in memory, so any behaviour that depends on
    ///   it silently depends on whether the process has saved recently.
    /// - **`None` is not an invitation to invent one.** RFC-0009 forbids
    ///   deriving this from the public key and forbids allocating it at
    ///   signing time; an identity whose record carries none still signs
    ///   unprefixed and still revokes, it simply cannot produce a bound
    ///   proof. See `IdentityKey::revoke`.
    ///
    /// Stored as raw bytes rather than a `VerificationMethodId` so this
    /// struct does not need `octo-ident`'s optional serde feature, matching
    /// how `pubkey_bytes` is handled.
    #[serde(default)]
    pub verification_method_id: Option<[u8; 16]>,
}

/// Identity rotation event (Layer B `[ADD]` — distinct from `RotationEvent`
/// in `vault_rotation` which is a different domain).
///
/// One rotation in an identity's history. Carries the 32-byte rotation id,
/// the successor DID, and the 64-byte signature proof (Ed25519 over
/// `b"rotate" || successor_pubkey`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityRotationEvent {
    /// 32-byte rotation id (opaque identifier for this rotation event).
    #[serde(with = "serde_bytes_32")]
    pub rotation_id: [u8; 32],
    /// Unix timestamp (seconds) when rotation started.
    pub started_at_unix: i64,
    /// Unix timestamp (seconds) when the grace period expires.
    pub grace_expires_at_unix: i64,
    /// The canonical DID of the successor identity — the same RFC-0010
    /// canonical wire form (RFC-0873 §A1).
    pub successor_did: Did,
    /// The predecessor's rotation proof, whatever length its algorithm produces.
    ///
    /// Widened by mission 0009-cd. Ed25519 and stark-schnorr both produce 64
    /// bytes today, which is why the fixed width went unnoticed.
    #[serde(with = "serde_bytes_key")]
    pub signature_proof: Vec<u8>,
    /// Whether this event's `successor_did` resolves to a record in the
    /// index.
    ///
    /// **Added by the RFC-0873 A6 migration.** The migration rewrites
    /// every rotation event's successor DID through the old-to-new map.
    /// An event whose successor is **not** among the records has no key to
    /// re-mint from, so its successor keeps the spelling it had — and the
    /// event is marked not-lookup-bearing, so a caller that treated the
    /// successor as a pointer into the index knows not to.
    ///
    /// `true` for every event written by a writer that does not
    /// distinguish the two cases, and for every event whose successor is
    /// in the record set. A version-1 index carries the default, because
    /// its events all named records.
    #[serde(default = "default_lookup_bearing")]
    pub lookup_bearing: bool,
}

/// The default for `IdentityRotationEvent::lookup_bearing`.
///
/// `true`: an event written before the distinction existed always named a
/// record, and an event that does name one is lookup-bearing.
fn default_lookup_bearing() -> bool {
    true
}

// Wallet store handle lives in `crate::identity_store` (mission
// 0011-x-s-a-wallet-store-identity). The on-disk substrate and
// `WalletIndex` are owned by that module; this module only carries
// the data types (`Did`, `IdentityRecord`, `IdentityRotationEvent`).
