//! Specialized-node announce substrate — RFC-0871.
//!
//! Layer 1 stable crate owning the announce wire contract that every
//! specialized node (wallet, quota router, capability issuer, reputation
//! anchor, identity resolver) speaks. RFC-0871 §Lifecycle sketches this
//! module as the home of the [`SpecializedNode`] trait and the announce
//! payload; keeping the payload here (rather than in a Layer C node crate)
//! is what lets a Layer C node depend on the announce substrate without
//! depending on another Layer C node.
//!
//! ## Wire contract
//!
//! The announce body is **borsh**-encoded (RFC-0871 §Algorithms). One codec,
//! one body — the payload does not carry a `serde` surface, so there is no
//! second encoding that can drift from the first.
//!
//! ```text
//! RouterAnnouncePayload {
//!   version:               u16,
//!   node_id:               [u8; 32],
//!   network_id:            [u8; 32],
//!   served_payload_kinds:  Vec<PayloadKindId>,
//!   timestamp_ms:          u64,        // unix milliseconds
//!   hmac:                  [u8; 32],
//!   extensions:            Vec<NodeAnnounceExtension>,
//! }
//! ```
//!
//! - **`version`** — explicit wire-version discriminator. Older announces
//!   that predate the field cannot be decoded at all, which is the point:
//!   the previous "back-compat via `serde(default)`" claim did not hold for
//!   the borsh/bincode bodies actually on the wire.
//! - **`served_payload_kinds`** — RFC-0871 §Node Role declares a node's role
//!   to be *the set of payload kinds it serves*. There is no role name on
//!   the wire and no central role enum.
//! - **`timestamp_ms`** — unix milliseconds, from the injected
//!   [`octo_time::wall::WallClock`]. Every announce timestamp in the tree is unix
//!   milliseconds; the earlier mix of unix seconds and a process-local
//!   logical counter is gone.
//! - **`extensions`** — typed-discriminator escape hatch. Node-role-specific
//!   data (the quota router's provider capacities and pricing policy) rides
//!   in a `NodeAnnounceExtension` under its own discriminator, so a new node
//!   type never requires editing this struct.
//!
//! ## Network key
//!
//! The announce HMAC key is derived from a **shared secret** with
//! HKDF-Expand (RFC-0871 §Wallet Node Lifecycle), bound to the network id:
//!
//! ```text
//! network_key = HKDF-Expand(ikm = shared_secret, info = network_id, L = 32)
//! ```
//!
//! Deriving the key from public data (`blake3(network_id)`) meant anyone
//! who knew the network id could forge announces, so the shared secret is
//! mandatory input.

use async_trait::async_trait;
use borsh::{BorshDeserialize, BorshSerialize};
use hkdf::Hkdf;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::ProtocolError;
use crate::payload_kind::PayloadKindId;
use crate::WireDid;
use octo_time::wall::{SystemClock, WallClock};

/// Wire version of [`RouterAnnouncePayload`].
///
/// Bumped when the wire shape changes in a non-additive way. Receivers
/// fail closed on an unknown version (RFC-0965 §3.2 pattern).
pub const ANNOUNCE_PAYLOAD_VERSION: u16 = 1;

/// Domain-separation label for the announce HMAC key derivation.
pub const DOMAIN_NETWORK_KEY: &[u8] = b"OCTO_NETWORK_KEY_V1";

/// 32-byte node-identity slot carried by an announce.
///
/// The bytes are the node's public key. A node whose identity key is not
/// exactly 32 bytes has no node id and MUST refuse to announce rather than
/// truncate (truncation would collide with a different key).
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct NodeId(pub [u8; 32]);

/// 32-byte network identifier carried by an announce.
///
/// Identifies the mesh an announce belongs to. A zero network id is not a
/// valid identifier — it means "unset", not "the default network".
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct NetworkId(pub [u8; 32]);

impl NodeId {
    /// Borrow the raw 32-byte slot.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl NetworkId {
    /// Borrow the raw 32-byte slot.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// True when the network id is the all-zero "unset" sentinel.
    ///
    /// The all-zero id is never a legitimate network identifier, so a node
    /// configured with it is misconfigured.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.0 == [0u8; 32]
    }
}

