//! Signing primitives (RFC-0871 §Algorithms).
//!
//!
// `envelope_id = BLAKE3-256(canonical_ser(envelope_without_id))`. Signature
//! preimage: `blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE",
//! envelope_id || from_did_wire || payload).as_bytes()` (32 bytes,
//! domain-separated).

use crate::envelope::NodeEnvelope;

/// Domain-separated context for `envelope_id` derivation.
///
/// Per RFC-0871 §Algorithms: `envelope_id = BLAKE3-256(canonical_ser(envelope_without_id))`.
/// The envelope_id is computed over the borsh serialization of the envelope
/// with `envelope_id` zeroed out — this is the canonical idempotent
/// derivation.
pub const DOMAIN_ENVELOPE_ID: &str = "OCTO_NODEENVELOPE_V1_ID";

/// Domain-separated context for signature preimage derivation.
///
/// Per RFC-0871 §Algorithms: `preimage = blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE",
/// envelope_id || from_did_wire || payload).as_bytes()` (32 bytes).
pub const DOMAIN_SIGNATURE: &str = "OCTO_NODEENVELOPE_V1_SIGNATURE";

/// Compute `envelope_id = BLAKE3-256(canonical_ser(envelope_without_id))`.
///
/// Implementation: serialize the envelope with `envelope_id` zeroed and
/// `authorization` cleared — this is the canonical idempotent derivation.
///
/// **Both `envelope_id` and `authorization` are excluded**, per RFC-0871
/// §Adversary Analysis A6. The id commits to the envelope's *unsigned*
/// content; the signature is computed over that id. Excluding only the id
/// would make the derivation depend on whether authorization had been
/// populated yet, which breaks it in both directions: an envelope signed
/// after construction would carry an id derived from the pre-signature
/// bytes, and the same content signed and unsigned would carry different
/// ids — so the id could not serve as a replay or dedup key.
///
/// For an envelope with no authorization the two definitions agree, which is
/// why an empty-authorization caller sees no change. It is the *populated*
/// case that distinguishes them.
#[must_use]
pub fn compute_envelope_id(envelope: &NodeEnvelope) -> [u8; 32] {
    let mut env_without_id = envelope.clone();
    env_without_id.envelope_id = [0u8; 32];
    env_without_id.authorization = Vec::new();
    let bytes =
        borsh::to_vec(&env_without_id).expect("NodeEnvelope borsh serialization is infallible");
    *blake3::hash(&bytes).as_bytes()
}

/// Domain-separated context for the response-nonce derivation.
///
/// Per RFC-0872 §Algorithms A5:
/// `response_nonce = blake3::derive_key("OCTO_NODEENVELOPE_V1_RESPONSE_NONCE",
/// responder_node_id || request_envelope_id || response_payload_kind ||
/// response_payload)`.
pub const DOMAIN_RESPONSE_NONCE: &str = "OCTO_NODEENVELOPE_V1_RESPONSE_NONCE";

/// Compute the response nonce (RFC-0872 §Algorithms A5, Rule G5.2).
///
/// The nonce is content-bound on purpose. A nonce derived from the request
/// alone would be identical for two *different* answers to the same request,
/// and the receiver keys its nonce-reuse check on `(from_did, nonce)` — so
/// the second answer would be rejected as a nonce reuse. Binding the nonce
/// to the response body and payload kind makes it unique per distinct
/// answer, which is what a nonce is for.
///
/// The inputs are concatenated without separators, in this order:
/// responder node id (32 bytes), request envelope id (32 bytes), response
/// payload kind (16 bytes), response payload (variable). The first three
/// are fixed-width and the last is the final input, so the concatenation is
/// unambiguous.
#[must_use]
pub fn response_nonce(
    responder_node_id: &[u8; 32],
    request_envelope_id: &[u8; 32],
    response_payload_kind: &crate::payload_kind::PayloadKindId,
    response_payload: &[u8],
) -> [u8; 32] {
    let mut input =
        Vec::with_capacity(32 + 32 + 16 + response_payload.len());
    input.extend_from_slice(responder_node_id);
    input.extend_from_slice(request_envelope_id);
    input.extend_from_slice(response_payload_kind.as_bytes());
    input.extend_from_slice(response_payload);
    blake3::derive_key(DOMAIN_RESPONSE_NONCE, &input)
}

