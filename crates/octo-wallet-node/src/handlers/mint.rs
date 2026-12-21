//! `WALLET_MINT_CAPABILITY` handler (RFC-0871 §Wallet Node Lifecycle).
//!
//! Receives: `<holder_did: String, capability: [u8; 32]>`.
//! Returns: `<minted_token: wire form (3 base64url-no-pad segments)>`.
//!
//! Phase 2 (mission 0957-phase2a): emits the real macaroon wire form
//! via `octo_cap_macaroon::wire::serialize_wire` (replaces the
//! Phase 1 MVP `CIPHEROCTO_MINT_V1:<holder_did>` placeholder).
//! The minted `CapabilityToken` is routed through the migrated
//! substrate (`octo_cap_macaroon::CapabilityToken` via the
//! `octo_wallet::capability` re-export). Initial caveats are empty
//! (caveats travel in subsequent attenuation envelope calls).

use std::sync::Arc;

use borsh::{BorshDeserialize, BorshSerialize};
use octo_cap_macaroon::caveat::Caveat;
use octo_cap_macaroon::wire::serialize_wire;
use octo_cap_macaroon::{
    BundleV2Error, CapabilityBundleV2, CapabilityBundleV2Envelope, CapabilityTokenV2,
};
use octo_ident::DidCodec;
use octo_paid_query::SpendLedger;
use octo_protocol::ProtocolError;
use octo_wallet::capability::CapabilityToken;
use octo_wallet::identity::IdentityKey;

use super::{
    did_error_to_protocol, wallet_error_to_protocol, wire_error_to_protocol, HandlerOutput,
};

/// The domain the mint request's context digest is taken under.
///
/// The domain separates this request's digest from every other digest in
/// the tree: a proof made for one request must not verify in another
/// (RFC-0976 Rule G4).
pub const MINT_REQUEST_DOMAIN: &[u8] = b"cipherocto/wallet-mint/v1";

/// The purpose a mint request's holder proof is made for.
///
/// A proof is valid for exactly one purpose **and** one context, and the
/// purpose is what says the proof was made to mint a capability rather than
/// to drain a balance or to revoke an identity.
#[must_use]
pub fn mint_purpose() -> octo_ident::ProofPurpose {
    octo_ident::ProofPurpose::derive("wallet-mint/v1")
}

/// Request payload for `WALLET_MINT_CAPABILITY`.
///
/// Wire form: borsh via `MintRequest::to_borsh` / `from_borsh`
/// (mission 0862-c9 RETIRED → borsh re-introduction: Layer A
/// `BorshSerialize`/`BorshDeserialize` impls on `Dqa` shipped
/// upstream in the determin additive change).
///
/// ## The key travels
///
/// The request carries the holder's **public key** and the holder's
/// **key-holder proof** over this request (RFC-0975 Rule P1). The wallet
/// derives the holder's canonical DID from the key (RFC-0976 B1) and
/// verifies the proof before it stores, compares or acts on the derived
/// identity (RFC-0976 B3).
///
/// The `holder_did` field is a **non-authoritative echo** (RFC-0976 Rule
/// G5): it is a display field, the receiver refuses a value that does not
/// name the key, and **nothing asserted is stored** — the stored identity
/// is always the derived one. The refusal is **by key**: the canonical form
/// and the signature form are two spellings of one key and both are
/// accepted for it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct MintRequest {
    /// The holder's public key. The identity is **derived** from this, and
    /// the derivation happens inside the boundary.
    pub holder_public_key: [u8; 32],
    /// The asserted holder DID — a **non-authoritative echo**
    /// (RFC-0976 Rule G5). It is refused when it does not name the key
    /// above, and it is never stored as an identity.
    pub holder_did: String,
    /// 32-byte capability root secret (random nonce per mint).
    pub capability: [u8; 32],
    /// Optional initial PaymentCaveat (RFC-0965 §1.2; no allocated
    /// discriminator byte — `0x1A` is `Caveat::RevocationAuthority`;
    /// mission 0957-phase2b). When present, the handler
    /// appends it as the first caveat in the macaroon chain via
    /// `CapabilityToken::mint(..., &[Caveat::Payment(p)])`. When
    /// `None`, the minted token has no initial caveats (caveats
    /// travel in subsequent attenuation envelope calls).
    pub payment_caveat: Option<octo_cap_macaroon::PaymentCaveat>,
    /// The holder's key-holder proof over this request.
    ///
    /// It is **last** in the wire form on purpose: the request's authorized
    /// body is the bytes before it, so "the request without its proof" is a
    /// prefix of the wire form rather than an arithmetic exercise.
    pub holder_proof: octo_ident::IdentityProof,
}

