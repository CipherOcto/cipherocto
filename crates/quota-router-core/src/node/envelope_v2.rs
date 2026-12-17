//! Quota-router NodeEnvelope adoption (RFC-0870 §NodeEnvelope Adoption +
//! mission 0870-b-envelope-adoption).
//!
//! Layer-2 (octo-wallet) wire-format upgrade path: the existing per-payload
//! discriminator bytes (0xC3–0xCB) are preserved as the **legacy wire form**
//! for the 6-month backward-compat window mandated by RFC-0870 §NodeEnvelope
//! Adoption. New outbound envelopes are wrapped in `octo_protocol::NodeEnvelope`
//! (RFC-0871) carrying the same payload body (binary-serialized via the
//! existing `envelope()` helper) plus a length-discriminator prefix-free
//! canonical borsh serialization + Ed25519 signature in `Authorization::Signature`.
//!
//! ## Why both legacy AND new?
//!
//! RFC-0870 §NodeEnvelope Adoption mandates a 6-month dual-form window so
//! existing mesh nodes can roll out the upgrade without breaking
//! interop. After window expiry the legacy path deprecates (mission
//! 0870-b follow-on).
//!
//! ## Why HMAC (`compute_hmac`) is preserved on the inner payload body
//!
//! RFC-0870 amendment says: "existing signature/HMAC patterns preserved as
//! `Authorization::Signature`". The HMAC pattern operates over the
//! inner payload (legacy semantics); the new Ed25519 signature operates over
//! the `NodeEnvelope` wrapper (RFC-0871 §Adversary Analysis A6). Both
//! defenses layer: an attacker must forge both Ed25519 (over the envelope
//! wrapper) AND the HMAC (over the inner payload) to inject a malicious
//! message.
//!
//! ## Canonical DID derivation
//!
//! The router node's `from_did` is derived from its `identity_key` (32-byte
//! Ed25519 seed) into the **signature form** `did:octo:z<base58btc(public_key)>`
//! — the raw public key, not the RFC-0010 canonical hash form.
//! RFC-0872 §Algorithms A3 names that form `IdentityForm::SignatureDid`,
//! and RFC-0871 requires it in `NodeEnvelope.from_did`: the signature
//! verifier recovers the verifying key from exactly those bytes.

use borsh::BorshDeserialize;
use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
use octo_protocol::payload_kind::PayloadKindId;
use octo_protocol::recipient::RecipientRef;
use octo_protocol::{signature_preimage, NodeEnvelope, ProtocolError, WireDid};

use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;

use super::provider::{NetworkId, RouterNodeId};

/// Build the router node's `from_did` from its 32-byte identity key.
///
/// The wire form is `did:octo:z<base58btc(verifying_key)>` — the raw 32-byte
/// Ed25519 public key. This is **the signature form**
/// (`IdentityForm::SignatureDid`, RFC-0872 §Algorithms A3), and it is
/// symmetric with
/// `octo_protocol::authorization::verify_authorization_signature`, which
/// base58-decodes the `did:octo:z<...>` payload and constructs the
/// `VerifyingKey` from the resulting 32 bytes. Without this alignment the
/// signature verifier would reconstruct the wrong key (the hash payload
/// rather than the raw PK) and every signed envelope would fail
/// verification.
///
/// # Why NOT the RFC-0010 canonical form?
///
/// RFC-0010 F4 defines the canonical DID as `did:octo:z<base58btc(blake3(BINDING_DOMAIN || pk))>` —
/// the wire form encodes the BLAKE3 hash, NOT the PK. That is the
/// **canonical form** (`IdentityForm::CanonicalDid`, RFC-0872 §Algorithms
/// A2): the HUMAN-facing identifier, and the form a `RecipientRef::Domain`
/// slot carries. For MACHINE signature verification the verifier needs the
/// PK itself, so `from_did` and `signer_did` carry the signature form. The
/// two forms are syntactically identical — same prefix, same 43–44
/// base58btc characters — so the FIELD, not the bytes, is what
/// distinguishes them (RFC-0872 Rule G1.1).
///
/// # Why the name changed
///
/// This function used to be called `node_canonical_did`, and the name was
/// wrong: it has always produced the signature form, never the canonical
/// one. A reader who trusted the name would conclude that the router's
/// envelopes carry the canonical DID, and would be wrong in exactly the way
/// RFC-0872 exists to end.
#[must_use]
pub fn node_signature_did(identity_key: &[u8; 32]) -> WireDid {
    let sk = SigningKey::from_bytes(identity_key);
    let pk_bytes = sk.verifying_key().to_bytes();
    let encoded = bs58::encode(&pk_bytes).into_string();
    WireDid::new(format!("did:octo:z{encoded}"))
}