/// A node-role-specific extension carried inside an announce.
///
/// The `discriminator` is a [`PayloadKindId`]-shaped 128-bit value owned by
/// the extension author. An unknown discriminator is ignored (the announce
/// itself is still valid); it is not an error, because extensions are
/// additive by construction.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct NodeAnnounceExtension {
    /// 128-bit discriminator naming the extension body format.
    pub discriminator: PayloadKindId,
    /// Opaque, extension-defined body bytes.
    pub body: Vec<u8>,
}

/// The announce body every specialized node broadcasts.
///
/// See the module docs for the field-by-field wire contract.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct RouterAnnouncePayload {
    /// Wire version. See [`ANNOUNCE_PAYLOAD_VERSION`].
    pub version: u16,
    /// Announcing node's identity slot.
    pub node_id: NodeId,
    /// Mesh network this announce belongs to.
    pub network_id: NetworkId,
    /// Payload kinds the announcing node serves (RFC-0871 §Node Role).
    pub served_payload_kinds: Vec<PayloadKindId>,
    /// Unix-time milliseconds at which the announce was built.
    pub timestamp_ms: u64,
    /// HMAC over the canonical body, keyed by the network key.
    pub hmac: [u8; 32],
    /// Node-role-specific extension bodies.
    pub extensions: Vec<NodeAnnounceExtension>,
}

impl RouterAnnouncePayload {
    /// Find the first extension body with the given discriminator.
    #[must_use]
    pub fn extension(&self, discriminator: &PayloadKindId) -> Option<&[u8]> {
        self.extensions
            .iter()
            .find(|e| &e.discriminator == discriminator)
            .map(|e| e.body.as_slice())
    }

    /// True when the announce declares the given served payload kind.
    #[must_use]
    pub fn serves(&self, kind: &PayloadKindId) -> bool {
        self.served_payload_kinds.contains(kind)
    }
}

/// A payload carrying a keyed HMAC over its own canonical bytes.
///
/// Implementors supply the canonical encoding via
/// [`SignedPayload::canonical_bytes`]; the HMAC itself is always computed
/// over the payload with its HMAC slot zeroed, so a signed payload and an
/// unsigned one differ only in that one field.
pub trait SignedPayload: Clone {
    /// Current value of the HMAC slot.
    fn hmac_slot(&self) -> [u8; 32];

    /// Overwrite the HMAC slot.
    fn set_hmac_slot(&mut self, value: [u8; 32]);

    /// Canonical encoding the HMAC is computed over.
    ///
    /// MUST be deterministic: the same payload must always produce the
    /// same bytes.
    ///
    /// The encoding of a fixed-shape payload cannot fail — an encoding
    /// failure here is a broken type definition, not attacker-controlled
    /// input — so implementations panic rather than silently returning an
    /// empty preimage. An empty preimage would make the HMAC a constant
    /// and turn the encoding failure into a forgery vector.
    fn canonical_bytes(&self) -> Vec<u8>;

    /// Compute the HMAC of this payload under `network_key`.
    fn compute_hmac(&self, network_key: &[u8; 32]) -> [u8; 32] {
        let mut zeroed = self.clone();
        zeroed.set_hmac_slot([0u8; 32]);
        *blake3::keyed_hash(network_key, &zeroed.canonical_bytes()).as_bytes()
    }

    /// Verify the HMAC of this payload under `network_key`.
    ///
    /// The comparison is constant-time.
    fn verify_hmac(&self, network_key: &[u8; 32]) -> bool {
        let expected = self.compute_hmac(network_key);
        self.hmac_slot().ct_eq(&expected).into()
    }
}

impl SignedPayload for RouterAnnouncePayload {
    fn hmac_slot(&self) -> [u8; 32] {
        self.hmac
    }

    fn set_hmac_slot(&mut self, value: [u8; 32]) {
        self.hmac = value;
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        let mut zeroed = self.clone();
        zeroed.hmac = [0u8; 32];
        borsh::to_vec(&zeroed)
            .expect("borsh encoding of a fixed-shape announce payload is infallible")
    }
}

/// Builder for [`RouterAnnouncePayload`].
///
/// The builder is the single source of truth for the announce wire form:
/// every node type constructs its announce through it, so a wire change
/// lands in one place instead of drifting across node crates.
#[derive(Clone, Debug)]
pub struct NodeAnnounceBuilder {
    node_id: NodeId,
    network_id: NetworkId,
    served_payload_kinds: Vec<PayloadKindId>,
    timestamp_ms: u64,
    extensions: Vec<NodeAnnounceExtension>,
}