/// The mint request's fields that the holder's proof authorizes.
///
/// This is the request **without** its proof. The proof is what authorizes
/// the request, so a digest over the request *including* the proof would be
/// circular.
///
/// The fields are listed twice — here and in [`MintRequest`] — and the
/// duplication is guarded: `the_request_and_its_body_agree` asserts that
/// the request's wire form is this body's bytes followed by the proof's, so
/// a field added to one and forgotten in the other fails the build.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct MintRequestBody {
    /// The holder's public key.
    pub holder_public_key: [u8; 32],
    /// The asserted holder DID — the echo.
    pub holder_did: String,
    /// The capability root secret.
    pub capability: [u8; 32],
    /// The optional initial payment caveat.
    pub payment_caveat: Option<octo_cap_macaroon::PaymentCaveat>,
}

impl MintRequest {
    /// The request's authorized body — the request without its proof.
    #[must_use]
    pub fn body(&self) -> MintRequestBody {
        MintRequestBody {
            holder_public_key: self.holder_public_key,
            holder_did: self.holder_did.clone(),
            capability: self.capability,
            payment_caveat: self.payment_caveat.clone(),
        }
    }

    /// The context a holder's proof for this request must be made in.
    ///
    /// The digest is over the request's body (RFC-0976 §The context), so a
    /// proof made for one mint request does not verify for another.
    #[must_use]
    pub fn context(&self) -> octo_ident::ProofContext {
        let body = borsh::to_vec(&self.body()).expect("the body's fields are borsh-encodable");
        octo_ident::request_context(MINT_REQUEST_DOMAIN, &body)
    }

    /// Decode from borsh wire form.
    /// # Errors
    /// Returns `borsh::io_err` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, std::io::Error> {
        borsh::from_slice(bytes)
    }

    /// Encode to borsh wire form.
    /// # Errors
    /// Returns `borsh::io_err` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, std::io::Error> {
        borsh::to_vec(self)
    }
}

/// Install what the mint path needs to verify a holder's proof.
///
/// The **purpose** is this protocol's own (RFC-0976's registry refuses an
/// unregistered purpose, and the purpose is what says the proof was made
/// to mint a capability rather than to drain a balance or to revoke an
/// identity). The **algorithms** are the signature algorithms this
/// deployment supports; RFC-0009's registry fails closed on an algorithm it
/// does not know, so the ones this path verifies under are installed here
/// rather than being assumed.
///
/// Both are idempotent: the purpose registry is a set, and the algorithm
/// registry swallows a repeat install.
fn install_verification_requirements() {
    octo_ident::register_proof_purpose(mint_purpose());
    // The install is what puts Ed25519 in the process-wide registry the
    // verification dispatches through.
    let _ = octo_algo_ed25519::install();
}

/// `WALLET_MINT_CAPABILITY` handler implementation.
///
/// Holds the node's `HolderRegistry` because RFC-0957-A1 §6 makes
/// `CapabilityToken::mint` persistence-free by design and assigns the write to
/// *the caller*. This handler is that caller: RFC-0957-A1 §Roles and Authorities
/// gives the Token Issuer — the `IdentityKey` of the issuing node — the
/// authority _"mint + revoke + register"_. A mint that does not register leaves
/// the registry without the record, and every verification of that capability
/// is refused with `HolderUnknown` before the caveats are ever read.
pub struct MintHandler<'a> {
    identity: &'a IdentityKey,
    /// Registry the minted holder record is written to.
    registry: &'a dyn octo_cap_macaroon::holder_registry::HolderRegistry,
    /// Optional spend ledger (mission 0871e-phase5b). When present,
    /// mints with a `payment_caveat` seed the ledger with
    /// `(holder_did, capability_id) → caveat.budget`. Tests / non-paid
    /// configurations pass `None`.
    spend_ledger: Option<Arc<dyn SpendLedger>>,
}

impl<'a> MintHandler<'a> {
    /// Construct a new `MintHandler` bound to the given identity key and
    /// holder registry. No spend ledger (tests + non-paid deployments).
    ///
    /// The construction **installs** what the handler needs to verify a
    /// holder's proof: the protocol's proof purpose (RFC-0976's registry
    /// refuses an unregistered purpose) and the signature algorithms this
    /// deployment supports (RFC-0009's registry fails closed on an
    /// unregistered algorithm). A handler that could not verify a proof
    /// would be a handler that accepts a mint it cannot check.
    #[must_use]
    pub fn new(
        identity: &'a IdentityKey,
        registry: &'a dyn octo_cap_macaroon::holder_registry::HolderRegistry,
    ) -> Self {
        install_verification_requirements();
        Self {
            identity,
            registry,
            spend_ledger: None,
        }
    }

    /// Construct a `MintHandler` with an injected spend ledger. Used
    /// by production deployments to seed the ledger at mint time so
    /// subsequent `WALLET_PAID_QUERY_VERIFY` calls can drain.
    #[must_use]
    pub fn with_ledger(
        identity: &'a IdentityKey,
        registry: &'a dyn octo_cap_macaroon::holder_registry::HolderRegistry,
        spend_ledger: Arc<dyn SpendLedger>,
    ) -> Self {
        install_verification_requirements();
        Self {
            identity,
            registry,
            spend_ledger: Some(spend_ledger),
        }
    }