/// Build a `NodeEnvelope` (RFC-0871) wrapping a quota-router payload body.
///
/// `payload_body` is the borsh-encoded inner payload (typically the existing
/// `envelope()` helper output, just the bincode-serialized payload without
/// the discriminator byte). The wrapper adds:
/// - `from_did` = the sender's **signature-form** DID
///   (`did:octo:z<base58btc(public_key)>`, RFC-0872 §Algorithms A3) — the
///   form the signature verifier can recover a verifying key from.
/// - `to_node_id` = broadcast (quota router gossip hit every peer).
/// - `payload_kind` = the RFC-0870-namespaced UUID for the payload type
///   (see `octo_protocol::payload_kind::QUOTA_*`).
/// - `authorization` = signature over the RFC-0871 §Algorithms signature
///   preimage using the node's identity key (RFC-0870 §NodeEnvelope
///   Authorization section).
/// - `nonce` = 32 bytes drawn from the OS CSPRNG (`rand::thread_rng`) for
///   every kind the router's `New` branch dispatches (RFC-0981 Rule D12).
///   It used to be `blake3(payload_body)`, so two emissions in one second
///   with unchanged state carried identical nonces and the second was
///   refused `NonceReuse`.
/// - `expires_at_unix_ms` = `now_unix_ms + ttl_secs * 1000`.
///
/// # Errors
///
/// Returns `ProtocolError::AuthorizationFailed` if signing fails (rare;
/// `ed25519_dalek::SigningKey` only fails on I/O which `Signature::to_bytes`
/// never triggers).
pub fn build_node_envelope(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    payload_kind: PayloadKindId,
    payload_body: Vec<u8>,
    ttl_secs: u64,
    now_unix_ms: u64,
) -> Result<NodeEnvelope, ProtocolError> {
    build_node_envelope_to(
        identity_key,
        network_id,
        RecipientRef::Broadcast,
        payload_kind,
        payload_body,
        ttl_secs,
        now_unix_ms,
    )
}

/// Build a `NodeEnvelope` addressed to an **explicit recipient**
/// (RFC-0876).
///
/// This is the recipient-aware form of [`build_node_envelope`], which always
/// addresses the broadcast scope. It exists because the sender's obligation
/// (RFC-0876 Rule G5.19) needs an envelope that names **one** node:
/// `RecipientRef::Named(did)` names the one node whose canonical DID is
/// `did`, and `RecipientRef::Direct(id)` names the node with that node id.
///
/// The envelope's `to_node_id` slot carries the recipient **as given**: the
/// sender's resolution is a **delivery decision**, not a re-addressing
/// (RFC-0876 Rule G5.19), so a `Named` slot stays a `Named` slot on the wire
/// and the receiver's own check (RFC-0876 Rule G5.20) is what admits it.
pub fn build_node_envelope_to(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    recipient: RecipientRef,
    payload_kind: PayloadKindId,
    payload_body: Vec<u8>,
    ttl_secs: u64,
    now_unix_ms: u64,
) -> Result<NodeEnvelope, ProtocolError> {
    let from_did = node_signature_did(identity_key);

    // RFC-0981 Rule D12: derive the envelope nonce from a CSPRNG (not the
    // payload hash), for every kind the router's `New` branch dispatches.
    // Two emissions in one second with unchanged state must differ.
    let nonce = {
        use rand::RngCore;
        let mut out = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut out);
        out
    };

    // RFC-0871 §Algorithms step 3: signature preimage is
    // `blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE", envelope_id || from_did || payload)`.
    // The preimage itself does not depend on the signature; we compute it
    // AFTER building the envelope (which requires an envelope_id — chicken
    // and egg). The conventional pattern is: build envelope with a
    // placeholder envelope_id, compute real envelope_id, then sign.
    // NodeEnvelope::build does that for us.

    let mut envelope = NodeEnvelope::build(
        from_did.clone(),
        recipient,
        payload_kind,
        payload_body,
        vec![], // authorization filled in below
        nonce,
        now_unix_ms.saturating_add(ttl_secs.saturating_mul(1000)),
        octo_protocol::envelope::VERSION_TAG_V2,
    )?;

    // Compute signature preimage + sign.
    let preimage = signature_preimage(&envelope.envelope_id, from_did.as_str(), &envelope.payload);
    let sk = SigningKey::from_bytes(identity_key);
    let sig = sk.sign(&preimage);
    let sig_bytes = Ed25519SignatureBytes::from_signature(&sig);

    envelope.authorization = vec![Authorization::Signature {
        signer_did: from_did,
        sig: sig_bytes,
    }];

    // NOTE: per RFC-0871 §Adversary Analysis A6, the signature is computed
    // *over* the envelope_id, and the envelope_id is computed over the
    // envelope with `authorization` cleared. That is what breaks the
    // chicken-and-egg: signing cannot perturb the id the signature is
    // computed over, because authorization is excluded from the derivation.
    //
    // So we must NOT recompute envelope_id after setting authorization —
    // the id is already correct, and recomputing it would fold the signature
    // into the field it is meant to certify.
    //
    // The verifier does not recompute the id either: it reads the id off the
    // wire and rebuilds the preimage from it. That is sound, because the id
    // is inside the preimage and so altering it invalidates the signature.
    // It does mean `envelope_id` is an authenticity-protected field rather
    // than an independently checkable one.
    //
    // `envelope_id_commits_to_contents_independently_of_authorization` pins
    // the property this depends on.

    // Touch network_id to silence dead-code lint when only used for
    // signature-bound context (kept for future binding).
    let _ = network_id;

    Ok(envelope)
}

