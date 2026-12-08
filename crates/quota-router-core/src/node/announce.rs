//! Quota-router announce payload, pricing policy, and the router-namespaced
//! announce extension (RFC-0871 §Node Role, RFC-0870 §NodeEnvelope Adoption).
//!
//! The announce **wire contract** lives in the Layer-1 substrate
//! (`octo_protocol::node`); this module owns the *router business data* the
//! announce carries: provider capacities and the paid-query pricing policy.
//!
//! ## Why an extension
//!
//! The announce body is a generic, versioned, borsh-encoded envelope that
//! every node type speaks. Router-specific data (capacities, pricing) rides
//! in a typed-discriminator [`RouterAnnounceExtension`] rather than as a
//! field on the shared payload. A new node type therefore adds an
//! extension, not a field — the shared substrate stays unchanged
//! (extension-over-enumeration).
//!
//! ## Why `Dqa` and `MacaroonId`
//!
//! Amount-bearing fields use the canonical `octo_determin::Dqa` decimal
//! type rather than a bare `u128`: a bare integer cannot express scale,
//! so two peers can disagree about the price of the same query. Payment
//! capability ids use the `MacaroonId` alias from the macaroon substrate
//! rather than an inline `[u8; 16]`, so the type says what it is.

use octo_cap_macaroon::MacaroonId;
use octo_determin::Dqa;
use octo_protocol::node::{NetworkId, NodeAnnounceBuilder, NodeId};
pub use octo_protocol::node::{RouterAnnouncePayload, SignedPayload};
use octo_protocol::payload_kind::{
    PayloadKindId, QUOTA_CAPACITY_GOSSIP, QUOTA_CAPACITY_REQUEST, QUOTA_FORWARD_REQUEST,
};
use octo_time::wall::WallClock;

use super::provider::{ProviderCapacity, RouterNodeId};

/// The payload kind a quota-router announce travels under.
///
/// RFC-0871 §Node Role: the announce has its own payload kind, distinct
/// from the router *service* kinds it advertises.
pub const ROUTER_ANNOUNCE_PAYLOAD_KIND: PayloadKindId =
    octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE;

/// Discriminator for the quota-router announce extension body.
///
/// 128-bit value owned by the quota-router node type, in the RFC-allocated
/// namespace. An extension discriminator is a plain 128-bit value (the
/// same shape as `Authorization::Raw`'s discriminator), not a payload
/// kind — it names a body format, not a message.
pub const ROUTER_ANNOUNCE_EXTENSION: [u8; 16] = [
    0x00, 0x09, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0,
];

/// Payload kinds the quota router serves.
///
/// RFC-0871 §Node Role: a node's role IS the set of payload kinds it
/// serves. The announce kind itself is not a served kind — it is how the
/// announce travels.
pub const ROUTER_SERVED_PAYLOAD_KINDS: &[PayloadKindId] = &[
    QUOTA_CAPACITY_GOSSIP,
    QUOTA_CAPACITY_REQUEST,
    QUOTA_FORWARD_REQUEST,
];

/// Paid-query pricing policy advertised by a router node.
///
/// Attached to the router announce extension so wallets can construct
/// `PaymentCaveat` chains matching the announced drain rate.
#[derive(Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize)]
pub struct PricingPolicy {
    /// Cost of a single query at this router, in canonical decimal form.
    ///
    /// `Dqa` carries the value *and* its scale, so a peer cannot
    /// misinterpret `1000` as `1000 × 10^-6`. A zero scale means whole
    /// units.
    pub drain_per_query: Dqa,
    /// Macaroon root-ids the router accepts as payment; empty =
    /// rate-limit only (no paid-query gating).
    pub accepted_payment_capabilities: Vec<MacaroonId>,
    /// Optional settlement recipient, as a typed DID.
    ///
    /// Typed rather than a loose `String`: a recipient that is not a
    /// well-formed DID is not a recipient, and a `String` field would
    /// push that check onto every consumer instead of failing at the
    /// wire boundary.
    pub settlement_recipient: Option<octo_protocol::WireDid>,
}

