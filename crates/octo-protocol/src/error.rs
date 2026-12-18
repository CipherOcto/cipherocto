//! Protocol errors (RFC-0871 §Error Handling).

use octo_ident::DidError;

use thiserror::Error;

/// Why a signing key is refused for an identity.
///
/// A verdict about the **key's standing**, not about the signature: the
/// signature has already verified by the time this is consulted. Each variant
/// is a distinct misbehaviour class, because the operator response differs —
/// a root key signing envelopes is a cold-storage failure, an unbound key is a
/// forgery attempt, and a revoked key is a rotation question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignerBinding {
    /// The key is the identity's own root key. RFC-0979 R2 forbids this: the
    /// root derives operational keys and signs rotation and revocation
    /// linkage, and signing envelopes with it is what the whole derivation
    /// exists to prevent.
    RootKey,
    /// The key is a verification method of the identity that has been revoked.
    ///
    /// Refused, and deliberately so, even though RFC-0853 §12 keeps signatures
    /// made before the revocation epoch valid "to avoid chain reorganization".
    /// The reason is not that the envelope lacks a signing time — it is that
    /// **the party who would assert that time is the key that was revoked**. A
    /// self-asserted `signed_at` would let a revoked key mint signatures that
    /// claim to predate its own revocation, which is the attack revocation
    /// exists to stop. Nothing else in the envelope bounds the signing time
    /// either: the expiry, the nonce and the envelope id are all chosen by the
    /// sender.
    ///
    /// So "made before the revocation" is knowable only to a verifier that
    /// observed the signature before the revocation, and this crate refuses a
    /// first-time arrival under a revoked key. Retroactive validity needs an
    /// independent witness of when a signature existed — a notary, or a
    /// receiver-side first-seen record that outlives the envelope — not a field
    /// the signer fills in.
    RevokedMethod,
    /// The key is not a verification method of this identity at all.
    Unbound,
    /// The key is an unrevoked verification method, but its derivation
    /// provenance names a purpose other than `envelope-sign` (RFC-0983 §W8).
    ///
    /// A method whose `derivation` is `None` is not a derived key and is not
    /// subject to this check.
    WrongPurpose,
    /// The identity has no document, so no key can be bound to it.
    UnknownIdentity,
}

/// Errors surfaceable by NodeEnvelope construction, dispatch, and verification.
///
/// Per RFC-0871 §Error Handling, each variant maps to a specific caller-domain
/// failure mode. Receivers should propagate these via the `NodeEnvelope`
/// response (per RFC-0871 §Algorithms step 6).
#[derive(Debug, Error)]
pub enum ProtocolError {
    /// `from_did` did not validate via `octo_ident::CanonicalCodec::parse()`.
    /// Per RFC-0875 Rule G5.9 (check 2): a **shape** check, not a form
    /// check — the canonical and signature forms are syntactically identical
    /// (RFC-0872 Rule G1.2), so this check cannot detect a form mismatch.
    #[error("invalid DID shape: {0}")]
    InvalidDid(String),

    /// Envelope expired (`expires_at_unix_ms <= now`). Per RFC-0871
    /// §Adversary Analysis A4 (TTL manipulation defense) and §Test Vectors TV2.
    #[error("envelope expired: now={now_unix_ms}, expires_at_unix_ms={expires_at_unix_ms}")]
    Expired {
        /// Current unix-time milliseconds at the receiver.
        now_unix_ms: u64,
        /// Sender-supplied TTL ceiling (unix-time milliseconds).
        expires_at_unix_ms: u64,
    },

    /// Replay detected: `envelope_id` already in the receiver's seen-set.
    /// Per RFC-0871 §Adversary Analysis A1 + §Test Vectors TV3.
    #[error("replay detected: envelope_id={0:?}")]
    ReplayDetected([u8; 32]),

    /// The envelope's `envelope_id` is not the id its own fields derive.
    ///
    /// `compute_envelope_id` hashes the envelope with `envelope_id` zeroed and
    /// `authorization` cleared, so the id is a **commitment** to `nonce`,
    /// `expires_at_unix_ms`, `to_node_id`, `payload_kind`, `version_tag` and
    /// the payload. A receiver that never recomputes it verifies a signature
    /// over a **claimed** digest, and every field the id is supposed to bind is
    /// unauthenticated — a captured signed envelope can be re-addressed or
    /// re-kinded and still verify, and a capability-only or proof-only vector
    /// replays without limit behind a fresh id and a fresh nonce.
    ///
    /// `DeterministicEnvelope`, the DOT transport envelope, has always
    /// recomputed `derive_envelope_id` before verifying; this variant is the
    /// `NodeEnvelope` path's equivalent.
    #[error("envelope_id mismatch: claimed={claimed:?}, computed={computed:?}")]
    EnvelopeIdMismatch {
        /// The id the envelope carries.
        claimed: [u8; 32],
        /// The id its own fields derive.
        computed: [u8; 32],
    },

    /// Nonce reuse within TTL: `nonce` was already observed for the
    /// `(from_did, nonce)` pair within the TTL window.
    #[error("nonce reuse: from_did={from_did}, nonce={nonce:?}")]
    NonceReuse {
        /// Sender DID that re-used the nonce.
        from_did: String,
        /// Re-used nonce.
        nonce: [u8; 32],
    },

    /// Unknown payload kind (no handler registered). Per RFC-0871
    /// §Adversary Analysis A5 + RFC-0965 §3.2 fail-closed pattern.
    #[error("unknown payload kind: {0:?}")]
    UnknownPayloadKind([u8; 16]),

    /// One or more authorizations failed verification (logical AND per
    /// RFC-0871 §Adversary Analysis A6).
    #[error("authorization failed: {0}")]
    AuthorizationFailed(String),

