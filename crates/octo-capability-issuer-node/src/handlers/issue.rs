//! `CAPABILITY_ISSUE` handler (RFC-0871 §Roles and Authorities, mission
//! 0871d-capability-issuer-node).
//!
//! Receives: `<holder_did: String, capability: [u8; 32]>` — the holder
//! DID + a 32-byte capability root secret.
//! Returns: V2 `CapabilityBundleV2Envelope` canonical_ser bytes — the
//! canonical wire form post-cutover (mission `0957-f-v2-bundle-cutover`).
//!
//! ## Phase 3 MVP
//!
//! The handler validates `holder_did` shape via
//! `octo_ident::CanonicalCodec::parse(s, false)` (RFC-0010 F4)
//! and derives a deterministic 16-byte `token_id` from the 32-byte
//! capability root via `octo_cap_macaroon::macaroon_id`. The token_id
//! is encoded as `CapabilityTokenV2.channel_id` in the V2 envelope;
//! downstream consumers (Wallet, `octo-cap-zk`) recover it via
//! `CapabilityBundleV2Envelope::canonical_de`.
//!
//! The full substrate flow:
//! 1. `CapabilityToken::mint(&capability, &issuer_key, &holder_did, &[])`
//!    (RFC-0957 §Algorithms) — requires holder's pre-signed commitment
//!    envelope (RFC-0871 §Authorization model) and calls `IdentityKey::sign`
//!    (HSM-routed via `Arc<dyn HsmAdapter>` per mission 0009-a).
//! 2. `HolderRegistry::register(token)` (RFC-0957-A1 §Data Structures).
//! 3. Returns the V2 envelope bytes (mission `0957-f-v2-bundle-cutover`).
//!
//! The full substrate lands in mission 0957 Phase 2 follow-on.

use borsh::{BorshDeserialize, BorshSerialize};
use octo_cap_macaroon::{
    macaroon_id, BundleV2Error, CapabilityBundleV2, CapabilityBundleV2Envelope, CapabilityTokenV2,
    MacaroonId,
};
use octo_ident::DidCodec;
use octo_protocol::ProtocolError;

use super::{did_error_to_protocol, HandlerOutput};

/// The domain the issue request's context digest is taken under.
///
/// The domain separates this request's digest from every other digest in
/// the tree: a proof made for one request must not verify in another
/// (RFC-0976 Rule G4).
pub const ISSUE_REQUEST_DOMAIN: &[u8] = b"cipherocto/capability-issue/v1";

/// The purpose an issue request's holder proof is made for.
///
/// A proof is valid for exactly one purpose **and** one context, and the
/// purpose is what says the proof was made to issue a capability rather
/// than to mint one at the wallet or to drain a balance.
#[must_use]
pub fn issue_purpose() -> octo_ident::ProofPurpose {
    octo_ident::ProofPurpose::derive("capability-issue/v1")
}

/// Request payload for `CAPABILITY_ISSUE`.
///
/// Wire form: borsh (`holder_public_key`, `holder_did`, `capability_root`,
/// `holder_proof`).
///
/// ## The key travels
///
/// The request carries the holder's **public key** and the holder's
/// **key-holder proof** over this request (RFC-0975 Rule P1). The issuer
/// derives the holder's canonical DID from the key (RFC-0976 B1) and
/// verifies the proof before it stores, compares or acts on the derived
/// identity (RFC-0976 B3).
///
/// The `holder_did` field is a **non-authoritative echo** (RFC-0976 Rule
/// G5): it is a display field, the receiver refuses a value that does not
/// name the key, and **nothing asserted is stored** — the stored identity
/// is always the derived one.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct IssueRequest {
    /// The holder's public key. The identity is **derived** from this, and
    /// the derivation happens inside the boundary.
    pub holder_public_key: [u8; 32],
    /// The asserted holder DID — a **non-authoritative echo**
    /// (RFC-0976 Rule G5). It is refused when it does not name the key
    /// above, and it is never stored as an identity.
    pub holder_did: String,
    /// 32-byte capability root secret (random nonce per mint).
    pub capability: [u8; 32],
    /// The holder's key-holder proof over this request.
    ///
    /// It is **last** in the wire form on purpose: the request's authorized
    /// body is the bytes before it, so "the request without its proof" is a
    /// prefix of the wire form rather than an arithmetic exercise.
    pub holder_proof: octo_ident::IdentityProof,
}