/// Borsh-serialize a `NodeEnvelope` for outbound wire transport.
///
/// The RFC-0871 wire form is borsh-canonical (RFC-0126 §Class A). The
/// `NodeEnvelope` type carries `BorshSerialize`/`BorshDeserialize` derives
/// so this is a thin wrapper.
pub fn encode_node_envelope(envelope: &NodeEnvelope) -> Result<Vec<u8>, ProtocolError> {
    borsh::to_vec(envelope).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
}

/// Borsh-deserialize an inbound `NodeEnvelope` for dispatch.
pub fn decode_node_envelope(bytes: &[u8]) -> Result<NodeEnvelope, ProtocolError> {
    borsh::from_slice(bytes).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
}

/// Verify the legacy-vs-new envelope form on an inbound payload.
///
/// RFC-0870 §NodeEnvelope Adoption backward-compat window: legacy
/// discriminant-byte envelopes (first byte 0xC3–0xCB) coexist with new
/// `NodeEnvelope` envelopes (borsh-encoded). Detection rule:
///
/// - If payload is empty → error (cannot dispatch).
/// - Try to borsh-decode as `NodeEnvelope`. If it succeeds → `New`.
///   Borsh is a strict schema validator: a valid legacy `[disc: u8][bincode body]`
///   envelope will NOT decode as `NodeEnvelope` because the schema
///   (fixed-size envelope_id + UUID payload_kind + ...) does not match
///   a bare `[disc, ...]`. This avoids the prior bug where a borsh
///   envelope whose first byte (random envelope_id[0]) happened to
///   fall in 0xC3..=0xCB was misclassified as Legacy.
/// - Else, if first byte is in `0xC3..=0xCB` → `Legacy`.
/// - Else → error (unknown wire form).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvelopeForm<'a> {
    /// Legacy `[disc: u8][bincode body]` envelope (RFC-0870).
    Legacy { disc: u8, body: &'a [u8] },
    /// New RFC-0871 `NodeEnvelope` (borsh-encoded).
    New(&'a [u8]),
}

/// Classify an inbound payload as legacy `[disc: u8][bincode body]` or
/// new `NodeEnvelope` (borsh-encoded) form. See [`EnvelopeForm`].
#[must_use = "classify returns the envelope form needed for downstream dispatch"]
pub fn classify_envelope(payload: &[u8]) -> Result<EnvelopeForm<'_>, ProtocolError> {
    classify_envelope_impl(payload)
}