    /// The envelope's asserted sender does not name the key that signed it.
    ///
    /// RFC-0976 Rule G5 makes `from_did` an asserted echo: the receiver derives
    /// the identity from the signer's key and MUST refuse a value that does not
    /// name that key, the refusal being **by key** — the canonical and the
    /// signature form are two spellings of one key and both are accepted for
    /// it. RFC-0976 Rule G6 adds that the comparison is never string equality.
    ///
    /// This is a distinct class from [`ProtocolError::AuthorizationFailed`]: the
    /// signature is good, the claim about who sent it is not. Before this
    /// variant existed the dispatcher verified the signature under the key in
    /// `signer_did` and never compared that key with `from_did`, so any key
    /// could sign an envelope claiming any sender.
    #[error("envelope from_did {from_did} does not name the signing key {signer_did}")]
    SenderSignerMismatch {
        /// The sender the envelope claims.
        from_did: String,
        /// The key that actually signed the authorization.
        signer_did: String,
    },

    /// The signing key is not a key this identity may sign envelopes with.
    ///
    /// This is the RFC-0979 R2 enforcement point, and it is only reachable
    /// when a [`crate::dispatch::ReferenceDispatcher`] is given a key
    /// registry. Without one the dispatcher keeps the RFC-0976 Rule G5/G6
    /// rule — `from_did` must name the signing key — because it has no way to
    /// tell an operational key from a stranger's.
    #[error("signing key {signer_did} is not bound to {from_did}: {binding:?}")]
    SignerNotBound {
        /// The identity the envelope claims to come from.
        from_did: String,
        /// The key that signed the authorization.
        signer_did: String,
        /// Why the key is refused.
        binding: SignerBinding,
    },

    /// Unknown authorization discriminator in `Authorization::Raw`. Per
    /// RFC-0871 §Compatibility (forward-compat via Raw, fail-closed if no
    /// handler registered).
    #[error("unknown authorization discriminator: {0:?}")]
    UnknownAuthDiscriminator([u8; 16]),

    /// TTL exceeded the node's configured TTL ceiling
    /// (`DispatcherConfig::max_ttl_secs`).
    /// Per RFC-0875 Rule G5.9 (check 3) and RFC-0871 §Adversary Analysis A4
    /// (TTL manipulation defense).
    #[error(
        "TTL ceiling exceeded: requested={requested_unix_ms_offset_secs}s, ceiling={ceiling_secs}s"
    )]
    TtlCeilingExceeded {
        /// TTL offset in seconds (sender-supplied).
        requested_unix_ms_offset_secs: u64,
        /// The node's configured TTL ceiling (seconds).
        ceiling_secs: u64,
    },

    /// The envelope's recipient is not this node (RFC-0872 §Error Handling).
    ///
    /// RFC-0872 Rule G5.1 requires a response to be addressed to
    /// `RecipientRef::Direct` of the requester's node id. An envelope
    /// addressed to a domain, or to another node, is not for this receiver.
    /// The variant did not exist before RFC-0872: the dispatcher performed
    /// no recipient check at all, so a misdelivered response was accepted
    /// and routed as if it were addressed here.
    #[error("invalid recipient: {0}")]
    InvalidRecipient(String),

    /// Borsh (de)serialization error.
    #[error("serialization error: {0}")]
    SerializationError(String),

    /// A field identifier outside the DCS bound `0..=65535`.
    ///
    /// Per RFC-0130 Amendment 2, an identifier above the bound is refused as
    /// out of range and not as a mismatch with the schema, so the two
    /// refusals are distinguishable by their value and not only by their
    /// message. This is the protocol layer's spelling of the DCS error code
    /// `DCS_FIELD_ID_OUT_OF_RANGE`.
    #[error("field identifier out of range: {id}")]
    FieldIdOutOfRange {
        /// The identifier that was refused.
        id: u32,
    },

    /// Wire version discriminator was not `VERSION_TAG_V1` or `VERSION_TAG_V2`
    /// at `NodeEnvelope::build` time, OR a received envelope's `version_tag`
    /// is not `VERSION_TAG_V2` at `NodeEnvelope::verify_version` time.
    /// Per RFC-0871 §14.1: V1 receipts are hard-rejected post-cutover; the
    /// inner `u8` is the observed value for operator diagnostics.
    #[error("unsupported envelope wire version: 0x{0:02x}")]
    UnsupportedVersion(u8),
}

impl From<DidError> for ProtocolError {
    fn from(e: DidError) -> Self {
        ProtocolError::InvalidDid(e.to_string())
    }
}

impl From<borsh::io::Error> for ProtocolError {
    fn from(e: borsh::io::Error) -> Self {
        ProtocolError::SerializationError(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_did_error_to_protocol_error() {
        let e: ProtocolError = DidError::UnrecognizedShape.into();
        assert!(matches!(e, ProtocolError::InvalidDid(_)));
    }

    #[test]
    fn replay_detected_carries_envelope_id() {
        let id = [0xab; 32];
        let e = ProtocolError::ReplayDetected(id);
        assert_eq!(
            e.to_string(),
            format!("replay detected: envelope_id={:?}", id)
        );
    }

    #[test]
    fn invalid_recipient_carries_the_reason() {
        let e = ProtocolError::InvalidRecipient("domain-addressed".into());
        assert!(e.to_string().contains("domain-addressed"));
    }

    #[test]
    fn expired_carries_timestamps() {
        let e = ProtocolError::Expired {
            now_unix_ms: 1000,
            expires_at_unix_ms: 500,
        };
        assert!(e.to_string().contains("now=1000"));
        assert!(e.to_string().contains("expires_at_unix_ms=500"));
    }
}
