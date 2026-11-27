//! Wallet specialized-node adapter (RFC-0871 §Wallet Node Lifecycle).
//!
//! Layer C crate per `docs/architecture/design-principles.md`: per-RFC stability,
//! additive only. Consumes Layer A (`octo-protocol`) + Layer B
//! (`octo-wallet`, `octo-ident`) and registers as a `NetworkReceiver`
//! via the Layer D transport (`octo-transport::NodeTransport`).
//!
//! ## Mission 0871a-wallet-node (RFC-0871 Phase 2)
//!
//! `WalletNode` advertises five payload kinds from the RFC-0871
//! `WALLET_*` namespace:
//!
//! - `WALLET_SIGN_ED25519` (UUID `0x0009:0002:0000:0000:0000:0000:0000:0001`)
//! - `WALLET_MINT_CAPABILITY` (UUID `0x0009:0002:0000:0000:0000:0000:0000:0002`)
//! - `WALLET_ATTENUATE_CAPABILITY` (UUID `0x0009:0002:0000:0000:0000:0000:0000:0003`)
//! - `WALLET_RESOLVE_DID` (UUID `0x0009:0002:0000:0000:0000:0000:0000:0004`)
//!
//! ## Mission 0871e-paid-query-caveat (RFC-0871 Phase 5)
//!
//! Phase 5 adds the paid-query caveat bridge via the Layer E
//! extension crate `octo-paid-query`:
//!
//! - `WALLET_PAID_QUERY_VERIFY` (UUID `0x0009:0006:0000:0000:0000:0000:0000:0001`)
//!   — verifies a macaroon + `PaidQueryCaveat` against a query cost
//!   and returns a `PaidQueryDecision` (proceed / partial / reject).
//!
//! Phase 5 MVP is read-only; the follow-on atomic-drain mission
//! plugs `RateLimitBudget::try_deduct` into the handler flow.
//!
//! The authorization vector is verified by the **dispatcher's** check set,
//! not by the handlers: check 10 admits an envelope only when **every**
//! authorization in the vector verifies (RFC-0871 §Adversary Analysis A6 —
//! logical AND, no shortcut; RFC-0875 Rule G5.10), and it runs before any
//! handler is selected. A handler therefore receives the decoded payload
//! and never the envelope's authorization vector. HSM-routed signing goes
//! through `Arc<dyn HsmAdapter>` (no direct `ed25519_dalek` access in
//! this crate per `docs/architecture/design-principles.md` layer boundary).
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
//! ## Backward compat
//!
//! Existing in-wallet APIs (`CapabilityToken::mint`, `IdentityKey::sign`)
//! are preserved as direct-call wrappers. Envelope handlers are additive
//! — no breaking change for existing callers.
//!
//! ## Wire format
//!
//! Outbound `WALLET_*` envelopes are borsh-encoded `NodeEnvelope` per
//! RFC-0871 §Data Structures. Inbound envelopes are borsh-decoded and
//! dispatched via `payload_kind` UUID lookup. Legacy discriminator-byte
//! envelopes are NOT accepted (mission 0871a runs in parallel with
//! mission 0870-b call-site migration; no production nodes exist).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod attestation_host;
pub mod handlers;
pub mod node;

pub use attestation_host::{
    advertised_acceptance_set, allocation_record, boot_validate, build_registry,
    empty_advertised_acceptance_set, register_hosted_strategies, HostRegistrationError,
};

pub use handlers::{
    AttenuateHandler, AttenuateRequest, HandlerOutput, MintHandler, MintRequest,
    PaidQueryVerifyHandler, PaidQueryVerifyRequest, ResolveDIDHandler, ResolveDIDRequest,
    SignHandler, SignRequest,
};
pub use node::{WalletNode, WalletNodeConfig, WalletNodeError, WalletNodeHandle};

use octo_protocol::PayloadKindId;

/// All payload kinds served by `WalletNode` (RFC-0871 §Wallet Node Lifecycle).
///
/// Public so callers can register handlers for these UUIDs on other
/// dispatchers (e.g. quota-router's `EnvelopeDispatcher` for interop).
///
/// Phase 5 (mission 0871e) adds `WALLET_PAID_QUERY_VERIFY` — the
/// paid-query caveat bridge. Phase 5 MVP exposes only the verify
/// kind; `PAID_QUERY_RECEIPT` + `PAID_QUERY_REFRESH` land in
/// follow-on missions.
pub const WALLET_PAYLOAD_KINDS: &[PayloadKindId] = &[
    octo_protocol::payload_kind::WALLET_SIGN_ED25519,
    octo_protocol::payload_kind::WALLET_MINT_CAPABILITY,
    octo_protocol::payload_kind::WALLET_ATTENUATE_CAPABILITY,
    octo_protocol::payload_kind::WALLET_RESOLVE_DID,
    octo_paid_query::PAID_QUERY_VERIFY,
];

/// True if `kind` is a wallet payload kind.
#[must_use]
pub fn is_wallet_payload_kind(kind: &PayloadKindId) -> bool {
    WALLET_PAYLOAD_KINDS.contains(kind)
}