fn classify_envelope_impl(payload: &[u8]) -> Result<EnvelopeForm<'_>, ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::AuthorizationFailed("empty payload".into()));
    }
    // Strict borsh schema check first. Production traffic is borsh
    // `NodeEnvelope`; legacy is reserved for unit tests + backward-compat
    // windows. Borsh decoding is fast (no allocation for fixed-size
    // fields) and unambiguous: a real borsh envelope always decodes,
    // a legacy `[disc, ...]` envelope never decodes (schema mismatch).
    if NodeEnvelope::try_from_slice(payload).is_ok() {
        return Ok(EnvelopeForm::New(payload));
    }
    // Borsh decode failed. If the first byte is in the legacy disc
    // range (0xC3..=0xCB), treat as Legacy — the handler will
    // bincode-decode the body and dispatch by disc.
    let (disc, body) = payload.split_first().expect("non-empty checked above");
    match *disc {
        0xC3..=0xCB => Ok(EnvelopeForm::Legacy { disc: *disc, body }),
        // Otherwise return New so the handler's AC-4 silent-drop path
        // catches it (a second borsh-decode attempt that fails).
        _ => Ok(EnvelopeForm::New(payload)),
    }
}

/// Build the outbound wire bytes for a quota-router payload.
///
/// Single helper used by every outbound site (broadcast_gossip,
/// broadcast_announce, route/forward, send_forward_response,
/// send_forward_reject, handle_capacity_request, handle_router_withdraw
/// optional). Wraps the bincode-serialized payload body in a
/// `NodeEnvelope` with Ed25519 signature in `Authorization::Signature`,
/// then borsh-encodes the wrapper per RFC-0871 §Wire Format.
///
/// Mission 0870-b closure (no deprecation window): the legacy
/// `[disc: u8][bincode body]` form is dropped. New wire form is
/// borsh-encoded `NodeEnvelope` only.
pub fn wrap_outbound_envelope(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    payload_kind: PayloadKindId,
    payload_body: Vec<u8>,
    ttl_secs: u64,
    now_unix_ms: u64,
) -> Result<Vec<u8>, ProtocolError> {
    let envelope = build_node_envelope(
        identity_key,
        network_id,
        payload_kind,
        payload_body,
        ttl_secs,
        now_unix_ms,
    )?;
    encode_node_envelope(&envelope)
}

/// Wrap an outbound payload in an envelope addressed to an **explicit
/// recipient** (RFC-0876).
///
/// The recipient-aware twin of [`wrap_outbound_envelope`]: the envelope's
/// `to_node_id` slot carries `recipient` as given — including
/// `RecipientRef::Named(did)`, which names the one node whose canonical DID
/// is `did` (RFC-0876 Rule G5.18). The sender's resolution of that name to a
/// node id (RFC-0876 Rule G5.19) is a delivery decision and does not rewrite
/// the slot.
pub fn wrap_outbound_envelope_to(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    recipient: RecipientRef,
    payload_kind: PayloadKindId,
    payload_body: Vec<u8>,
    ttl_secs: u64,
    now_unix_ms: u64,
) -> Result<Vec<u8>, ProtocolError> {
    let envelope = build_node_envelope_to(
        identity_key,
        network_id,
        recipient,
        payload_kind,
        payload_body,
        ttl_secs,
        now_unix_ms,
    )?;
    encode_node_envelope(&envelope)
}

/// Dispatch an inbound `NodeEnvelope` to the matching `QuotaRouterHandler`
/// handler method by `payload_kind` UUID lookup.
///
/// Returns `Err(ProtocolError::AuthorizationFailed)` if the `payload_kind`
/// is unknown (RFC-0871 §Compatibility fail-closed) or if the inner
/// payload body cannot be located.
///
/// **Note:** `dispatch_node_envelope` extracts the inner payload body
/// (`envelope.payload`) and returns it as a `&[u8]` for the caller to
/// deserialize with the existing `bincode::deserialize` infrastructure.
/// The actual handler invocation (`handle_forward_request`, etc.) lives
/// in `QuotaRouterHandler::on_receive_node_envelope` (separate method
/// to keep `envelope_v2` independent of the handler's mutex state).
#[must_use]
pub fn inner_payload_slice(envelope: &NodeEnvelope) -> &[u8] {
    &envelope.payload
}