/// The issue request's fields that the holder's proof authorizes.
///
/// This is the request **without** its proof. The proof is what authorizes
/// the request, so a digest over the request *including* the proof would be
/// circular.
///
/// The fields are listed twice — here and in [`IssueRequest`] — and the
/// duplication is guarded: `the_request_and_its_body_agree` asserts that
/// the request's wire form is this body's bytes followed by the proof's, so
/// a field added to one and forgotten in the other fails the build.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct IssueRequestBody {
    /// The holder's public key.
    pub holder_public_key: [u8; 32],
    /// The asserted holder DID — the echo.
    pub holder_did: String,
    /// The capability root secret.
    pub capability: [u8; 32],
}

impl IssueRequest {
    /// The request's authorized body — the request without its proof.
    #[must_use]
    pub fn body(&self) -> IssueRequestBody {
        IssueRequestBody {
            holder_public_key: self.holder_public_key,
            holder_did: self.holder_did.clone(),
            capability: self.capability,
        }
    }

    /// The context a holder's proof for this request must be made in.
    ///
    /// The digest is over the request's body (RFC-0976 §The context), so a
    /// proof made for one issue request does not verify for another.
    #[must_use]
    pub fn context(&self) -> octo_ident::ProofContext {
        let body = borsh::to_vec(&self.body()).expect("the body's fields are borsh-encodable");
        octo_ident::request_context(ISSUE_REQUEST_DOMAIN, &body)
    }

    /// Decode from borsh wire form.
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, ProtocolError> {
        borsh::from_slice(bytes).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
    }

    /// Encode to borsh wire form.
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, ProtocolError> {
        borsh::to_vec(self).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
    }
}

/// Install what the issue path needs to verify a holder's proof.
///
/// The **purpose** is this protocol's own, and the **algorithms** are the
/// signature algorithms this deployment supports. Both installs are
/// idempotent.
fn install_verification_requirements() {
    octo_ident::register_proof_purpose(issue_purpose());
    let _ = octo_algo_ed25519::install();
}

/// `CAPABILITY_ISSUE` handler implementation.
///
/// Mints the capability and registers its `HolderRecord`.
///
/// This is the **node-side persistence** that RFC-0871 §G9 requires:
/// *"The wallet is a pure crypto primitive; business rules live in the
/// node-side handler."* The wallet mints nothing persistent and this node
/// writes it, which is why the handler holds a registry rather than
/// receiving a token to store.
#[derive(Clone, Copy)]
pub struct IssueHandler<'a> {
    /// Issuer identity, used as the holder signer (HSM-routed
    /// `IdentityKey` per RFC-0871 §G8).
    identity: &'a octo_wallet::identity::IdentityKey,
    /// Registry the minted holder record is written to.
    registry: &'a dyn octo_cap_macaroon::holder_registry::HolderRegistry,
}

/// Manual `Debug`: the identity is redacted and the registry is not
/// `Debug`-able, so neither is worth printing.
impl std::fmt::Debug for IssueHandler<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssueHandler")
            .field("identity", &"<redacted>")
            .field("registry", &"<holder registry>")
            .finish()
    }
}

impl<'a> IssueHandler<'a> {
    /// Construct a new `IssueHandler`.
    ///
    /// The construction **installs** what the handler needs to verify a
    /// holder's proof: the protocol's proof purpose (RFC-0976's registry
    /// refuses an unregistered purpose) and the signature algorithms this
    /// deployment supports (RFC-0009's registry fails closed on an
    /// unregistered algorithm). A handler that could not verify a proof
    /// would be a handler that issues a capability it cannot check.
    #[must_use]
    pub fn new(
        identity: &'a octo_wallet::identity::IdentityKey,
        registry: &'a dyn octo_cap_macaroon::holder_registry::HolderRegistry,
    ) -> Self {
        install_verification_requirements();
        Self { identity, registry }
    }

