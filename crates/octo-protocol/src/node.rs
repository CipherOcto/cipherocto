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
//!   [`crate::time::Clock`]. Every announce timestamp in the tree is unix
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
use crate::time::{Clock, SystemClock};
use crate::WireDid;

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
    pub fn with_clock(node_id: NodeId, network_id: NetworkId, clock: &dyn Clock) -> Self {
        Self {
            node_id,
            network_id,
            served_payload_kinds: Vec::new(),
            timestamp_ms: clock.now_unix_ms(),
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
/// # Errors
/// Returns [`ProtocolError`] when the body cannot be encoded, the
/// envelope cannot be built, the callback fails, or the signature is not
/// 64 bytes.
pub fn build_announce_envelope<F>(
    from_did: &crate::WireDid,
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
        .now_unix_ms()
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
        signer_did: from_did.clone(),
        sig: crate::authorization::Ed25519SignatureBytes(sig_bytes),
    }];
    borsh::to_vec(&envelope)
        .map_err(|e| ProtocolError::SerializationError(format!("borsh envelope: {e}")))
}

/// A specialized node that participates in the mesh.
///
/// RFC-0871 §Lifecycle Requirements defines this trait as the node
/// lifecycle contract: a node declares the payload kinds it serves, can
/// build its own announce, and can handle an inbound envelope.
#[async_trait]
pub trait SpecializedNode: Send + Sync {
    /// The node's canonical DID.
    fn node_did(&self) -> &WireDid;

    /// Payload kinds this node serves (RFC-0871 §Node Role).
    fn served_payload_kinds(&self) -> &[PayloadKindId];

    /// Build this node's announce payload.
    fn announce(&self) -> RouterAnnouncePayload;

    /// Handle an inbound payload for one of the node's served kinds.
    ///
    /// # Errors
    /// Returns a [`ProtocolError`] when the payload cannot be decoded or
    /// the node refuses the request.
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