/// Resolve the `payload_kind` UUID for a given legacy discriminator byte.
///
/// Mission 0870-b mapping (RFC-0870 §NodeEnvelope Adoption table).
/// Returns `None` for unmapped discriminator bytes (e.g. 0xC8/0xC9
/// reserved codes for provider health probes, deferred per RFC-0870).
#[must_use]
pub fn legacy_disc_to_payload_kind(disc: u8) -> Option<PayloadKindId> {
    use octo_protocol::payload_kind::{
        QUOTA_CAPACITY_GOSSIP, QUOTA_CAPACITY_REQUEST, QUOTA_FORWARD_REJECT, QUOTA_FORWARD_REQUEST,
        QUOTA_FORWARD_RESPONSE, QUOTA_ROUTER_ANNOUNCE, QUOTA_ROUTER_WITHDRAW,
    };
    match disc {
        0xC3 => Some(QUOTA_FORWARD_REQUEST),
        0xC4 => Some(QUOTA_FORWARD_RESPONSE),
        0xC5 => Some(QUOTA_FORWARD_REJECT),
        0xC6 => Some(QUOTA_CAPACITY_GOSSIP),
        0xC7 => Some(QUOTA_CAPACITY_REQUEST),
        0xCA => Some(QUOTA_ROUTER_ANNOUNCE),
        0xCB => Some(QUOTA_ROUTER_WITHDRAW),
        _ => None,
    }
}

/// Convenience: extract the inner payload body from a `NodeEnvelope` for
/// legacy-format dispatch (the body is bincode-encoded `RouterAnnouncePayload`
/// / `ForwardRequestPayload` / etc., which the existing `handle_*` methods
/// already deserialize via `bincode::deserialize`).
#[must_use]
pub fn node_envelope_inner_payload(envelope: &NodeEnvelope) -> &[u8] {
    &envelope.payload
}