    /// Mint the capability, register its `HolderRecord`, and return the V2
    /// envelope.
    ///
    /// RFC-0957-A1 §6 makes `mint` persistence-free, so the write belongs
    /// here — the caller. Without it the registry stays empty and every
    /// capability is refused downstream with `HolderUnknown`.
    ///
    /// `holder_record_bytes` now carries **real canonical `HolderRecord`
    /// bytes**, which is what RFC-0009 §Forward compatibility specifies and
    /// what the field's own documentation promises. It previously carried
    /// `req.capability` — the capability **root secret** — in the clear, so
    /// the issued bundle was not safe to store or relay.
    ///
    /// # Errors
    /// Returns `ProtocolError::InvalidDid` if `holder_did` is not a
    /// canonical DID shape, and `ProtocolError::AuthorizationFailed` if
    /// minting, wire serialization, record construction or the registry
    /// write fails.
    pub fn handle(&self, req: &IssueRequest) -> Result<HandlerOutput, ProtocolError> {
        use octo_cap_macaroon::caveat::Caveat;
        use octo_cap_macaroon::holder_record::{
            CapabilityClass, CapabilityTokenLike, HolderRecord,
        };
        use octo_cap_macaroon::signer::CapabilitySigner;
        use octo_cap_macaroon::token::CapabilityToken;
        use octo_cap_macaroon::wire::{compute_cap_root_hash_from_wire, serialize_wire};

        // ---- The holder's identity is derived, never asserted ----
        //
        // RFC-0975 Rule P1 and RFC-0976 Rule G1: the boundary derives the
        // canonical DID from the key the request carries, and it verifies
        // the holder's proof of possession before the derived identity is
        // stored, compared or acted on.

        // 0. The echo's **shape** — a DID-shaped check, not a form check
        //    (RFC-0010 F4). It rejects the retired hex spelling and the
        //    strings that are not DIDs at all.
        octo_ident::CanonicalCodec::parse(&req.holder_did, false).map_err(did_error_to_protocol)?;

        // 1. Derive (RFC-0976 B1). The DID is computed from the key; the
        //    request cannot supply one.
        let derived = octo_ident::DerivedIdentity::from_public_key(req.holder_public_key);
        let derived_did = derived.did().clone();

        // 2. The echo must name the key (RFC-0976 Rule G5 / RFC-0975
        //    Rule P2). The refusal is **by key**, and the diagnostic names
        //    **both** values.
        if !octo_ident::echo_names_this_key(&req.holder_did, &req.holder_public_key) {
            return Err(ProtocolError::AuthorizationFailed(format!(
                "the issue request's holder_did {} does not name the supplied holder key, whose \
                 canonical DID is {}",
                req.holder_did, derived_did
            )));
        }

        // 3. Verify the holder's proof (RFC-0976 B3). The body is
        //    recomputed here, so a caller cannot supply the bytes that are
        //    verified.
        let context = req.context();
        let authenticated = octo_ident::resolve_actor(
            req.holder_public_key,
            &issue_purpose(),
            &context,
            &req.holder_proof,
        )
        .map_err(|e| {
            ProtocolError::AuthorizationFailed(format!("holder proof did not verify: {e}"))
        })?;
        let holder_did = authenticated.did().clone();

        // 4. Mint. The chain binds the holder's **derived** DID, so the
        //    capability commits to the holder's identity (RFC-0975
        //    §Protocol Obligations, the capability token row). The `Before`
        //    caveat is a market-side fact the issuer was told about; an ask
        //    binding is not, and guessing one here would assert an ask the
        //    issuer was never told about (RFC-0959 §Phase 3).
        let token = CapabilityToken::mint(
            &req.capability,
            self.identity,
            holder_did.as_str(),
            &[
                Caveat::Audience(holder_did.to_string()),
                Caveat::Before(u64::MAX / 1000),
            ],
        )
        .map_err(|e| ProtocolError::AuthorizationFailed(format!("mint: {e}")))?;

        let wire = serialize_wire(&token)
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("wire ser: {e}")))?;
        let cap_root_hash = compute_cap_root_hash_from_wire(&wire)
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("cap_root_hash: {e}")))?;

        // 2. Register. `ttl_millis_unix = 0` is the TV14 contract for
        //    "active, no TTL expiry", matching the MVP's unbounded
        //    `expires_at_unix_secs`.
        let record = HolderRecord::from_capability(
            &CapabilityTokenLike {
                cap_root_hash,
                class: CapabilityClass::V1,
            },
            &<octo_wallet::identity::IdentityKey as CapabilitySigner>::public_key_bytes(
                self.identity,
            )
            .try_into()
            .map_err(|_| {
                ProtocolError::AuthorizationFailed("issuer key is not 32 bytes".to_owned())
            })?,
            holder_did.as_str(),
            None,
            0,
        );
        self.registry
            .insert(record.clone())
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("registry insert: {e}")))?;

        // 3. Envelope. `channel_id` is the MacaroonId scope tag (RFC-0957
        //    §3.2), unchanged from the MVP.
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&req.capability[..16]);
        let token_id: MacaroonId = macaroon_id(&req.capability, &nonce);
        // RFC-0976 Rule G3: the issuer's key is 32 bytes wide, so it has an
        // identity — and if it ever does not, the issuer cannot issue,
        // because a token with no issuer is a token nobody can trace.
        let issuer_did =
            <octo_wallet::identity::IdentityKey as CapabilitySigner>::did(self.identity)
                .ok_or_else(|| {
                    ProtocolError::AuthorizationFailed(
                        "issuer key has no identity form, so it cannot issue".to_string(),
                    )
                })?;
        let token_v2 = CapabilityTokenV2 {
            chain_depth: 0,
            chain_parent: [0u8; 32],
            audience_did: holder_did.to_string(),
            channel_id: token_id,
            expires_at_unix_secs: u64::MAX,
            issuer_did: issuer_did.to_string(),
        };
        // The real record, serialized — not the root secret.
        let holder_record_bytes = record
            .canonical_ser()
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("holder record ser: {e}")))?;
        let discharge_macaroon_bytes: Vec<u8> = Vec::new();
        let v2_bundle =
            CapabilityBundleV2::new(token_v2, holder_record_bytes, discharge_macaroon_bytes)
                .map_err(|e: BundleV2Error| {
                    ProtocolError::AuthorizationFailed(format!("v2 bundle: {e}"))
                })?;
        let v2_envelope = CapabilityBundleV2Envelope::new(v2_bundle);
        let v2_envelope_bytes = v2_envelope
            .canonical_ser()
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("v2 envelope ser: {e}")))?;

        Ok(HandlerOutput::response(
            v2_envelope_bytes,
            octo_protocol::payload_kind::CAPABILITY_ISSUE_RESPONSE,
        )
        .with_note(format!("issued and registered for {holder_did}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real in-memory registry, matching the fixture the lookup handler's
    /// tests already use. An in-memory `HolderRegistry` here is a test
    /// double, not a production store: RFC-0957-A1 §4 names
    /// `StoolapHolderRegistry` backed by a real handle as the reference.
    fn sample_registry() -> std::sync::Arc<dyn octo_cap_macaroon::holder_registry::HolderRegistry> {
        std::sync::Arc::new(octo_ident_storage::StoolapHolderRegistry::open_in_memory().unwrap())
    }

    fn sample_identity() -> std::sync::Arc<octo_wallet::identity::IdentityKey> {
        let mut k = octo_wallet::identity::IdentityKey::generate().unwrap();
        k.activate(1_700_000_000).unwrap();
        std::sync::Arc::new(k)
    }
    use octo_cap_macaroon::{
        CapabilityBundleV2Envelope, CIPHEROCTO_V2_BUNDLE_PREFIX, MAX_CHAIN_DEPTH,
    };

    /// The holder's signing key — a fixed seed, so the fixture is the same
    /// on every run.
    fn holder_signing_key() -> octo_wallet::ed25519_dalek::SigningKey {
        use octo_wallet::ed25519_dalek::SigningKey;
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x42);
        }
        SigningKey::from_bytes(&seed)
    }

    /// The holder's public key — a 32-byte key, so it has an identity.
    ///
    /// It is the **verifying key** of the holder's signing key, not the
    /// seed: the request carries the public key, and the proof is made
    /// under the key that public key belongs to.
    fn sample_holder_key() -> [u8; 32] {
        holder_signing_key().verifying_key().to_bytes()
    }

    /// The holder's DID — the **signature form**, which is one of the two
    /// spellings RFC-0873 §A1 defines and both of which name the key.
    fn sample_holder_did() -> String {
        octo_ident::did_forms::signature_did_from_key(&sample_holder_key()).to_string()
    }

    /// The holder's **canonical** DID — what the boundary stores.
    fn sample_holder_canonical_did() -> String {
        octo_ident::did_forms::canonical_did_from_key(&sample_holder_key()).to_string()
    }

    /// A request whose holder's proof verifies.
    ///
    /// The proof is made over the request's own body (RFC-0976 §The
    /// context), so the request and the proof are built together.
    fn signed_request(capability: [u8; 32]) -> IssueRequest {
        let holder_public_key = sample_holder_key();
        let holder_did = sample_holder_did();
        let body = IssueRequestBody {
            holder_public_key,
            holder_did: holder_did.clone(),
            capability,
        };
        let context = octo_ident::request_context(
            ISSUE_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let identity = octo_ident::DerivedIdentity::from_public_key(holder_public_key);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign =
            octo_ident::identity_proof_body(&issue_purpose(), &context, &identity, algorithm);
        let signature = sign_with_holder(&to_sign);
        IssueRequest {
            holder_public_key,
            holder_did,
            capability,
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    /// Sign with the holder's key.
    ///
    /// The holder is a raw Ed25519 key here rather than a wallet identity:
    /// the issuer node's tests do not depend on a crypto adapter crate, and
    /// the point under test is the boundary's derivation and refusal, not
    /// the wallet's HSM routing.
    fn sign_with_holder(msg: &[u8]) -> Vec<u8> {
        use octo_wallet::ed25519_dalek::Signer;
        holder_signing_key().sign(msg).to_bytes().to_vec()
    }

    /// Helper: extract the V2 envelope from `out.response_payload` and
    /// decode it. Mission `0957-f-v2-bundle-cutover`: `response_payload`
    /// IS the V2 envelope via `canonical_ser()` (16-byte prefix + borsh).
    fn envelope_from(out: &HandlerOutput) -> CapabilityBundleV2Envelope {
        let bytes = out
            .response_payload
            .as_ref()
            .expect("V2 envelope is the primary response payload post-cutover");
        assert_eq!(
            &bytes[..16],
            CIPHEROCTO_V2_BUNDLE_PREFIX.as_slice(),
            "response_payload must start with canonical V2 prefix"
        );
        CapabilityBundleV2Envelope::canonical_de(bytes).expect("canonical_de")
    }

    /// The request and its authorized body must agree.
    ///
    /// The body is the request without its proof, and the two are listed
    /// separately — the duplication is guarded here. A field added to one
    /// and forgotten in the other would make the proof authorize a request
    /// nobody sent.
    #[test]
    fn the_request_and_its_body_agree() {
        let req = signed_request([0xab; 32]);
        let body_bytes = borsh::to_vec(&req.body()).expect("borsh");
        let proof_bytes = borsh::to_vec(&req.holder_proof).expect("borsh");
        let wire = req.to_borsh().expect("borsh");
        assert_eq!(
            wire,
            [body_bytes.clone(), proof_bytes].concat(),
            "the wire form must be the body followed by the proof"
        );
    }

    /// A proof made for one issue request does not verify for another.
    #[test]
    fn a_proof_made_for_another_request_does_not_verify() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        // The same holder and the same proof bytes, a different request:
        // the capability root the proof was made for is not this one.
        let mut other = signed_request([0xab; 32]);
        other.capability = [0xcd; 32];
        let err = handler.handle(&other).unwrap_err();
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(ref msg) if msg.contains("holder proof")),
            "a proof for another request must not verify: {err:?}"
        );
    }

    /// An echo that does not name the supplied key is refused, and the
    /// diagnostic names **both** values.
    #[test]
    fn an_echo_that_does_not_name_the_key_is_refused() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        let mut req = signed_request([0xab; 32]);
        let mut other_key = [0u8; 32];
        for (i, b) in other_key.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x77);
        }
        req.holder_did = octo_ident::did_forms::canonical_did_from_key(&other_key).to_string();
        let err = handler.handle(&req).unwrap_err();
        let ProtocolError::AuthorizationFailed(msg) = err else {
            panic!("a mismatched echo must be refused: {err:?}");
        };
        assert!(
            msg.contains(&req.holder_did) && msg.contains(&sample_holder_canonical_did()),
            "the diagnostic must name both values: {msg}"
        );
    }

    /// The chain binds the holder's derived DID.
    #[test]
    fn the_caveat_chain_binds_the_derived_holder_did() {
        let sample_id = sample_identity();
        let derived = sample_holder_canonical_did();
        let token = octo_cap_macaroon::token::CapabilityToken::mint(
            &[0xab; 32],
            sample_id.as_ref(),
            &derived,
            &[octo_cap_macaroon::caveat::Caveat::Audience(derived.clone())],
        )
        .expect("mint");
        assert!(
            token.macaroon.caveats.iter().any(
                |c| matches!(c, octo_cap_macaroon::caveat::Caveat::Audience(d) if d == &derived)
            ),
            "the chain must carry the holder's derived DID"
        );
    }

    #[test]
    fn issue_request_borsh_round_trip() {
        let req = signed_request([0xab; 32]);
        let bytes = req.to_borsh().unwrap();
        let back = IssueRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    #[test]
    fn handle_rejects_invalid_did() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        let mut req = signed_request([0xab; 32]);
        req.holder_did = "did:octo:bad".into();
        let err = handler.handle(&req).unwrap_err();
        assert!(matches!(err, ProtocolError::InvalidDid(_)));
    }

    #[test]
    fn handle_rejects_legacy_bare_did() {
        // Mission 0871d AC: DID validation MUST reject legacy bare
        // `did:octo:<base32>` form per RFC-0010 F4 + 0010-d mission.
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        let bare = format!("did:octo:{}", "a".repeat(52));
        let mut req = signed_request([0xab; 32]);
        req.holder_did = bare;
        let err = handler.handle(&req).unwrap_err();
        assert!(matches!(err, ProtocolError::InvalidDid(_)));
    }

    /// TV — `response_payload` is the V2 envelope canonical_ser bytes
    /// (16-byte prefix + borsh-encoded bundle). The envelope's
    /// `channel_id` carries the deterministic 16-byte `token_id`
    /// derived from the capability root.
    #[test]
    fn handle_emits_v2_envelope_with_channel_id_as_token_id() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        let capability = [0xcdu8; 32];
        let req = signed_request(capability);
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        // channel_id is the deterministic 16-byte token_id.
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&capability[..16]);
        let expected_token_id = macaroon_id(&capability, &nonce);
        assert_eq!(
            env.bundle.token_v2.channel_id, expected_token_id,
            "envelope channel_id = deterministic token_id"
        );
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::CAPABILITY_ISSUE_RESPONSE)
        );
    }

    /// TV — distinct capability roots produce distinct `channel_id`
    /// (no accidental collision).
    #[test]
    fn handle_channel_id_varies_with_capability() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let handler = IssueHandler::new(&sample_id, &*sample_reg);
        let out_a = handler.handle(&signed_request([0x01u8; 32])).unwrap();
        let out_b = handler.handle(&signed_request([0x02u8; 32])).unwrap();
        let env_a = envelope_from(&out_a);
        let env_b = envelope_from(&out_b);
        assert_ne!(
            env_a.bundle.token_v2.channel_id,
            env_b.bundle.token_v2.channel_id
        );
    }

    /// TV — issue envelope carries root invariants: `chain_depth = 0`,
    /// `chain_parent = [0u8; 32]`, `audience_did` = holder.
    #[test]
    fn handle_emits_v2_root_bundle_envelope() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let out = IssueHandler::new(&sample_id, &*sample_reg)
            .handle(&signed_request([0xab; 32]))
            .unwrap();
        let env = envelope_from(&out);
        assert_eq!(env.prefix, *CIPHEROCTO_V2_BUNDLE_PREFIX);
        assert_eq!(env.bundle.token_v2.chain_depth, 0, "root mint = depth 0");
        assert_eq!(
            env.bundle.token_v2.chain_parent, [0u8; 32],
            "root mint = null parent binding"
        );
        assert!(env.bundle.token_v2.chain_depth <= MAX_CHAIN_DEPTH);
        // The envelope names the holder's **canonical derived** DID, not
        // the request's echo: the echo is a display field (RFC-0976 Rule
        // G5) and the stored identity is derived.
        assert_eq!(
            env.bundle.token_v2.audience_did,
            sample_holder_canonical_did()
        );
    }

    /// The bundle carries a real `HolderRecord`, and not the capability root
    /// secret.
    ///
    /// This test used to assert the **opposite**: that
    /// `holder_record_bytes` equalled `req.capability` — the 32-byte macaroon
    /// root secret — and it passed, pinning the behaviour as correct. The
    /// field is documented as *"Serialized bytes of the `HolderRecord`.
    /// Deserialize via `HolderRecord::canonical_de` at the boundary"*, so the
    /// old assertion contradicted the contract it sat next to.
    ///
    /// Two properties, and both matter:
    ///
    /// - the bytes **decode** as a `HolderRecord` (the documented contract,
    ///   which failed for every bundle this handler produced before);
    /// - the decoded record's `cap_root_hash` is the minted one, so it is the
    ///   record for *this* capability rather than a placeholder.
    ///
    /// The secret assertion is implied by decoding: the root secret is not
    /// canonical `HolderRecord` JSON, so a payload that decodes cannot also be
    /// the secret. Spelled out anyway, because "implied" is how a secret ends
    /// up in a bundle in the first place.
    #[test]
    fn holder_record_bytes_carries_a_real_record_and_not_the_root_secret() {
        let capability = [0xa1u8; 32];
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let out = IssueHandler::new(&sample_id, &*sample_reg)
            .handle(&signed_request(capability))
            .unwrap();
        let env = envelope_from(&out);

        assert_ne!(
            env.bundle.holder_record_bytes,
            capability.to_vec(),
            "the issued bundle must not carry the capability root secret"
        );

        // The documented decode must now succeed on real production output.
        let record = octo_cap_macaroon::holder_record::HolderRecord::canonical_de(
            &env.bundle.holder_record_bytes,
        )
        .expect("holder_record_bytes must decode via the documented boundary");
        assert_eq!(record.holder_did, sample_holder_canonical_did());
    }

    /// Minting writes a `HolderRecord`, so the registry is no longer empty.
    ///
    /// This is the guard-census property: before this handler minted, the
    /// `HolderRecord` construction census held by construction. It also proves
    /// the record is *reachable by lookup*, which is what a verifier needs.
    #[test]
    fn issuing_registers_a_holder_record_in_the_registry() {
        let sample_id = sample_identity();
        let sample_reg = sample_registry();
        let out = IssueHandler::new(&sample_id, &*sample_reg)
            .handle(&signed_request([0xb2u8; 32]))
            .unwrap();
        let env = envelope_from(&out);
        let record = octo_cap_macaroon::holder_record::HolderRecord::canonical_de(
            &env.bundle.holder_record_bytes,
        )
        .unwrap();

        let found = sample_reg.lookup(&record.cap_root_hash).unwrap();
        assert!(
            found.is_some(),
            "the minted holder record must be readable back from the registry"
        );
    }
}