impl Default for PricingPolicy {
    fn default() -> Self {
        Self {
            drain_per_query: octo_determin::dqa::CANONICAL_ZERO,
            accepted_payment_capabilities: Vec::new(),
            settlement_recipient: None,
        }
    }
}

/// Router-specific announce extension body.
///
/// Carries the provider inventory and the pricing policy. The body is
/// borsh-encoded (the announce codec) and is only meaningful to a peer
/// that knows the [`ROUTER_ANNOUNCE_EXTENSION`] discriminator.
#[derive(Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize)]
pub struct RouterAnnounceExtension {
    /// Model names this router can serve.
    pub supported_models: Vec<String>,
    /// Provider inventory backing this router.
    pub capacities: Vec<ProviderCapacity>,
    /// Optional paid-query pricing policy.
    pub pricing_policy: Option<PricingPolicy>,
}

impl RouterAnnounceExtension {
    /// Encode the extension body for the announce wire form.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("borsh encoding of a fixed-shape extension body is infallible")
    }

    /// Decode an extension body.
    ///
    /// # Errors
    /// Returns `Err` when the body is not a valid borsh-encoded router
    /// extension.
    pub fn decode(bytes: &[u8]) -> Result<Self, borsh::io::Error> {
        borsh::from_slice(bytes)
    }
}

/// Builder for the quota router's announce.
///
/// Wraps the Layer-1 [`NodeAnnounceBuilder`] and attaches the router
/// extension. Every router announce is built here so the wire form has a
/// single source of truth.
#[derive(Clone, Debug)]
pub struct RouterAnnounceBuilder {
    inner: NodeAnnounceBuilder,
    supported_models: Vec<String>,
    capacities: Vec<ProviderCapacity>,
    pricing_policy: Option<PricingPolicy>,
}

impl RouterAnnounceBuilder {
    /// Start a router announce.
    #[must_use]
    pub fn new(node_id: RouterNodeId, network_id: NetworkId) -> Self {
        Self {
            inner: NodeAnnounceBuilder::new(node_id, network_id)
                .served_payload_kinds(ROUTER_SERVED_PAYLOAD_KINDS.to_vec()),
            supported_models: Vec::new(),
            capacities: Vec::new(),
            pricing_policy: None,
        }
    }

    /// Set the supported-models list.
    #[must_use]
    pub fn supported_models(mut self, models: Vec<String>) -> Self {
        self.supported_models = models;
        self
    }

    /// Set the provider capacities list.
    #[must_use]
    pub fn capacities(mut self, capacities: Vec<ProviderCapacity>) -> Self {
        self.capacities = capacities;
        self
    }

    /// Set the pricing policy.
    #[must_use]
    pub fn pricing_policy(mut self, policy: Option<PricingPolicy>) -> Self {
        self.pricing_policy = policy;
        self
    }

    /// Override the announce timestamp (unix milliseconds).
    #[must_use]
    pub fn timestamp_ms(mut self, timestamp_ms: u64) -> Self {
        self.inner = self.inner.timestamp_ms(timestamp_ms);
        self
    }

    /// Build the announce payload and sign it with `network_key`.
    #[must_use]
    pub fn build(&self, network_key: &[u8; 32]) -> RouterAnnouncePayload {
        let extension = RouterAnnounceExtension {
            supported_models: self.supported_models.clone(),
            capacities: self.capacities.clone(),
            pricing_policy: self.pricing_policy.clone(),
        };
        self.inner
            .clone()
            .extension(
                PayloadKindId::from_bytes(ROUTER_ANNOUNCE_EXTENSION),
                extension.encode(),
            )
            .build(network_key)
    }
}