    /// Mint a capability token + emit the canonical macaroon wire form
    /// (RFC-0957 §Wire Format; mission 0957-phase2a).
    ///
    /// # Errors
    /// Returns `ProtocolError::InvalidDid` if `holder_did` is not a
    /// canonical DID shape. Returns `ProtocolError::AuthorizationFailed`
    /// on macaroon mint failure or wire-form serialization failure.
    pub fn handle(&self, req: &MintRequest) -> Result<HandlerOutput, ProtocolError> {
        // ---- The holder's identity is derived, never asserted ----
        //
        // RFC-0975 Rule P1 and RFC-0976 Rule G1: the boundary derives the
        // canonical DID from the key the request carries, and it verifies
        // the holder's proof of possession before the derived identity is
        // stored, compared or acted on.

        // 0. The echo's **shape** — a DID-shaped check, not a form check.
        //    The canonical form and the signature form are syntactically
        //    identical, so this rejects the retired hex spelling and the
        //    strings that are not DIDs at all, and says nothing about
        //    which form this is (RFC-0010 F4).
        octo_ident::CanonicalCodec::parse(&req.holder_did, false).map_err(did_error_to_protocol)?;

        // 1. Derive (RFC-0976 B1). The DID is computed from the key; the
        //    request cannot supply one.
        let derived = octo_ident::DerivedIdentity::from_public_key(req.holder_public_key);
        let derived_did = derived.did().clone();

        // 2. The echo must name the key (RFC-0976 Rule G5 / RFC-0975
        //    Rule P2). The refusal is **by key**: the canonical form and
        //    the signature form are two spellings of one key and both are
        //    accepted for it; the legacy hex spelling, a scoped DID and a
        //    string that is not a DID are not.
        //
        //    The diagnostic names **both** values, because the operator
        //    reading it has to be able to see which spelling was wrong.
        if !octo_ident::echo_names_this_key(&req.holder_did, &req.holder_public_key) {
            return Err(ProtocolError::AuthorizationFailed(format!(
                "the mint request's holder_did {} does not name the supplied holder key, whose \
                 canonical DID is {}",
                req.holder_did, derived_did
            )));
        }

        // 3. Verify the holder's proof (RFC-0976 B3). The body is
        //    recomputed here from the purpose, the context and the
        //    identity, so a caller cannot supply the bytes that are
        //    verified.
        let context = req.context();
        let authenticated = octo_ident::resolve_actor(
            req.holder_public_key,
            &mint_purpose(),
            &context,
            &req.holder_proof,
        )
        .map_err(|e| {
            ProtocolError::AuthorizationFailed(format!("holder proof did not verify: {e}"))
        })?;
        // The authenticated identity's DID **is** the derived one; taking
        // it from the authenticated value rather than from the derivation
        // keeps the two from ever being different values in the code.
        let holder_did = authenticated.did().clone();

        // The caveat chain **binds the holder's derived DID**. The token's
        // own holder field is not covered by the issuer's signature and does
        // not need to be — the issuer did not choose it and the holder did
        // not sign for it — but the chain is the issuer's own commitment,
        // and a chain that commits to the holder's identity means a token
        // cannot be re-pointed at another holder without breaking it
        // (RFC-0975 §Protocol Obligations, the capability token row).
        //
        // The DID in the caveat is the **derived** one, never the request's
        // echo.
        let audience = Caveat::Audience(holder_did.to_string());
        let token = match req.payment_caveat.as_ref() {
            Some(p) => CapabilityToken::mint(
                &req.capability,
                self.identity,
                holder_did.as_str(),
                &[audience, Caveat::Payment(p.clone())],
            )
            .map_err(wallet_error_to_protocol)?,
            None => CapabilityToken::mint(
                &req.capability,
                self.identity,
                holder_did.as_str(),
                &[audience],
            )
            .map_err(wallet_error_to_protocol)?,
        };

        // Real macaroon wire form (RFC-0957 §Wire Format): 3 base64url-no-pad
        // segments separated by `.`. Replaces the Phase 1 MVP
        // `CIPHEROCTO_MINT_V1:<holder_did>` placeholder.
        // NOTE: NOT the response payload after mission
        // `0957-f-v2-bundle-cutover`. V2 envelope is the canonical wire
        // form; V1 wire form is internal substrate and can be re-derived
        // from `token.macaroon` via `serialize_wire` if needed.
        let minted_wire = serialize_wire(&token).map_err(wire_error_to_protocol)?;
        // Retain `minted_wire` for substrate reference (spend ledger
        // off-band `wire` key uses V1 for audit history; `octo-cap-zk`
        // envelope has the V2 form). The V2 envelope is the on-the-wire
        // payload; V1 stays local.
        let _ = minted_wire;

        // V2 envelope is the PRIMARY response payload (mission
        // `0957-f-v2-bundle-cutover`). The V1 macaroon wire form
        // (`minted_wire`) is still produced internally for substrate
        // use (capability_id derivation + spend ledger seeding) but
        // is NO LONGER the response payload. Downstream V2 consumers
        // decode via `CapabilityBundleV2Envelope::canonical_de` after
        // checking the 16-byte `CIPHEROCTO_V2_BUNDLE_PREFIX` prefix.
        //
        // `holder_record_bytes` carries the serialized `HolderRecord` —
        // the same canonical bytes the registry stores, so the field
        // decodes with the `HolderRecord::canonical_de` its own
        // documentation names. It previously carried a bare 32-byte
        // `capability_id`, which is the record's primary key and nothing
        // else: same value, no record around it. The two mint producers
        // now write byte-identical content (mission `0009-cj`).
        let holder_record_bytes = {
            use octo_cap_macaroon::holder_record::{
                CapabilityClass, CapabilityTokenLike, HolderRecord,
            };
            // `compute_capability_id` is what
            // `compute_cap_root_hash_from_wire` delegates to, so this is
            // the same PK the registry is keyed by.
            let cap_root_hash = octo_cap_macaroon::macaroon::compute_capability_id(&token.macaroon);
            let record = HolderRecord::from_capability(
                &CapabilityTokenLike {
                    cap_root_hash,
                    class: CapabilityClass::V1,
                },
                &self.identity.public_key_bytes_array().ok_or_else(|| {
                    ProtocolError::AuthorizationFailed("issuer key is not 32 bytes".to_owned())
                })?,
                holder_did.as_str(),
                None,
                // `ttl_millis_unix = 0` is the TV14 contract for
                // "active, no TTL expiry", matching the unbounded
                // `expires_at_unix_secs` below.
                0,
            );
            self.registry
                .insert(record.clone())
                .map_err(|e| ProtocolError::AuthorizationFailed(format!("registry insert: {e}")))?;
            record.canonical_ser().map_err(|e| {
                ProtocolError::AuthorizationFailed(format!("holder record ser: {e}"))
            })?
        };
        let discharge_macaroon_bytes: Vec<u8> = Vec::new();
        // RFC-0873: the issuer is named by the canonical DID — the one
        // identity form. Derived from the issuer's own key.
        let issuer_did = octo_ident::did_forms::canonical_did_from_key(
            &self.identity.public_key_bytes_array().ok_or_else(|| {
                ProtocolError::AuthorizationFailed("issuer key is not 32 bytes".to_owned())
            })?,
        );
        let token_v2 = CapabilityTokenV2 {
            chain_depth: 0,
            chain_parent: [0u8; 32],
            audience_did: holder_did.to_string(),
            channel_id: token.macaroon.root_id,
            expires_at_unix_secs: u64::MAX, // macaroon substrate lacks expiry field; root TTL lives in caveat
            issuer_did: issuer_did.to_string(),
        };
        let v2_bundle =
            CapabilityBundleV2::new(token_v2, holder_record_bytes, discharge_macaroon_bytes)
                .map_err(|e: BundleV2Error| {
                    ProtocolError::AuthorizationFailed(format!("v2 bundle: {e}"))
                })?;
        let v2_envelope = CapabilityBundleV2Envelope::new(v2_bundle);
        let v2_envelope_bytes = v2_envelope
            .canonical_ser()
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("v2 envelope ser: {e}")))?;

        // Seed the spend ledger when a payment caveat was attached
        // (mission 0871e-phase5b). Failure to seed surfaces as
        // `AuthorizationFailed` so the mint is rejected — the proxy
        // cannot drain against a missing balance record.
        let note = if let (Some(p), Some(ledger)) =
            (req.payment_caveat.as_ref(), self.spend_ledger.as_ref())
        {
            // Derive a stable MacaroonId from the capability root
            // (capability_id = BLAKE3 keyed-hash per RFC-0957 §3.4).
            let macaroon_id = token.macaroon.root_id;
            // The ledger's write API takes an **authenticated identity**:
            // the row's key is the DID derived from the holder's key, so
            // the row cannot be filed under a spelling (RFC-0975 Rule P1).
            // The identity authenticated here is the holder's, proved
            // against this mint request.
            ledger
                .seed(&authenticated, &macaroon_id, p.budget)
                .map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))?;
            format!(
                "minted for {} (payment caveat budget={:?} seeded to spend ledger; v2 envelope {} bytes)",
                holder_did, p.budget, v2_envelope_bytes.len()
            )
        } else {
            format!(
                "minted for {} (v2 envelope {} bytes)",
                holder_did,
                v2_envelope_bytes.len()
            )
        };

        Ok(HandlerOutput::response(
            v2_envelope_bytes,
            octo_protocol::payload_kind::WALLET_MINT_RESPONSE,
        )
        .with_note(note))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_cap_macaroon::{
        CapabilityBundleV2Envelope, CIPHEROCTO_V2_BUNDLE_PREFIX, MAX_CHAIN_DEPTH,
    };

    fn sample_identity() -> octo_wallet::identity::IdentityKey {
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }
        // RFC-0009 §Lifecycle: a fresh `from_seed` identity is in
        // `Designated` state and cannot sign. Activate it before any
        // mint+holder-sig work runs. The activation timestamp is
        // arbitrary for tests (state-machine transition doesn't care
        // about the value beyond validity).
        let mut id = octo_wallet::identity::IdentityKey::from_seed(seed);
        id.activate(1_700_000_000).expect("designated → active");
        id
    }

    /// A holder identity — an **active** wallet identity, because a proof
    /// is a signature and a designated identity cannot sign.
    fn sample_holder() -> octo_wallet::identity::IdentityKey {
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x40);
        }
        let mut id = octo_wallet::identity::IdentityKey::from_seed(seed);
        id.activate(1_700_000_000).expect("designated → active");
        id
    }

    /// The holder's public key.
    fn sample_holder_key() -> [u8; 32] {
        sample_holder()
            .public_key_bytes_array()
            .expect("a 32-byte holder key")
    }

    /// The holder's DID — the **signature form**, which is one of the two
    /// spellings RFC-0873 §A1 defines and both of which name the key.
    fn sample_holder_did() -> String {
        octo_ident::did_forms::signature_did_from_key(&sample_holder_key()).to_string()
    }

    /// The holder's **canonical** DID — what the boundary stores.
    ///
    /// The stored identity is the canonical form **derived from the key**,
    /// whatever spelling the request's echo used. The echo is a display
    /// field (RFC-0976 Rule G5); the canonical form is the identity.
    fn sample_holder_canonical_did() -> String {
        octo_ident::did_forms::canonical_did_from_key(&sample_holder_key()).to_string()
    }

    /// The holder's seed bytes — the same bytes `sample_holder` uses.
    fn sample_holder_seed() -> [u8; 32] {
        let mut seed = [0u8; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(0x40);
        }
        seed
    }

    /// The holder's **authenticated** identity — the one the spend
    /// ledger's row is filed under.
    ///
    /// The ledger's APIs take an authenticated identity, and one cannot
    /// be asserted: it is only produced by a verification that succeeded.
    /// The fixture signs, so the identity it returns is one the substrate
    /// verified.
    fn sample_holder_identity() -> octo_ident::AuthenticatedIdentity {
        use octo_wallet::ed25519_dalek::{Signer, SigningKey};
        // The registry is process-wide and this fixture may run before any
        // handler is constructed, so the algorithm is installed here: a
        // fixture that signed under an empty registry would verify against
        // nothing.
        let _ = octo_algo_ed25519::install();
        octo_ident::register_proof_purpose(mint_purpose());
        let signing = SigningKey::from_bytes(&sample_holder_seed());
        let identity = octo_ident::DerivedIdentity::from_public_key(sample_holder_key());
        let context = octo_ident::ProofContext::new(vec![0x77; 32]);
        let algorithm = sample_holder().algorithm_id();
        let to_sign =
            octo_ident::identity_proof_body(&mint_purpose(), &context, &identity, algorithm);
        let proof = octo_ident::IdentityProof {
            algorithm,
            signature: signing.sign(&to_sign).to_bytes().to_vec(),
        };
        identity
            .authenticate(mint_purpose(), &context, &proof)
            .expect("the fixture signs")
    }

    /// A request whose holder's proof verifies.
    ///
    /// The proof is made over the request's own body (RFC-0976 §The
    /// context), so the request and the proof are built together: a proof
    /// for a different request would not verify, which is the property the
    /// handler is there to enforce.
    fn signed_request(
        capability: [u8; 32],
        payment_caveat: Option<octo_cap_macaroon::PaymentCaveat>,
    ) -> MintRequest {
        let holder = sample_holder();
        let holder_public_key = holder
            .public_key_bytes_array()
            .expect("a 32-byte holder key");
        let holder_did = sample_holder_did();
        let body = MintRequestBody {
            holder_public_key,
            holder_did: holder_did.clone(),
            capability,
            payment_caveat: payment_caveat.clone(),
        };
        let context = octo_ident::request_context(
            MINT_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let identity = octo_ident::DerivedIdentity::from_public_key(holder_public_key);
        let algorithm = holder.algorithm_id();
        let to_sign =
            octo_ident::identity_proof_body(&mint_purpose(), &context, &identity, algorithm);
        let signature = holder.sign(&to_sign).expect("the holder signs");
        MintRequest {
            holder_public_key,
            holder_did,
            capability,
            payment_caveat,
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    /// The ordinary request: a signed one, with no payment caveat.
    fn sample_request() -> MintRequest {
        signed_request([0xab; 32], None)
    }

    /// Real in-memory registry, matching the fixture the wallet node's own tests
    /// use. An in-memory `HolderRegistry` here is a test double, not a
    /// production store: RFC-0957-A1 §4 names `StoolapHolderRegistry` backed by
    /// a real handle as the reference, and §Alternatives rejects an in-memory
    /// `HashMap` as lost on restart and unfederable. Test-local so it cannot be
    /// mistaken for a deployment component.
    fn sample_registry() -> Arc<dyn octo_cap_macaroon::holder_registry::HolderRegistry> {
        Arc::new(octo_ident_storage::StoolapHolderRegistry::open_in_memory().unwrap())
    }

    /// Helper: extract the V2 envelope from `out.response_payload` and
    /// decode it. Panics if the payload is missing or malformed.
    /// Mission `0957-f-v2-bundle-cutover`: `response_payload` IS the
    /// V2 envelope via `canonical_ser()` (16-byte prefix + borsh).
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

    #[test]
    fn mint_request_wire_round_trip() {
        let req = sample_request();
        let bytes = req.to_borsh().unwrap();
        let back = MintRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    #[test]
    #[allow(deprecated)]
    fn mint_request_wire_round_trip_with_payment_caveat() {
        // Mission 0957-phase2b: the optional PaymentCaveat field must
        // roundtrip cleanly through the borsh wire form (Layer A
        // `BorshSerialize`/`BorshDeserialize` impls on `Dqa` shipped
        // upstream — borsh re-introduction after mission 0862-c9
        // RETIRED).
        let p = octo_cap_macaroon::PaymentCaveat::legacy_3arg(
            octo_determin::Dqa::new(1_000_000, 0).expect("scale=0 valid"),
            "gpt-4",
            u64::MAX,
        );
        let req = signed_request([0xab; 32], Some(p.clone()));
        let bytes = req.to_borsh().unwrap();
        let back = MintRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
        assert_eq!(back.payment_caveat, Some(p));
    }

    #[test]
    fn handle_rejects_invalid_did() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let mut req = sample_request();
        req.holder_did = "did:octo:bad".into();
        let err = handler.handle(&req).unwrap_err();
        assert!(matches!(err, ProtocolError::InvalidDid(_)));
    }

    // ----- Mission 0957-f-v2-bundle-cutover — V2 envelope TV -----
    //
    // Post-cutover (mission `0957-f-v2-bundle-cutover`), the response
    // payload is the V2 `CapabilityBundleV2Envelope` canonical_ser
    // bytes. The macaroon is internal substrate (not on the wire).
    // Tests verify the envelope invariants (chain_depth, chain_parent,
    // audience_did, channel_id, holder_record_bytes, issuer_did) and
    // the side effects (spend ledger seeding on payment caveat).

    /// TV1 — `response_payload` is the V2 envelope canonical_ser
    /// bytes (16-byte prefix + borsh-encoded bundle). Pins the
    /// structural shape of the post-cutover wire form.
    #[test]
    fn handle_emits_v2_envelope_as_primary_payload() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        // Payload kind is unchanged.
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::WALLET_MINT_RESPONSE)
        );
        // Envelope prefix matches canonical.
        assert_eq!(&env.prefix, CIPHEROCTO_V2_BUNDLE_PREFIX.as_slice());
    }

    /// TV2 — mint envelope carries root invariants: `chain_depth = 0`,
    /// `chain_parent = [0u8; 32]` (no parent binding for root mint).
    #[test]
    fn handle_v2_envelope_root_invariants() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        assert_eq!(env.bundle.token_v2.chain_depth, 0, "root mint = depth 0");
        assert_eq!(
            env.bundle.token_v2.chain_parent, [0u8; 32],
            "root mint = null parent binding"
        );
        assert!(env.bundle.token_v2.chain_depth <= MAX_CHAIN_DEPTH);
    }

    /// The request and its authorized body must agree.
    ///
    /// The body is the request without its proof, and the two are listed
    /// separately — the duplication is guarded here. A field added to one
    /// and forgotten in the other would make the proof authorize a request
    /// nobody sent.
    #[test]
    fn the_request_and_its_body_agree() {
        let req = sample_request();
        let body_bytes = borsh::to_vec(&req.body()).expect("borsh");
        let proof_bytes = borsh::to_vec(&req.holder_proof).expect("borsh");
        let wire = req.to_borsh().expect("borsh");
        assert_eq!(
            wire,
            [body_bytes.clone(), proof_bytes].concat(),
            "the wire form must be the body followed by the proof"
        );
        assert!(
            wire.starts_with(&body_bytes),
            "the authorized body must be a prefix of the wire form"
        );
    }

    /// A proof made for one mint request does not verify for another.
    ///
    /// The context is the digest of the request the proof authorizes
    /// (RFC-0976 §The context), so a proof is valid for exactly one
    /// request. Without that, a holder's proof could be lifted out of one
    /// mint and replayed into another.
    #[test]
    fn a_proof_made_for_another_request_does_not_verify() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);

        // A request with a different capability root: the same holder, the
        // same proof bytes, a different request.
        let mut other = sample_request();
        other.capability = [0xcd; 32];
        let err = handler.handle(&other).unwrap_err();
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(ref msg) if msg.contains("holder proof")),
            "a proof for another request must not verify: {err:?}"
        );
    }

    /// An echo that does not name the supplied key is refused, and the
    /// diagnostic names **both** values.
    ///
    /// The refusal is **by key** (RFC-0976 Rule G5): the canonical form
    /// and the signature form are two spellings of one key and both are
    /// accepted for it, while the retired hex spelling, a scoped DID and a
    /// string that is not a DID are not.
    #[test]
    fn an_echo_that_does_not_name_the_key_is_refused() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);

        // The canonical form of a *different* key.
        let mut req = sample_request();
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

        // A scoped DID is a DID with a fragment; it names something else.
        let mut scoped = sample_request();
        scoped.holder_did = format!("{}#key-1", sample_holder_canonical_did());
        assert!(
            handler.handle(&scoped).is_err(),
            "a scoped DID does not name the key"
        );
    }

    /// The signature form of the holder's key is accepted for it.
    ///
    /// The two forms are byte-indistinguishable in shape and the tree
    /// compares **by key**, so a request that echoes the signature form of
    /// the holder's key is a request that names the key (RFC-0873 §A2).
    #[test]
    fn the_signature_form_of_the_holder_key_is_accepted() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let mut req = sample_request();
        req.holder_did = sample_holder_did();
        // The proof was made over a body whose echo was the signature form
        // already (the helper builds it that way), so this request verifies.
        let out = handler
            .handle(&req)
            .expect("the signature form names the key");
        let env = envelope_from(&out);
        assert_eq!(
            env.bundle.token_v2.audience_did,
            sample_holder_canonical_did(),
            "the stored identity is the derived canonical form either way"
        );
    }

    /// The token's chain binds the holder's derived DID.
    ///
    /// The issuer's signature does not cover the token's **holder field** —
    /// the issuer did not choose it and the holder did not sign for it —
    /// but the caveat chain is the issuer's own commitment, and the
    /// caveats are in the issuer's signed message. So the chain commits to
    /// the holder's identity, and the holder's identity cannot be
    /// re-pointed without breaking the capability.
    ///
    /// The caveat carries the **derived** DID, never the request's echo.
    #[test]
    fn the_caveat_chain_binds_the_derived_holder_did() {
        let id = sample_identity();
        let derived = sample_holder_canonical_did();

        // The token the handler mints with: its caveats carry the holder's
        // derived DID, and the issuer's signature covers the caveats.
        let token = CapabilityToken::mint(
            &[0xab; 32],
            &id,
            &derived,
            &[Caveat::Audience(derived.clone())],
        )
        .expect("mint");
        assert!(
            token
                .macaroon
                .caveats
                .iter()
                .any(|c| matches!(c, Caveat::Audience(d) if d == &derived)),
            "the chain must carry the holder's derived DID: {:?}",
            token.macaroon.caveats
        );
        token
            .verify_issuer_sig()
            .expect("the issuer's signature covers the caveats");

        // And the mint path's envelope names the same derived DID.
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        assert_eq!(env.bundle.token_v2.audience_did, derived);
    }

    /// TV3 — envelope `audience_did` matches the request's `holder_did`;
    /// `issuer_did` is the RFC-0873 canonical DID of the minting
    /// identity's public key.
    #[test]
    fn handle_v2_envelope_audience_and_issuer_dids() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        // The envelope names the holder's **canonical derived** DID, not
        // the request's echo: the echo is a display field (RFC-0976 Rule
        // G5) and the stored identity is derived.
        assert_eq!(
            env.bundle.token_v2.audience_did,
            sample_holder_canonical_did()
        );
        let expected_issuer_did = octo_ident::did_forms::canonical_did_from_key(
            &id.public_key_bytes_array().expect("32-byte issuer key"),
        );
        assert_eq!(
            env.bundle.token_v2.issuer_did,
            expected_issuer_did.to_string()
        );
    }

    /// TV4 — envelope `channel_id` is 16 bytes (the macaroon root_id,
    /// 16-byte MacaroonId per RFC-0957 §3.2). It is non-zero for a
    /// fresh mint and varies across distinct mints (the macaroon
    /// substrate uses a random nonce per mint, so root_id is unique
    /// per mint per RFC-0957 §3.2).
    #[test]
    fn handle_v2_envelope_channel_id_is_16_bytes_and_unique_per_mint() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out_a = handler.handle(&req).unwrap();
        let out_b = handler.handle(&req).unwrap();
        let env_a = envelope_from(&out_a);
        let env_b = envelope_from(&out_b);
        // channel_id is 16-byte MacaroonId (non-zero for fresh mint).
        assert_ne!(env_a.bundle.token_v2.channel_id, [0u8; 16]);
        // Distinct mints carry distinct channel_ids (macaroon nonce
        // is random per RFC-0957 §3.2).
        assert_ne!(
            env_a.bundle.token_v2.channel_id, env_b.bundle.token_v2.channel_id,
            "distinct mints carry distinct macaroon root_ids"
        );
    }

    /// TV5 — non-canonical DID rejected before any mint work runs.
    /// Negative path complement to TV1-TV4; ensures the canonical-codec
    /// check fires before macaroon mint is attempted.
    #[test]
    fn handle_rejects_non_canonical_did_before_mint() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        // Bare form (no `did:octo:` prefix) must fail canonical-codec
        // validation per RFC-0010 F4.
        let mut req = sample_request();
        req.holder_did = "not-a-did-at-all".into();
        let err = handler.handle(&req).unwrap_err();
        assert!(
            matches!(err, ProtocolError::InvalidDid(_)),
            "non-canonical DID must yield InvalidDid, got {err:?}"
        );
    }

    /// TV6 — `holder_record_bytes` carries the serialized `HolderRecord`,
    /// which is what the field's own documentation promises and what
    /// `HolderRecord::canonical_de` accepts.
    ///
    /// **This test used to assert the opposite.** It pinned a bare 32-byte
    /// `capability_id` (BLAKE3 of the macaroon) and called that correct. That
    /// value is the record's primary key with none of the record around it,
    /// so the field could not decode as the type it names. It is also the
    /// value the capability issuer node stopped writing, which would have
    /// left the two mint producers disagreeing byte for byte — the exact
    /// failure mission `0009-cj` exists to name.
    #[test]
    fn holder_record_bytes_decodes_as_a_holder_record() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        let record = octo_cap_macaroon::holder_record::HolderRecord::canonical_de(
            &env.bundle.holder_record_bytes,
        )
        .expect("holder_record_bytes must decode with the canonical_de its docs name");
        assert_eq!(record.holder_did, sample_holder_canonical_did());
        assert_eq!(
            record.kind,
            octo_cap_macaroon::holder_kind::HolderKind::V1,
            "a v1 macaroon mint registers a V1 holder record"
        );
    }

    /// Minting writes a `HolderRecord`, so the registry is no longer empty and
    /// a verifier resolving this capability finds its holder rather than
    /// `HolderUnknown`. Without this the capability this handler just minted is
    /// refused by every verifier, and nothing in the handler's own tests would
    /// say so.
    #[test]
    fn minting_registers_a_holder_record_the_registry_can_return() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        let record = octo_cap_macaroon::holder_record::HolderRecord::canonical_de(
            &env.bundle.holder_record_bytes,
        )
        .expect("decode");
        // The bytes on the wire are the bytes the registry stored — proved by
        // looking the record up by the very PK the envelope carries.
        let found = reg
            .lookup(&record.cap_root_hash)
            .expect("lookup")
            .expect("the minted capability must be in the registry");
        assert_eq!(
            found.canonical_ser().unwrap(),
            env.bundle.holder_record_bytes
        );
        assert_eq!(found.holder_did, sample_holder_canonical_did());
    }

    /// TV7 — `discharge_macaroon_bytes` is empty for a root mint (no
    /// upstream attenuator). V2 envelope carries a single discharge
    /// (singular vs V1's Vec) per RFC-0009 §Compatibility.
    #[test]
    fn handle_v2_envelope_discharge_macaroon_bytes_empty_for_root() {
        let id = sample_identity();
        let reg = sample_registry();
        let handler = MintHandler::new(&id, &*reg);
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        assert!(
            env.bundle.discharge_macaroon_bytes.is_empty(),
            "root mint carries no upstream discharge"
        );
    }

    /// TV8 (mission 0871e-phase5b update) — mint with a `PaymentCaveat`
    /// AND a spend ledger seeds the ledger entry keyed by the
    /// envelope's `channel_id` (macaroon root_id). The envelope
    /// itself is unchanged in shape; the seeding is a side effect
    /// that downstream `octo-paid-query` drains against.
    #[test]
    #[allow(deprecated)]
    fn handle_with_ledger_seeds_payment_caveat_budget() {
        let id = sample_identity();
        // The ledger is keyed by the **derived** canonical DID, so the
        // balance is found under that spelling and not under the echo's.
        let holder = sample_holder_identity();
        let ledger = Arc::new(octo_paid_query::InMemorySpendLedger::new());
        let reg = sample_registry();
        let handler = MintHandler::with_ledger(&id, &*reg, ledger.clone());
        let payment = octo_cap_macaroon::PaymentCaveat::legacy_3arg(
            octo_determin::Dqa::new(1_000_000, 0).expect("scale=0 valid"),
            "gpt-4",
            u64::MAX,
        );
        let req = signed_request([0xab; 32], Some(payment.clone()));
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        // Ledger was seeded with caveat.budget keyed by channel_id.
        assert_eq!(
            ledger
                .balance(&holder, &env.bundle.token_v2.channel_id)
                .unwrap(),
            Some(payment.budget),
            "mint with payment caveat must seed the spend ledger"
        );
    }

    /// TV9 — without a payment caveat, the spend ledger is NOT
    /// seeded. Mint succeeds (no drain possible, but the envelope is
    /// the canonical wire form).
    #[test]
    fn handle_without_payment_caveat_does_not_seed_ledger() {
        let id = sample_identity();
        // The ledger is keyed by the **derived** canonical DID, so the
        // balance is found under that spelling and not under the echo's.
        let holder = sample_holder_identity();
        let ledger = Arc::new(octo_paid_query::InMemorySpendLedger::new());
        let reg = sample_registry();
        let handler = MintHandler::with_ledger(&id, &*reg, ledger.clone());
        let req = sample_request();
        let out = handler.handle(&req).unwrap();
        let env = envelope_from(&out);
        // No payment caveat → no ledger seed → balance is `None`.
        assert_eq!(
            ledger
                .balance(&holder, &env.bundle.token_v2.channel_id)
                .unwrap(),
            None,
            "mint without payment caveat must NOT seed the spend ledger"
        );
    }
}
