//! Reputation-anchor specialized-node adapter (RFC-0871 §Roles and
//! Authorities, mission 0871c-reputation-anchor-node).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-ident`) and registers as a `NetworkReceiver` via the Layer D
//! transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871c-reputation-anchor-node (RFC-0871 Phase 3)
//!
//! `ReputationAnchorNode` advertises the Phase 3 MVP payload kind
//! `REPUTATION_ANCHOR_QUERY` (UUID
//! `0x0009:0004:0000:0000:0000:0000:0000:0001`). The handler validates a
//! canonical DID via `octo_ident::CanonicalCodec::parse(s, false)` and
//! then refuses: this node holds no RFC-0968 `ReputationRegistry`, so it
//! cannot report a score. A zero would be a claim about the subject.
//!
//! The full RFC-0968 / RFC-0955-R1 reputation surface
//! (`REPUTATION_QUERY`, `REPUTATION_UPDATE`, `REPUTATION_ANCHOR`)
//! lands in mission 0968a-reputation-anchoring follow-on once the
//! reputation registry substrate + anchoring substrate are production-ready.
//!
//! ## Replay + authorization
//!
//! All inbound envelopes route through `octo_protocol::ReferenceDispatcher`
//! and its **acceptance check set** (RFC-0875 Rule G5.9): the wire version,
//! the `from_did` shape, the TTL ceiling, the expiry, the served payload
//! kind, the recipient, the response-authorization presence, the
//! envelope-id replay window, the nonce window and the authorization
//! vector. An envelope that fails a check is refused **before** any
//! handler is selected or invoked. The dispatcher reference is injectable
//! so production code uses the node's own `ReferenceDispatcher` (node id,
//! served kinds, TTL ceiling + cache) and tests inject their own.
//!
//! ## Wire format
//!
//! Outbound `REPUTATION_*` envelopes are borsh-encoded `NodeEnvelope` per
//! RFC-0871 §Data Structures. Inbound envelopes are borsh-decoded and
//! dispatched via `payload_kind` UUID lookup.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod handlers;
pub mod node;

pub use handlers::{HandlerOutput, QueryAnchorHandler, QueryAnchorRequest, QueryAnchorResponse};
#[allow(deprecated)]
// `default_dispatcher` is a deprecated test-only helper; the re-export keeps its path stable.
pub use node::{
    default_dispatcher, ReputationAnchorNode, ReputationAnchorNodeConfig,
    ReputationAnchorNodeError, ReputationAnchorNodeHandle,
};

use octo_protocol::PayloadKindId;

/// All payload kinds served by `ReputationAnchorNode` (RFC-0871 §Roles
/// and Authorities, mission 0871c-reputation-anchor-node).
///
/// Phase 3 MVP exposes only `REPUTATION_ANCHOR_QUERY`. Follow-on
/// missions add `REPUTATION_QUERY` / `REPUTATION_UPDATE` /
/// `REPUTATION_ANCHOR` once the RFC-0968 registry + RFC-0955-R1 anchoring
/// substrate are wired (mission 0968a-reputation-anchoring).
///
/// Public so callers can register handlers for these UUIDs on other
/// dispatchers (e.g. quota-router's `EnvelopeDispatcher` for interop).
pub const REPUTATION_PAYLOAD_KINDS: &[PayloadKindId] =
    &[octo_protocol::payload_kind::REPUTATION_ANCHOR_QUERY];

/// True if `kind` is a reputation-anchor payload kind.
#[must_use]
pub fn is_reputation_payload_kind(kind: &PayloadKindId) -> bool {
    REPUTATION_PAYLOAD_KINDS.contains(kind)
}