/// Compute the signature preimage: 32-byte domain-separated digest over
/// `envelope_id || from_did_wire || payload`.
///
/// Per RFC-0871 §Algorithms step 3. Output is `blake3::derive_key(ctx, input)`
/// per RFC-0853 §Domain Separation.
#[must_use]
pub fn signature_preimage(envelope_id: &[u8; 32], from_did_wire: &str, payload: &[u8]) -> [u8; 32] {
    let mut input = Vec::with_capacity(32 + from_did_wire.len() + payload.len());
    input.extend_from_slice(envelope_id);
    input.extend_from_slice(from_did_wire.as_bytes());
    input.extend_from_slice(payload);
    blake3::derive_key(DOMAIN_SIGNATURE, &input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload_kind::IDENTITY_RESOLVE;
    use crate::recipient::RecipientRef;
    use octo_ident::CanonicalCodec;
    use octo_ident::DidCodec;
    use octo_ident::WireDid;

    fn sample_did(seed: u8) -> WireDid {
        let mut pk = [0u8; 32];
        for (i, byte) in pk.iter_mut().enumerate() {
            *byte = seed.wrapping_add(i as u8);
        }
        let raw = CanonicalCodec::mint(&pk);
        CanonicalCodec::raw_to_wire(&raw).unwrap()
    }

    #[test]
    fn envelope_id_is_deterministic() {
        let did = sample_did(7);
        let env_a = NodeEnvelope::build(
            did.clone(),
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            vec![0x01, 0x02, 0x03],
            vec![],
            [0xff; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let env_b = NodeEnvelope::build(
            did,
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            vec![0x01, 0x02, 0x03],
            vec![],
            [0xff; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        assert_eq!(env_a.envelope_id, env_b.envelope_id);
    }

    #[test]
    fn envelope_id_changes_with_payload() {
        let did = sample_did(7);
        let env_a = NodeEnvelope::build(
            did.clone(),
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            vec![0x01],
            vec![],
            [0; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let env_b = NodeEnvelope::build(
            did,
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            vec![0x02],
            vec![],
            [0; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        assert_ne!(env_a.envelope_id, env_b.envelope_id);
    }

    #[test]
    fn signature_preimage_is_32_bytes() {
        let preimage = signature_preimage(&[0xab; 32], "did:octo:zTest", b"abc");
        assert_eq!(preimage.len(), 32);
    }

    #[test]
    fn signature_preimage_is_deterministic() {
        let a = signature_preimage(&[0xab; 32], "did:octo:zTest", b"abc");
        let b = signature_preimage(&[0xab; 32], "did:octo:zTest", b"abc");
        assert_eq!(a, b);
    }

    #[test]
    fn response_nonce_is_deterministic() {
        let a = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"body");
        let b = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"body");
        assert_eq!(a, b);
    }

    #[test]
    fn response_nonce_is_bound_to_the_response_body() {
        let a = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"body");
        let b = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"other");
        assert_ne!(a, b, "two different answers must not share a nonce");
    }

    #[test]
    fn response_nonce_is_bound_to_the_request() {
        let a = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"body");
        let b = response_nonce(&[1u8; 32], &[3u8; 32], &IDENTITY_RESOLVE, b"body");
        assert_ne!(a, b);
    }

    #[test]
    fn response_nonce_is_bound_to_the_payload_kind() {
        let a = response_nonce(&[1u8; 32], &[2u8; 32], &IDENTITY_RESOLVE, b"body");
        let b = response_nonce(
            &[1u8; 32],
            &[2u8; 32],
            &crate::payload_kind::WALLET_SIGN_ED25519,
            b"body",
        );
        assert_ne!(a, b);
    }

    #[test]
    fn signature_preimage_changes_with_input() {
        let a = signature_preimage(&[0xab; 32], "did:octo:zTest", b"abc");
        let b = signature_preimage(&[0xab; 32], "did:octo:zTest", b"abd");
        assert_ne!(a, b);
    }
}