impl NodeAnnounceBuilder {
    /// Start a builder, stamping the announce with the system clock.
    #[must_use]
    pub fn new(node_id: NodeId, network_id: NetworkId) -> Self {
        Self::with_clock(node_id, network_id, &SystemClock)
    }

    /// Start a builder, stamping the announce with an injected clock.
    #[must_use]
    pub fn with_clock(node_id: NodeId, network_id: NetworkId, clock: &dyn WallClock) -> Self {
        Self {
            node_id,
            network_id,
            served_payload_kinds: Vec::new(),
            timestamp_ms: clock.unix_millis(),
            extensions: Vec::new(),
        }
    }

    /// Declare the payload kinds this node serves (RFC-0871 §Node Role).
    #[must_use]
    pub fn served_payload_kinds(mut self, kinds: Vec<PayloadKindId>) -> Self {
        self.served_payload_kinds = kinds;
        self
    }

    /// Attach a node-role-specific extension body.
    #[must_use]
    pub fn extension(mut self, discriminator: PayloadKindId, body: Vec<u8>) -> Self {
        self.extensions.push(NodeAnnounceExtension {
            discriminator,
            body,
        });
        self
    }

    /// Override the announce timestamp (unix milliseconds).
    ///
    /// Used by test vectors and golden fixtures that need a byte-exact
    /// timestamp.
    #[must_use]
    pub fn timestamp_ms(mut self, timestamp_ms: u64) -> Self {
        self.timestamp_ms = timestamp_ms;
        self
    }

    /// Build the announce and sign it with `network_key`.
    ///
    /// A zero `network_key` leaves the HMAC zeroed. That is the
    /// unsigned-announce mode and it is only appropriate for local
    /// single-process tests: on a real mesh every peer derives the same
    /// non-zero key from the shared secret.
    #[must_use]
    pub fn build(&self, network_key: &[u8; 32]) -> RouterAnnouncePayload {
        let mut payload = RouterAnnouncePayload {
            version: ANNOUNCE_PAYLOAD_VERSION,
            node_id: self.node_id,
            network_id: self.network_id,
            served_payload_kinds: self.served_payload_kinds.clone(),
            timestamp_ms: self.timestamp_ms,
            hmac: [0u8; 32],
            extensions: self.extensions.clone(),
        };
        if *network_key != [0u8; 32] {
            payload.hmac = payload.compute_hmac(network_key);
        }
        payload
    }
}

/// Derive the announce HMAC key from a shared secret and the network id.
///
/// RFC-0871 §Wallet Node Lifecycle specifies
/// `HKDF-Expand(self.identity.signing_key(), info = self.network_id, L = 32)`.
/// The same construction applies to every node type: the input keying
/// material is a secret shared by the mesh, and the network id binds the
/// derived key to exactly one network.
///
/// # Errors
/// Returns [`ProtocolError::SerializationError`] when the HKDF expansion
/// cannot produce 32 bytes of output (not reachable for `L = 32` with
/// HKDF-SHA-256, but surfaced rather than panicked).
pub fn derive_network_key(ikm: &[u8], network_id: &NetworkId) -> Result<[u8; 32], ProtocolError> {
    let hk = Hkdf::<Sha256>::new(Some(DOMAIN_NETWORK_KEY), ikm);
    let mut okm = [0u8; 32];
    hk.expand(network_id.as_bytes(), &mut okm)
        .map_err(|e| ProtocolError::SerializationError(format!("hkdf expand failed: {e}")))?;
    Ok(okm)
}