/// Build a signed, broadcast `NodeEnvelope` carrying an announce.
///
/// The envelope is signed with the node's identity key, carries a
/// content-derived nonce, and a real TTL (RFC-0871 §Security
/// Considerations). Announces used to travel in an unsigned envelope with
/// a zero nonce and a zero TTL, which made replay detection and
/// expiry checks vacuous on exactly the message the mesh trusts to
/// describe its members.
///
/// # Errors
/// Returns [`octo_protocol::error::ProtocolError`] when the envelope
/// cannot be built or encoded.
pub fn build_announce_envelope(
    identity_key: &[u8; 32],
    network_id: &NetworkId,
    payload_kind: &PayloadKindId,
    announce: &RouterAnnouncePayload,
    ttl_secs: u64,
) -> Result<Vec<u8>, octo_protocol::error::ProtocolError> {
    let body = borsh::to_vec(announce).map_err(|e| {
        octo_protocol::error::ProtocolError::SerializationError(format!("borsh announce: {e}"))
    })?;
    let envelope = super::envelope_v2::wrap_outbound_envelope(
        identity_key,
        network_id,
        *payload_kind,
        body,
        ttl_secs,
        octo_time::wall::SystemClock.unix_millis(),
    )?;
    Ok(envelope)
}
/// Extract the router extension from an announce payload.
///
/// # Errors
/// Returns `Err` when the announce carries no router extension or the
/// extension body does not decode.
pub fn router_extension(
    announce: &RouterAnnouncePayload,
) -> Result<RouterAnnounceExtension, borsh::io::Error> {
    let body = announce
        .extension(&PayloadKindId::from_bytes(ROUTER_ANNOUNCE_EXTENSION))
        .ok_or_else(|| {
            borsh::io::Error::new(
                borsh::io::ErrorKind::InvalidData,
                "announce carries no router extension",
            )
        })?;
    RouterAnnounceExtension::decode(body)
}

/// Build a router announce from a node id + network id.
///
/// Convenience for callers that do not need the full builder surface.
#[must_use]
pub fn build_router_announce(
    node_id: NodeId,
    network_id: NetworkId,
    network_key: &[u8; 32],
) -> RouterAnnouncePayload {
    RouterAnnounceBuilder::new(node_id, network_id).build(network_key)
}

/// Withdrawal notice: a node is leaving the mesh.
///
/// Travels under the router-withdraw payload kind. The body keeps the
/// legacy bincode wire form (RFC-0870 §NodeEnvelope Adoption) — the
/// announce was the payload whose codec was genuinely ambiguous, and the
/// withdraw body has had exactly one codec since it was introduced.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RouterWithdrawPayload {
    /// Node that is withdrawing.
    pub node_id: RouterNodeId,
    /// Why the node is withdrawing.
    pub reason: WithdrawReason,
    /// Unix-time milliseconds at which the withdrawal was issued.
    pub timestamp_ms: u64,
    /// HMAC over the canonical body, keyed by the network key.
    pub hmac: [u8; 32],
}

/// Reason a node gives for withdrawing from the mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WithdrawReason {
    /// Planned, orderly shutdown.
    Graceful,
    /// Temporary unavailability.
    Maintenance,
    /// Permanent removal.
    Decommissioned,
}

impl SignedPayload for RouterWithdrawPayload {
    fn hmac_slot(&self) -> [u8; 32] {
        self.hmac
    }

    fn set_hmac_slot(&mut self, value: [u8; 32]) {
        self.hmac = value;
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        bincode::serialize(self).expect("bincode encoding of a fixed-shape payload is infallible")
    }
}

impl SignedPayload for super::gossip::CapacityGossipPayload {
    fn hmac_slot(&self) -> [u8; 32] {
        self.hmac
    }

    fn set_hmac_slot(&mut self, value: [u8; 32]) {
        self.hmac = value;
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        bincode::serialize(self).expect("bincode encoding of a fixed-shape payload is infallible")
    }
}

// `ForwardRequestPayload` lives in `forward.rs` to avoid a cyclic import
// (forward depends on provider, and announce also depends on provider).
// The impl is registered here so the `SignedPayload` trait surface stays
// in one module.
impl SignedPayload for super::forward::ForwardRequestPayload {
    fn hmac_slot(&self) -> [u8; 32] {
        self.hmac
    }

    fn set_hmac_slot(&mut self, value: [u8; 32]) {
        self.hmac = value;
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        bincode::serialize(self).expect("bincode encoding of a fixed-shape payload is infallible")
    }
}