/// Wrap router-node identity into the broadcast-target RecipientRef
/// (lifts an unused `RouterNodeId` import to keep the module self-contained
/// for future per-target envelope construction).
#[allow(dead_code)]
pub fn broadcast_recipient(_sender: &RouterNodeId) -> RecipientRef {
    RecipientRef::Broadcast
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_identity() -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = i as u8;
        }
        k
    }

    #[test]
    fn node_signature_did_is_deterministic() {
        let k = sample_identity();
        assert_eq!(node_signature_did(&k), node_signature_did(&k));
    }

    #[test]
    fn node_signature_did_carries_the_raw_public_key() {
        let k = sample_identity();
        let did = node_signature_did(&k);
        assert!(
            did.as_str().starts_with("did:octo:z"),
            "expected wire form, got {did:?}"
        );
        // Round-trip: base58-decoding the suffix must yield 32 bytes
        // (the verifying key).
        let suffix = did.as_str().strip_prefix("did:octo:z").unwrap();
        let decoded = bs58::decode(suffix).into_vec().unwrap();
        assert_eq!(decoded.len(), 32);
    }

    #[test]
    fn node_signature_did_is_not_the_canonical_hash_form() {
        // RFC-0872 §Algorithms A2 and A3: the two forms are
        // syntactically identical and semantically different. This helper
        // must produce the signature form — the raw public key — because
        // the verifier recovers the verifying key from these bytes. It used
        // to be named `node_canonical_did`, which was the opposite of true.
        let k = sample_identity();
        let signature_form = node_signature_did(&k);
        let public_key = SigningKey::from_bytes(&k).verifying_key().to_bytes();
        let canonical_form = octo_protocol::node::canonical_did_from_key(&public_key);
        assert_ne!(
            signature_form, canonical_form,
            "the signature form must not be the canonical hash form"
        );
        // And the two are the same length *class*: both payloads are 43-44
        // base58btc characters, so the bytes cannot tell them apart, only
        // the field can (RFC-0872 Rule G1.1). Which of 43 or 44 a given key
        // encodes to depends on its leading zeros, so the two lengths can
        // differ by one.
        let payload_len = |d: &WireDid| d.as_str().strip_prefix("did:octo:z").unwrap().len();
        assert!((43..=44).contains(&payload_len(&signature_form)));
        assert!((43..=44).contains(&payload_len(&canonical_form)));
    }

    #[test]
    fn build_node_envelope_assigns_envelope_id() {
        let k = sample_identity();
        let env = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"hello".to_vec(),
            60,
            1_735_689_600_000,
        )
        .unwrap();
        assert_ne!(env.envelope_id, [0u8; 32]);
        assert_eq!(env.authorization.len(), 1);
        assert!(matches!(
            env.authorization[0],
            Authorization::Signature { .. }
        ));
    }

    #[test]
    fn build_node_envelope_borsh_round_trip() {
        let k = sample_identity();
        let env = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            b"body".to_vec(),
            30,
            1_735_689_600_000,
        )
        .unwrap();
        let bytes = encode_node_envelope(&env).unwrap();
        let back = decode_node_envelope(&bytes).unwrap();
        assert_eq!(back, env);
    }

    #[test]
    fn classify_legacy_forward_request() {
        let payload = [0xC3u8, 0x01, 0x02, 0x03];
        let form = classify_envelope(&payload).unwrap();
        assert_eq!(
            form,
            EnvelopeForm::Legacy {
                disc: 0xC3,
                body: &[0x01, 0x02, 0x03]
            }
        );
    }

    #[test]
    fn classify_legacy_capacity_gossip() {
        let payload = [0xC6u8, 0xab, 0xcd];
        let form = classify_envelope(&payload).unwrap();
        assert_eq!(
            form,
            EnvelopeForm::Legacy {
                disc: 0xC6,
                body: &[0xab, 0xcd]
            }
        );
    }

    #[test]
    fn classify_unknown_first_byte_treats_as_new() {
        // Borsh first byte for a serialized NodeEnvelope is rarely
        // 0xC3..0xCB; the discriminator bytes 0xC3–0xCB are reserved for
        // legacy form. Any other first byte defaults to borsh-decoded.
        let payload = [0x00u8, 0x01, 0x02, 0x03];
        let form = classify_envelope(&payload).unwrap();
        assert_eq!(form, EnvelopeForm::New(&payload[..]));
    }

    #[test]
    fn classify_empty_payload_is_err() {
        let form = classify_envelope(&[]);
        assert!(form.is_err());
    }

    #[test]
    fn legacy_disc_to_payload_kind_all_seven() {
        use octo_protocol::payload_kind::{
            QUOTA_CAPACITY_GOSSIP, QUOTA_CAPACITY_REQUEST, QUOTA_FORWARD_REJECT,
            QUOTA_FORWARD_REQUEST, QUOTA_FORWARD_RESPONSE, QUOTA_ROUTER_ANNOUNCE,
            QUOTA_ROUTER_WITHDRAW,
        };
        assert_eq!(
            legacy_disc_to_payload_kind(0xC3),
            Some(QUOTA_FORWARD_REQUEST)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xC4),
            Some(QUOTA_FORWARD_RESPONSE)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xC5),
            Some(QUOTA_FORWARD_REJECT)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xC6),
            Some(QUOTA_CAPACITY_GOSSIP)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xC7),
            Some(QUOTA_CAPACITY_REQUEST)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xCA),
            Some(QUOTA_ROUTER_ANNOUNCE)
        );
        assert_eq!(
            legacy_disc_to_payload_kind(0xCB),
            Some(QUOTA_ROUTER_WITHDRAW)
        );
        // Unknown discriminators (0xC8/0xC9 reserved, 0xCC folded, 0xCD+ reserved):
        assert_eq!(legacy_disc_to_payload_kind(0xC8), None);
        assert_eq!(legacy_disc_to_payload_kind(0xC9), None);
        assert_eq!(legacy_disc_to_payload_kind(0xCC), None);
        assert_eq!(legacy_disc_to_payload_kind(0x00), None);
    }

    #[test]
    fn envelope_verifies_via_signature_preimage() {
        let k = sample_identity();
        let env = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"hello".to_vec(),
            60,
            1_735_689_600_000,
        )
        .unwrap();
        let sig = match &env.authorization[0] {
            Authorization::Signature { sig, .. } => *sig,
            _ => panic!("expected Signature variant"),
        };
        let signer_did = match &env.authorization[0] {
            Authorization::Signature { signer_did, .. } => signer_did.clone(),
            _ => unreachable!(),
        };
        let preimage = signature_preimage(&env.envelope_id, signer_did.as_str(), &env.payload);
        octo_protocol::authorization::verify_authorization_signature(
            &octo_algo_ed25519::ed25519_algorithm_id(),
            &signer_did,
            &preimage,
            &sig,
        )
        .expect("signature must verify");
    }

    /// `envelope_id` must commit to the envelope's contents and must not
    /// depend on who signed it (RFC-0871 §Adversary Analysis A6).
    ///
    /// This pins a real defect that had been papered over by a comment
    /// asserting the id "is structural-equivalent" across the authorization
    /// transition. It is not: `compute_envelope_id` zeroed only
    /// `envelope_id`, so an envelope whose `authorization` was populated
    /// *after* construction carried an id derived from the empty-authorization
    /// bytes. No verify path recomputed it, so the field silently stopped
    /// being a content digest — and every test that recomputed the id built
    /// its envelope with an empty authorization, which is the one case where
    /// the old definition agrees with the intended one.
    #[test]
    fn envelope_id_commits_to_contents_independently_of_authorization() {
        let k = sample_identity();
        let env = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"hello".to_vec(),
            60,
            1_735_689_600_000,
        )
        .unwrap();

        assert_eq!(
            env.envelope_id,
            octo_protocol::compute_envelope_id(&env),
            "envelope_id must equal the canonical id of the envelope as delivered, \
             even though authorization was populated after construction"
        );
    }

    /// The id must be a function of the *unsigned* content alone: the same
    /// content must carry the same id whether or not a signature is present.
    /// Without this the id cannot serve as a replay or dedup key, because
    /// the same content signed and unsigned would carry different ids.
    ///
    /// Both envelopes go through `NodeEnvelope::build` — i.e. the id is
    /// genuinely recomputed by the constructor in each case. Cloning a built
    /// envelope and mutating a field would leave the stored id untouched and
    /// assert nothing.
    #[test]
    fn envelope_id_is_unchanged_by_adding_a_signature() {
        let k = sample_identity();
        let unsigned = NodeEnvelope::build(
            node_signature_did(&k),
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"hello".to_vec(),
            vec![],
            [0x11; 32],
            1_735_689_600_000,
            octo_protocol::envelope::VERSION_TAG_V2,
        )
        .unwrap();

        let signed = NodeEnvelope::build(
            node_signature_did(&k),
            RecipientRef::Broadcast,
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"hello".to_vec(),
            vec![Authorization::Signature {
                signer_did: unsigned.from_did.clone(),
                sig: Ed25519SignatureBytes([0x5a; 64]),
            }],
            [0x11; 32],
            1_735_689_600_000,
            octo_protocol::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        assert!(
            !signed.authorization.is_empty(),
            "control: the signed build must actually carry an authorization"
        );

        assert_eq!(
            unsigned.envelope_id, signed.envelope_id,
            "a signature must not perturb the envelope id"
        );
    }

    // TV1..TV7 — one round-trip test per RFC-0870 payload kind. Mirrors
    // RFC-0871 §Test Vectors but for the quota-router subset defined in
    // RFC-0870 §NodeEnvelope Adoption.
    fn build_and_verify(payload_kind: PayloadKindId, body: &[u8], test_label: &'static str) {
        let k = sample_identity();
        let env = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            payload_kind,
            body.to_vec(),
            60,
            1_735_689_600_000,
        )
        .unwrap_or_else(|e| panic!("{test_label}: build failed: {e}"));
        assert_eq!(
            env.payload_kind, payload_kind,
            "{test_label}: payload_kind mismatch"
        );
        assert_eq!(env.payload, body, "{test_label}: body mismatch");
        let bytes =
            encode_node_envelope(&env).unwrap_or_else(|e| panic!("{test_label}: encode: {e}"));
        let back =
            decode_node_envelope(&bytes).unwrap_or_else(|e| panic!("{test_label}: decode: {e}"));
        assert_eq!(back, env, "{test_label}: round-trip mismatch");
        assert_eq!(
            back.authorization.len(),
            1,
            "{test_label}: expected 1 authorization"
        );
    }

    #[test]
    fn tv1_router_announce_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            b"{\"node_id\":[1,0,0,0]}",
            "TV1",
        );
    }

    #[test]
    fn tv2_router_withdraw_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
            b"{\"reason\":\"graceful\"}",
            "TV2",
        );
    }

    #[test]
    fn tv3_capacity_gossip_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            b"{\"capacities\":[]}",
            "TV3",
        );
    }

    #[test]
    fn tv4_capacity_request_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_CAPACITY_REQUEST,
            b"{\"sender\":1}",
            "TV4",
        );
    }

    #[test]
    fn tv5_forward_request_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            b"{\"request_id\":[0;32],\"payload\":\"exec\"}",
            "TV5",
        );
    }

    #[test]
    fn tv6_forward_response_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_FORWARD_RESPONSE,
            b"{\"request_id\":[0;32],\"body\":\"ok\"}",
            "TV6",
        );
    }

    #[test]
    fn tv7_forward_reject_round_trip() {
        build_and_verify(
            octo_protocol::payload_kind::QUOTA_FORWARD_REJECT,
            b"{\"request_id\":[0;32],\"reason\":\"no_provider\"}",
            "TV7",
        );
    }

    #[test]
    fn classify_all_seven_legacy_discriminators() {
        // Mission 0870-b AC: every legacy discriminator 0xC3..0xCB the
        // handler currently dispatches on must classify as Legacy form.
        let disc_to_payload = [
            (0xC3u8, "FORWARD_REQUEST"),
            (0xC4, "FORWARD_RESPONSE"),
            (0xC5, "FORWARD_REJECT"),
            (0xC6, "CAPACITY_GOSSIP"),
            (0xC7, "CAPACITY_REQUEST"),
            (0xCA, "ROUTER_ANNOUNCE"),
            (0xCB, "ROUTER_WITHDRAW"),
        ];
        for (disc, label) in disc_to_payload {
            let payload = [disc, 0x01, 0x02];
            let form = classify_envelope(&payload)
                .unwrap_or_else(|e| panic!("disc 0x{disc:02X} ({label}): classify failed: {e}"));
            match form {
                EnvelopeForm::Legacy { disc: d, body } => {
                    assert_eq!(d, disc, "disc 0x{disc:02X} ({label}): wrong disc");
                    assert_eq!(
                        body,
                        &[0x01, 0x02],
                        "disc 0x{disc:02X} ({label}): wrong body"
                    );
                }
                EnvelopeForm::New(_) => panic!("disc 0x{disc:02X} ({label}): should be Legacy"),
            }
        }
    }

    // Mission 0870-b call-site migration: outbound-sites now emit
    // borsh-encoded `NodeEnvelope` (not legacy `[disc: u8][bincode]`).
    // Exercise the wrap helper against each of the 7 RFC-0870 payload
    // kinds with a synthetic payload body.
    #[test]
    fn wrap_outbound_emits_borsh_node_envelope_for_all_7_payload_kinds() {
        let k = sample_identity();
        let network_id = NetworkId([0xab; 32]);
        for (i, kind) in octo_protocol::payload_kind::QUOTA_PAYLOAD_KINDS
            .iter()
            .enumerate()
        {
            let body = format!("payload_body_{i}").into_bytes();
            let wire = wrap_outbound_envelope(&k, &network_id, *kind, body.clone(), 60, 1_000_000)
                .unwrap_or_else(|e| panic!("kind {i}: wrap failed: {e}"));
            // Wire form MUST be borsh-decodable as NodeEnvelope (RFC-0871).
            let env = decode_node_envelope(&wire)
                .unwrap_or_else(|e| panic!("kind {i}: borsh decode failed: {e}"));
            assert_eq!(env.payload_kind, *kind, "kind {i}: payload_kind mismatch");
            assert_eq!(env.payload, body, "kind {i}: body mismatch");
            // RFC-0981 D12: the envelope_id (computed over a CSPRNG nonce)
            // now determines the first byte, so it can land anywhere in
            // 0x00..=0xFF including the legacy range. Classification must
            // therefore still report New because it tries the strict borsh
            // decode before the legacy discriminator heuristic.
            match classify_envelope(&wire) {
                Ok(EnvelopeForm::New(_)) => {}
                other => panic!("kind {i}: a borsh NodeEnvelope must classify New, got {other:?}"),
            }
        }
    }

    /// TV-0981-19 — two gossip emissions in one second with identical state
    /// carry distinct CSPRNG-derived nonces, not `blake3(payload_body)`.
    #[test]
    fn tv_0981_19_two_gossip_emissions_in_one_second_have_distinct_nonces() {
        let k = sample_identity();
        let now = 1_735_689_600_000u64;
        let body = b"{\"capacities\":[]}".to_vec();
        let first = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body.clone(),
            60,
            now,
        )
        .unwrap();
        let second = build_node_envelope(
            &k,
            &NetworkId([0xab; 32]),
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body.clone(),
            60,
            now,
        )
        .unwrap();
        assert_ne!(
            first.nonce, second.nonce,
            "D12: nonce must not be content-derived (identical body+timestamp)"
        );
        let payload_hash = blake3::hash(&body);
        let mut old_nonce = [0u8; 32];
        old_nonce.copy_from_slice(payload_hash.as_bytes());
        assert_ne!(
            first.nonce, old_nonce,
            "D12: nonce must not equal the old blake3(payload_body) derivation"
        );
    }
}