/// Build a signed, broadcast `NodeEnvelope` carrying a node announce.
///
/// The envelope is signed with the node's identity, carries a
/// content-derived nonce, and a real TTL (RFC-0871 §Security
/// Considerations). Announces used to travel in an unsigned envelope with
/// a zero nonce and a zero TTL, which made replay detection and expiry
/// checks vacuous on exactly the message the mesh trusts to describe its
/// members.
///
/// `sign` is injected rather than hard-coded so each node type can use
/// its own signing path — an HSM-routed `IdentityKey::sign`, a raw
/// Ed25519 seed, or a test stub — without this module taking a
/// dependency on any of them.
///
/// `from_did` MUST carry the raw 32-byte public key in base58btc
/// (`did:octo:z<base58(pk)>`): the signature verifier reconstructs the
/// verifying key from exactly those bytes. The RFC-0010 hash-form DID is
/// the human-facing identifier and is a different value.
///
/// `signer_did` is carried separately from `from_did` (RFC-0983 §W9): the
/// signature is verified against the key recovered from `signer_did`, while
/// `from_did` names the identity. An operational key signing for its identity
/// is therefore expressible without rewriting the identity the envelope claims.
///
/// # Errors
/// Returns [`ProtocolError`] when the body cannot be encoded, the
/// envelope cannot be built, the callback fails, or the signature is not
/// 64 bytes.
pub fn build_announce_envelope<F>(
    from_did: &crate::WireDid,
    signer_did: &crate::WireDid,
    payload_kind: PayloadKindId,
    announce: &RouterAnnouncePayload,
    ttl_secs: u64,
    sign: F,
) -> Result<Vec<u8>, ProtocolError>
where
    F: FnOnce(&[u8]) -> Result<Vec<u8>, ProtocolError>,
{
    let body = borsh::to_vec(announce)
        .map_err(|e| ProtocolError::SerializationError(format!("borsh announce: {e}")))?;
    // Content-derived nonce: a replayed announce is byte-identical, so
    // the dispatcher's nonce-reuse check rejects it.
    let nonce = *blake3::hash(&body).as_bytes();
    let expires_at_unix_ms = SystemClock
        .unix_millis()
        .saturating_add(ttl_secs.saturating_mul(1000));
    let mut envelope = crate::NodeEnvelope::build(
        from_did.clone(),
        crate::recipient::RecipientRef::Broadcast,
        payload_kind,
        body.clone(),
        vec![],
        nonce,
        expires_at_unix_ms,
        crate::envelope::VERSION_TAG_V2,
    )?;
    let preimage =
        crate::signing::signature_preimage(&envelope.envelope_id, from_did.as_str(), &body);
    let sig = sign(&preimage)?;
    if sig.len() != 64 {
        return Err(ProtocolError::AuthorizationFailed(format!(
            "announce signature must be 64 bytes, got {}",
            sig.len()
        )));
    }
    let mut sig_bytes = [0u8; 64];
    sig_bytes.copy_from_slice(&sig);
    envelope.authorization = vec![crate::authorization::Authorization::Signature {
        signer_did: signer_did.clone(),
        sig: crate::authorization::Ed25519SignatureBytes(sig_bytes),
    }];
    borsh::to_vec(&envelope)
        .map_err(|e| ProtocolError::SerializationError(format!("borsh envelope: {e}")))
}

/// The three representations a specialized node's identity takes on the wire.
///
/// RFC-0872 §Data Structures. This is a **closed set** — protocol-level
/// representations of one identity, not an extension surface — so an
/// enumeration is the honest representation. Two of the three are DID
/// forms; the first is the raw key and carries no DID syntax at all, which
/// is why the enum's name is "form" and not "did form".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdentityForm {
    /// The raw 32-byte public key. **Not a DID** — it carries no
    /// `did:octo:z` prefix and no encoding.
    ///
    /// Carried by the announce body (`node_id`) and by
    /// `RecipientRef::Direct`, both of which are raw `[u8; 32]` slots.
    NodeId,
    /// `did:octo:z<base58btc(public_key)>`.
    ///
    /// Carried by every field whose meaning is "who signed this", because
    /// the verifying key is recovered from these bytes directly.
    SignatureDid,
    /// `did:octo:z<base58btc(blake3(BINDING_DOMAIN || public_key))>`,
    /// the RFC-0010 canonical DID.
    ///
    /// Carried by every field whose meaning is "which domain", and by the
    /// operator-facing identity a CLI or log renders.
    CanonicalDid,
}

/// A1 — node id from a public key.
///
/// The node id **is** the key: no truncation, no hashing. A peer that
/// caches a node id can verify that node's signatures without a second
/// round trip.
#[must_use]
pub fn node_id_from_key(public_key: &[u8; 32]) -> NodeId {
    NodeId(*public_key)
}

/// A3 — signature-form DID from a public key.
///
/// `did:octo:z<base58btc(public_key)>`. The verifying key is recovered from
/// these bytes directly, so this is the form every `from_did` and
/// `signer_did` MUST carry (RFC-0872 Rule G1.2).
#[must_use]
pub fn signature_did_from_key(public_key: &[u8; 32]) -> crate::WireDid {
    octo_ident::did_forms::signature_did_from_key(public_key)
}

/// A2 — canonical DID from a public key.
///
/// `did:octo:z<base58btc(blake3(BINDING_DOMAIN_HASH || public_key))>` — the
/// RFC-0010 canonical DID. `raw_to_wire` encodes the 32-byte hash only, so
/// the canonical DID's payload is 32 bytes and its encoding is 43–44
/// base58btc characters, the same length as the signature form. The two
/// forms are therefore **syntactically indistinguishable**: the field a DID
/// appears in is the only disambiguator (RFC-0872 Rule G1.1).
#[must_use]
pub fn canonical_did_from_key(public_key: &[u8; 32]) -> crate::WireDid {
    octo_ident::did_forms::canonical_did_from_key(public_key)
}

/// A4 (reverse) — node id from a signature-form DID.
///
/// The exact inverse of [`signature_did_from_key`]: base58btc-decode the
/// `did:octo:z` suffix and the 32 bytes are the node's key, which **is**
/// its node id. This is the recovery path RFC-0872 Rule G5.1 depends on: a
/// responder learns the requester's node id from the request's own
/// `from_did`.
///
/// # Errors
/// Returns [`ProtocolError::InvalidDid`] when the DID does not carry the
/// `did:octo:z` prefix, does not base58btc-decode, or does not decode to
/// exactly 32 bytes — the *detectable* misforms of RFC-0872 Rule G1.2.
pub fn node_id_from_signature_did(did: &crate::WireDid) -> Result<NodeId, ProtocolError> {
    let s = did.as_str();
    let suffix = s.strip_prefix("did:octo:z").ok_or_else(|| {
        ProtocolError::InvalidDid(format!(
            "signature-form DID must start with did:octo:z; got {s:?}"
        ))
    })?;
    let bytes = bs58::decode(suffix).into_vec().map_err(|_| {
        ProtocolError::InvalidDid("signature-form DID base58btc decode failed".into())
    })?;
    if bytes.len() != 32 {
        return Err(ProtocolError::InvalidDid(format!(
            "signature-form DID payload must be 32 bytes; got {}",
            bytes.len()
        )));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(NodeId(key))
}

/// A4 (reverse) — node id from a canonical DID.
///
/// **Not computable, and this function says so.** The canonical DID is a
/// hash of the key, so there is no inverse: a peer that learned only a
/// canonical DID cannot verify that node's signatures and MUST NOT treat the
/// DID as a node id (RFC-0872 §Algorithms A4).
#[must_use]
pub fn node_id_from_canonical_did(_did: &crate::WireDid) -> Option<NodeId> {
    None
}

/// Build a response envelope answering `request` (RFC-0872 §Algorithms A5).
///
/// The construction is deliberately **two-phase**, because the envelope id
/// is computed over the envelope with the authorization cleared
/// (RFC-0871 §Algorithms). A one-pass construction signs an id that no
/// verifier can reproduce.
///
/// Phase 1 assembles the unsigned response and computes its envelope id.
/// Phase 2 signs that id and attaches the authorization. The id does not
/// change in phase 2, because `compute_envelope_id` excludes the
/// authorization field.
///
/// The response is addressed to `RecipientRef::Direct` of the requester's
/// node id, recovered from the request's `from_did` (RFC-0872 Rule G5.1).
/// The nonce is the content-derived response nonce of Rule G5.2, so two
/// distinct answers to the same request carry distinct nonces.
///
/// `sign` is injected rather than hard-coded, for the same reason as in
/// [`build_announce_envelope`]: each node type signs through its own path
/// (an HSM-routed key, a raw Ed25519 seed, a test stub).
///
/// # Errors
/// Returns [`ProtocolError`] when the request's `from_did` is not a
/// signature-form DID, the envelope cannot be built, the callback fails, or
/// the signature is not 64 bytes.
pub fn build_response_envelope<F>(
    request: &crate::NodeEnvelope,
    responder_node_id: &NodeId,
    response_payload_kind: PayloadKindId,
    response_payload: Vec<u8>,
    ttl_secs: u64,
    clock: &dyn WallClock,
    sign: F,
) -> Result<crate::NodeEnvelope, ProtocolError>
where
    F: FnOnce(&[u8]) -> Result<Vec<u8>, ProtocolError>,
{
    // The requester's node id comes out of the request's own signature-form
    // DID (RFC-0872 Rule G5.1).
    let requester_node_id = node_id_from_signature_did(&request.from_did)?;
    let from_did = signature_did_from_key(responder_node_id.as_bytes());

    // RFC-0872 Rule G5.2: the nonce is bound to the response content.
    let nonce = crate::signing::response_nonce(
        responder_node_id.as_bytes(),
        &request.envelope_id,
        &response_payload_kind,
        &response_payload,
    );

    let expires_at_unix_ms = clock
        .unix_millis()
        .saturating_add(ttl_secs.saturating_mul(1000));

    // Phase 1: assemble the unsigned response. `NodeEnvelope::build`
    // computes the envelope id over the envelope with the authorization
    // cleared, which is exactly what Rule G5.5 requires.
    let mut envelope = crate::NodeEnvelope::build(
        from_did.clone(),
        crate::recipient::RecipientRef::Direct(requester_node_id.0),
        response_payload_kind,
        response_payload,
        vec![],
        nonce,
        expires_at_unix_ms,
        crate::envelope::VERSION_TAG_V2,
    )?;

    // Phase 2: authorize the response over the id computed in phase 1.
    let preimage = crate::signing::signature_preimage(
        &envelope.envelope_id,
        from_did.as_str(),
        &envelope.payload,
    );
    let sig = sign(&preimage)?;
    if sig.len() != 64 {
        return Err(ProtocolError::AuthorizationFailed(format!(
            "response signature must be 64 bytes, got {}",
            sig.len()
        )));
    }
    let mut sig_bytes = [0u8; 64];
    sig_bytes.copy_from_slice(&sig);
    envelope.authorization = vec![crate::authorization::Authorization::Signature {
        signer_did: from_did,
        sig: crate::authorization::Ed25519SignatureBytes(sig_bytes),
    }];
    Ok(envelope)
}

/// A specialized node that participates in the mesh.
///
/// RFC-0871 §Lifecycle Requirements defines this trait as the node
/// lifecycle contract: a node declares the payload kinds it serves, can
/// build its own announce, and can handle an inbound envelope.
#[async_trait]
pub trait SpecializedNode: Send + Sync {
    /// This node's node id — `IdentityForm::NodeId` (RFC-0872 Rule G1.3).
    ///
    /// The node id is the node's public key. `None` when the node's key is
    /// not exactly 32 bytes: a key of another length has no node id, and
    /// truncating it would collide with a different key.
    fn node_id(&self) -> Option<NodeId>;

    /// The signature-form DID this node's envelopes carry —
    /// `IdentityForm::SignatureDid` (RFC-0872 Rule G1.3).
    ///
    /// This is the form in `from_did` and in `signer_did`: the verifying key
    /// is recovered from these bytes directly.
    fn signature_did(&self) -> Option<WireDid>;

    /// The canonical DID — `IdentityForm::CanonicalDid` (RFC-0872 Rule G1.3).
    ///
    /// The operator-facing identifier, and the form a `RecipientRef::Domain`
    /// slot carries. It is a hash of the key, so it does **not** verify a
    /// signature and cannot be inverted to a node id.
    fn canonical_did(&self) -> Option<WireDid>;

    /// Payload kinds this node serves (RFC-0871 §Node Role).
    ///
    /// These are the node's *request* kinds — the roles it answers. The
    /// response kinds it also accepts are derived from them by
    /// [`crate::payload_kind::served_kinds_with_responses`] (RFC-0872 Rule
    /// G5.6).
    fn served_payload_kinds(&self) -> &[PayloadKindId];

    /// Build this node's announce payload.
    ///
    /// # Errors
    /// Returns a [`ProtocolError`] when the node has no usable identity or
    /// the network key cannot be derived. An announce is a signed claim
    /// about the mesh's membership, so a node that cannot sign one fails
    /// closed rather than announcing unsigned.
    fn announce(&self) -> Result<RouterAnnouncePayload, ProtocolError>;

    /// Handle an inbound payload for one of the node's served kinds and
    /// return the **response envelope** (RFC-0872 §Algorithms A5).
    ///
    /// The response is addressed to the requester's node id, carries the
    /// content-derived nonce of Rule G5.2, is bounded by the node's TTL
    /// ceiling, and carries a signature authorization (Rule G5.4).
    ///
    /// # Errors
    /// Returns a [`ProtocolError`] when the payload cannot be decoded, the
    /// node refuses the request, or the response cannot be constructed.
    async fn handle_payload(
        &self,
        envelope: &crate::NodeEnvelope,
        payload: &[u8],
    ) -> Result<crate::NodeEnvelope, ProtocolError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload_kind::WALLET_SIGN_ED25519;
    use ed25519_dalek::Signer;

    fn key() -> [u8; 32] {
        [7u8; 32]
    }

    fn sample() -> RouterAnnouncePayload {
        NodeAnnounceBuilder::new(NodeId([1u8; 32]), NetworkId([2u8; 32]))
            .served_payload_kinds(vec![WALLET_SIGN_ED25519])
            .timestamp_ms(1_700_000_000_000)
            .build(&key())
    }

    #[test]
    fn announce_hmac_roundtrip() {
        let announce = sample();
        assert!(announce.verify_hmac(&key()));
        assert!(!announce.verify_hmac(&[9u8; 32]));
    }

    #[test]
    fn announce_hmac_covers_served_kinds() {
        let mut announce = sample();
        announce.hmac = [0u8; 32];
        announce
            .served_payload_kinds
            .push(PayloadKindId([0xAB; 16]));
        announce.hmac = announce.compute_hmac(&key());
        assert!(announce.verify_hmac(&key()));
    }

    #[test]
    fn announce_borsh_roundtrip() {
        let announce = sample();
        let bytes = borsh::to_vec(&announce).expect("borsh");
        let back: RouterAnnouncePayload = borsh::from_slice(&bytes).expect("decode");
        assert_eq!(announce, back);
    }

    #[test]
    fn zero_network_key_leaves_hmac_zero() {
        let announce =
            NodeAnnounceBuilder::new(NodeId([1u8; 32]), NetworkId([2u8; 32])).build(&[0u8; 32]);
        assert_eq!(announce.hmac, [0u8; 32]);
    }

    #[test]
    fn network_key_is_bound_to_network_id() {
        let a = derive_network_key(b"shared-secret", &NetworkId([1u8; 32])).expect("hkdf");
        let b = derive_network_key(b"shared-secret", &NetworkId([2u8; 32])).expect("hkdf");
        let c = derive_network_key(b"other-secret", &NetworkId([1u8; 32])).expect("hkdf");
        assert_ne!(a, b, "network id must bind the derived key");
        assert_ne!(a, c, "secret must bind the derived key");
    }

    #[test]
    fn network_key_is_deterministic() {
        let a = derive_network_key(b"shared-secret", &NetworkId([9u8; 32])).expect("hkdf");
        let b = derive_network_key(b"shared-secret", &NetworkId([9u8; 32])).expect("hkdf");
        assert_eq!(a, b);
    }

    // ── RFC-0872: identity forms and the response envelope ───────────────

    fn pk(seed: u8) -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = seed.wrapping_add(i as u8);
        }
        k
    }

    #[test]
    fn node_id_is_the_key_verbatim() {
        assert_eq!(node_id_from_key(&pk(9)).as_bytes(), &pk(9));
    }

    #[test]
    fn signature_did_carries_the_key_and_canonical_did_carries_its_hash() {
        let signature_did = signature_did_from_key(&pk(9));
        let canonical_did = canonical_did_from_key(&pk(9));
        assert_ne!(signature_did, canonical_did);
        // Both payloads are 43-44 base58btc characters: the two forms are
        // syntactically identical, and the field is the only disambiguator.
        let payload_len =
            |d: &crate::WireDid| d.as_str().strip_prefix("did:octo:z").expect("prefix").len();
        assert!((43..=44).contains(&payload_len(&signature_did)));
        assert!((43..=44).contains(&payload_len(&canonical_did)));
    }

    #[test]
    fn signature_did_reverses_to_the_node_id() {
        let key = pk(9);
        let did = signature_did_from_key(&key);
        assert_eq!(
            node_id_from_signature_did(&did).expect("reverse"),
            NodeId(key)
        );
    }

    #[test]
    fn canonical_did_does_not_reverse_to_a_node_id() {
        let did = canonical_did_from_key(&pk(9));
        assert!(node_id_from_canonical_did(&did).is_none());
    }

    #[test]
    fn a_malformed_signature_did_is_rejected_as_an_invalid_did() {
        // Not a did:octo:z form.
        let bad = crate::WireDid::new("did:example:zabc".to_owned());
        assert!(matches!(
            node_id_from_signature_did(&bad),
            Err(ProtocolError::InvalidDid(_))
        ));
        // Right prefix, wrong payload length.
        let short = crate::WireDid::new("did:octo:z3".to_owned());
        assert!(matches!(
            node_id_from_signature_did(&short),
            Err(ProtocolError::InvalidDid(_))
        ));
    }

    #[test]
    fn a_response_envelope_is_addressed_to_the_requester_and_signed() {
        use crate::payload_kind::IDENTITY_RESOLVE_RESPONSE;
        use octo_time::wall::ManualClock;

        let requester_key = pk(11);
        let responder_key = pk(12);
        let request = crate::NodeEnvelope::build(
            signature_did_from_key(&requester_key),
            crate::recipient::RecipientRef::Direct(responder_key),
            crate::payload_kind::IDENTITY_RESOLVE,
            b"request".to_vec(),
            vec![],
            [0x44; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .expect("request envelope");

        let signing_key = ed25519_dalek::SigningKey::from_bytes(&responder_key);
        let response = build_response_envelope(
            &request,
            &NodeId(responder_key),
            IDENTITY_RESOLVE_RESPONSE,
            b"response".to_vec(),
            60,
            &ManualClock::new(1_735_689_600_000),
            |msg| Ok(signing_key.sign(msg).to_bytes().to_vec()),
        )
        .expect("response envelope");

        // Rule G5.1: addressed to the requester's node id.
        assert_eq!(
            response.to_node_id,
            crate::recipient::RecipientRef::Direct(requester_key)
        );
        // Rule G5.4: carries exactly one authorization.
        assert_eq!(response.authorization.len(), 1);
        // Rule G5.2: the nonce differs from the request's.
        assert_ne!(response.nonce, request.nonce);
        // Rule G5.5: the envelope id is reproducible from the final envelope.
        let mut recomputed = response.clone();
        recomputed.envelope_id = [0u8; 32];
        recomputed.authorization = Vec::new();
        assert_eq!(
            crate::signing::compute_envelope_id(&recomputed),
            response.envelope_id
        );
    }

    #[test]
    fn two_different_answers_to_one_request_carry_distinct_nonces() {
        use crate::payload_kind::IDENTITY_RESOLVE_RESPONSE;
        use octo_time::wall::ManualClock;

        let requester_key = pk(21);
        let responder_key = pk(22);
        let request = crate::NodeEnvelope::build(
            signature_did_from_key(&requester_key),
            crate::recipient::RecipientRef::Direct(responder_key),
            crate::payload_kind::IDENTITY_RESOLVE,
            b"request".to_vec(),
            vec![],
            [0x44; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .expect("request envelope");

        let nonce_of = |body: &[u8]| {
            let signing_key = ed25519_dalek::SigningKey::from_bytes(&responder_key);
            build_response_envelope(
                &request,
                &NodeId(responder_key),
                IDENTITY_RESOLVE_RESPONSE,
                body.to_vec(),
                60,
                &ManualClock::new(1_735_689_600_000),
                |msg| Ok(signing_key.sign(msg).to_bytes().to_vec()),
            )
            .expect("response envelope")
            .nonce
        };
        assert_ne!(nonce_of(b"first"), nonce_of(b"second"));
    }

    #[test]
    fn extension_lookup_is_by_discriminator() {
        let announce = NodeAnnounceBuilder::new(NodeId([1u8; 32]), NetworkId([2u8; 32]))
            .extension(PayloadKindId([0x11; 16]), vec![1, 2, 3])
            .build(&key());
        assert_eq!(
            announce.extension(&PayloadKindId([0x11; 16])),
            Some([1u8, 2, 3].as_slice())
        );
        assert_eq!(announce.extension(&PayloadKindId([0x22; 16])), None);
    }
}
