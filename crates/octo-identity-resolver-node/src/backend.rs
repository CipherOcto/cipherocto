//! `RemoteResolverBackend` — cross-node resolver backend (mission
//! `0871b-cross-node-forwarding` T4, mission
//! `0870k-transport-request-response`).
//!
//! Wires `IDENTITY_RESOLVE_CHAIN` chain-traversal logic to the
//! `NodeTransport::request_response` substrate. For each cross-network
//! hop the chain handler visits, `RemoteResolverBackend::resolve_via`
//! posts an `IDENTITY_RESOLVE` envelope to the next-hop resolver
//! (encoded as the envelope's `to_node_id`), awaits the reply through
//! the request/response correlation substrate, and returns the
//! resolved `public_key` to the chain handler.
//!
//! ## Cross-node semantics (RFC-0871 §Future Work + RFC-0970
//! forwarding-hop pattern reference)
//!
//! For T4 (mission `0870k-transport-request-response` AC-6 + AC-3),
//! the remote backend sends a **single-hop** `IDENTITY_RESOLVE` to
//! the hop resolver. The hop resolver looks up the target in its
//! local `DidRegistry` and returns the resolved `public_key`. The
//! chain-of-resolvers semantics is preserved by the chain handler at
//! the originating side: each hop, if remote, gets a fresh
//! `IDENTITY_RESOLVE` request; the remote resolver's chain (if any,
//! received via a separate `IDENTITY_RESOLVE_CHAIN` envelope) is
//! walked on the receiving side via the same `ResolveChainHandler`.
//!
//! The full forwarding-chain pattern (sending `IDENTITY_RESOLVE_CHAIN`
//! with the remaining hops so the destination can sign per RFC-0970
//! forwarding-hop pattern + extend the chain) is a follow-on RFC-0970
//! signing mission. T4 ships the SUBSTRATE so the substrate-following
//! pattern is a wire-form-only change.
//!
//! ## Layer-C trait-object boundary
//!
//! Returns `octo_ident::ResolverBackendError` (Layer B). The handler's
//! `From<ResolverBackendError>` bridge (`handlers/mod.rs`) maps
//! `Backing` → `Storage`, `InvalidInput` → `InvalidDid`, and
//! `Unsupported` → `IdentityResolveError::Unsupported(RemoteBackendNotWired, ...)`
//! at the dispatch boundary.
//!
//! ## `from_did` and the outbound envelope (RFC-0875 Rule G5.14)
//!
//! The resolver's own outbound request must satisfy the acceptance check set
//! of the node that receives it: a finite expiry within the receiver's TTL
//! ceiling, an `Authorization::Signature` under the resolver's own key, and
//! a recipient the receiver admits. RFC-0876's Rule G5.20 admits
//! `RecipientRef::Named(the receiver's own canonical DID)` on a request, so
//! the hop request is addressed `Named(hop_did)` — the hop's canonical DID is
//! the only identity the chain walk knows about the hop.
//!
//! `from_did` carries the **signature form** of the resolver's own key
//! (RFC-0872 §Data Structures binds `from_did` to the signature form), and
//! the authorization is a signature over the RFC-0871 signature preimage
//! under the same key.
//!
//! A backend with **no** bound identity cannot produce a compliant request
//! — there is no key to sign with — so it refuses the hop rather than
//! sending an envelope every receiver would reject.
//!
//! ## Defense-in-depth reply checks
//!
//! Step 6a (`from_did == hop_did`) defends against misrouted replies
//! (where a peer other than the queried hop responded); the
//! `NodeTransport` authentication layer is the primary defense. Step 6b
//! (`signature_chain.len() <= MAX_CHAIN_HOPS`) defends against
//! oversized-payload DoS — the local hop-count bound does NOT apply
//! to network INPUT, so inbound `signature_chain` length is
//! independently bounds-checked against the wire-format cap (255).
//!
//! ## Success path
//!
//! On a successful `IDENTITY_RESOLVE` or `IDENTITY_RESOLVE_CHAIN_RESPONSE`
//! reply that survives steps 6a + 6b, the decoded `public_key` (and
//! any propagated `signature_chain` for the chain-response branch) is
//! returned to the chain handler via `BackendResolveOutcome`. The
//! handler assembles `ChainResolveResponse` with `public_key` from the
//! backend + `signature_chain` carried through end-to-end.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use octo_ident::DidCodec;
use octo_protocol::envelope::VERSION_TAG_V2;
use octo_protocol::recipient::RecipientRef;
use octo_protocol::NodeEnvelope;
use octo_transport::sender::SendContext;
use octo_transport::NodeTransport;

use crate::handlers::chain::{
    BackendResolveOutcome, ResolverBackend, ResolverChainContext, MAX_CHAIN_HOPS,
};
use crate::handlers::resolve::{ResolveRequest, ResolveResponse};
use octo_ident::resolver_backend::RawHopSignature;

/// Default timeout for cross-node resolver request/response round-trip.
///
/// 5 seconds — long enough for a multi-hop chain across a busy
/// cluster, short enough that a stuck transport surfaces as
/// `IdentityResolveError::Storage` (via the `From<ResolverBackendError>`
/// bridge mapping `Backing`) before the chain's TTL expires
/// (`MAX_CHAIN_TTL_MS = 60_000`).
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

/// The TTL of the resolver's outbound hop request (RFC-0875 Rule G5.14).
///
/// The request must carry a **finite** expiry within the receiving node's
/// ceiling (the substrate's default is one hour); a minute is the chain
/// walk's own budget (`MAX_CHAIN_TTL_MS = 60_000`).
pub const HOP_REQUEST_TTL_MS: u64 = 60_000;

/// Cross-node `ResolverBackend` impl (mission `0871b-cross-node-forwarding`
/// T4, mission `0870k-transport-request-response` AC-3 + AC-6).
///
/// `resolve_via` posts an `IDENTITY_RESOLVE` envelope to the next-hop
/// resolver via `NodeTransport::request_response`. The reply is
/// correlated by RFC-0871 `envelope_id` (BLAKE3-256 of the unsigned
/// envelope, computed by `NodeEnvelope::build`).
///
/// `signature_chain` is always empty for T4 — the per-hop Ed25519
/// signing pattern (RFC-0970 forwarding-hop) is a follow-on RFC-0970
/// signing mission. The 5-tuple `ChainResolveResponse.signature_chain`
/// field remains empty bytes-by-bytes through this code path, keeping
/// the cross-node wire form consistent with the in-process
/// `LocalResolverBackend` (empty `signature_chain` is the production
/// expected value until the RFC-0970 forwarding mission lands).
pub struct RemoteResolverBackend {
    transport: Arc<NodeTransport>,
    /// The resolver's own identity (RFC-0875 Rule G5.14).
    ///
    /// The outbound hop request carries a signature under this key, so a
    /// backend without one cannot produce a request the receiver admits.
    identity: Option<Arc<octo_wallet::identity::IdentityKey>>,
    /// The peers this sender knows, keyed by canonical DID
    /// (RFC-0876 Rule G5.19).
    ///
    /// The hop request names the hop by its canonical DID, so the sender
    /// MUST resolve that name to a node before it delivers, and MUST NOT
    /// deliver when it cannot. A backend without a directory therefore
    /// refuses every hop rather than delivering to every healthy
    /// transport.
    peers: Option<Arc<dyn octo_ident::PeerDirectory>>,
}

impl RemoteResolverBackend {
    /// Construct a new `RemoteResolverBackend` bound to the supplied
    /// transport. The transport's registered senders MUST include at
    /// least one that implements `send_request` (the
    /// `PlatformAdapterBridge` and the RFC-0870 mesh adapter do; the
    /// raw UDP adapter does NOT, returning `TransportError::Unsupported`
    /// which surfaces as
    /// `IdentityResolveError::Unsupported(RemoteBackendNotWired, ...)`).
    ///
    /// The backend is constructed **without** an identity, so it refuses
    /// every hop: without a key there is no signature to put on the
    /// outbound envelope, and an unsigned envelope is refused by the
    /// receiver's check 10 (RFC-0875 Rule G5.10). Use
    /// [`RemoteResolverBackend::with_identity`] for a backend that talks.
    #[must_use]
    pub fn new(transport: Arc<NodeTransport>) -> Self {
        Self {
            transport,
            identity: None,
            peers: None,
        }
    }

    /// Construct a `RemoteResolverBackend` bound to the resolver's own
    /// identity (RFC-0875 Rule G5.14).
    ///
    /// The identity signs the outbound hop request, so the envelope the
    /// resolver sends satisfies the acceptance check set of the node that
    /// receives it.
    #[must_use]
    pub fn with_identity(
        transport: Arc<NodeTransport>,
        identity: Arc<octo_wallet::identity::IdentityKey>,
    ) -> Self {
        Self {
            transport,
            identity: Some(identity),
            peers: None,
        }
    }

    /// Construct a `RemoteResolverBackend` bound to the resolver's own
    /// identity **and** to the peers it knows (RFC-0876 Rule G5.19).
    ///
    /// The peer directory is what turns the hop's canonical DID into a
    /// node the sender may deliver to. A backend without one refuses every
    /// hop: the sender cannot resolve the name, and a sender that cannot
    /// resolve a name MUST NOT deliver the envelope.
    #[must_use]
    pub fn with_peers(
        transport: Arc<NodeTransport>,
        identity: Arc<octo_wallet::identity::IdentityKey>,
        peers: Arc<dyn octo_ident::PeerDirectory>,
    ) -> Self {
        Self {
            transport,
            identity: Some(identity),
            peers: Some(peers),
        }
    }

    /// Convenience: wrap in `Arc<dyn ResolverBackend>` for handler
    /// injection.
    #[must_use]
    pub fn arc(transport: Arc<NodeTransport>) -> Arc<dyn ResolverBackend> {
        Arc::new(Self::new(transport))
    }

    /// Convenience: wrap an identity-bound backend in
    /// `Arc<dyn ResolverBackend>` for handler injection.
    #[must_use]
    pub fn arc_with_identity(
        transport: Arc<NodeTransport>,
        identity: Arc<octo_wallet::identity::IdentityKey>,
    ) -> Arc<dyn ResolverBackend> {
        Arc::new(Self::with_identity(transport, identity))
    }

    /// Convenience: wrap a peer-bound backend in `Arc<dyn ResolverBackend>`
    /// for handler injection (RFC-0876 Rule G5.19).
    #[must_use]
    pub fn arc_with_peers(
        transport: Arc<NodeTransport>,
        identity: Arc<octo_wallet::identity::IdentityKey>,
        peers: Arc<dyn octo_ident::PeerDirectory>,
    ) -> Arc<dyn ResolverBackend> {
        Arc::new(Self::with_peers(transport, identity, peers))
    }
}

#[async_trait]
impl ResolverBackend for RemoteResolverBackend {
    async fn resolve_via(
        &self,
        hop_did: &str,
        target: &octo_ident::RawDid,
        chain_ctx: &ResolverChainContext,
    ) -> Result<BackendResolveOutcome, octo_ident::ResolverBackendError> {
        // 1. Convert target raw DID → canonical wire DID string for
        //    the `IDENTITY_RESOLVE` payload.
        let target_wire = octo_ident::CanonicalCodec::raw_to_wire(target).map_err(|e| {
            octo_ident::ResolverBackendError::InvalidInput(format!(
                "target DID wire conversion failed: {e}"
            ))
        })?;
        let target_str = target_wire.as_str().to_owned();

        // 2. Build the resolve request payload.
        let req = ResolveRequest(target_str);
        let payload = req.to_borsh().map_err(|e| {
            octo_ident::ResolverBackendError::Backing(format!(
                "ResolveRequest::to_borsh failed: {e}"
            ))
        })?;

        // 3. Build the outbound envelope. RFC-0875 Rule G5.14: the
        //    resolver's own request must satisfy the acceptance check set
        //    of the node that receives it.
        //
        //    `NodeEnvelope::build` computes
        //    `envelope_id = BLAKE3-256(canonical_ser(envelope_without_id))`
        //    per RFC-0871 §Algorithms step 2, with the authorization
        //    cleared — so the signature is attached afterwards and the
        //    envelope id stays valid.
        //
        //    The recipient is `RecipientRef::Named(hop_did)`: RFC-0876's
        //    Rule G5.20 admits the named form on a request when the slot
        //    names the receiver's own canonical DID, and the chain walk
        //    knows the hop by its canonical DID. The `Domain` fan-out
        //    scope it used before is refused by the receiver's recipient
        //    check (RFC-0875 Rule G5.11).
        let identity = self.identity.as_ref().ok_or_else(|| {
            octo_ident::ResolverBackendError::Unsupported(
                "the remote resolver backend has no bound identity, so it cannot sign a \
                 hop request (RFC-0875 Rule G5.14); construct it with \
                 RemoteResolverBackend::with_identity"
                    .to_owned(),
            )
        })?;
        let pk = identity.public_key_bytes_array().ok_or_else(|| {
            octo_ident::ResolverBackendError::Backing(
                "this identity's key is not 32 bytes and cannot sign a hop request".to_owned(),
            )
        })?;
        // RFC-0876 Rule G5.19: the sender resolves the hop's canonical DID
        // to a node before it delivers, and MUST NOT deliver when it
        // cannot. The hop request names one node, so the delivery must go
        // to that node and to no other.
        let peers = self.peers.as_ref().ok_or_else(|| {
            octo_ident::ResolverBackendError::Unsupported(
                "the remote resolver backend has no peer directory, so it cannot resolve the \
                 hop's canonical DID to a node (RFC-0876 Rule G5.19); construct it with \
                 RemoteResolverBackend::with_peers"
                    .to_owned(),
            )
        })?;
        let hop_node_id = peers.node_id_for_canonical_did(hop_did).ok_or_else(|| {
            octo_ident::ResolverBackendError::Unsupported(format!(
                "the hop {hop_did} resolves to no known node, so the hop request was not sent \
                 (RFC-0876 Rule G5.19)"
            ))
        })?;
        let from_did = octo_protocol::node::signature_did_from_key(&pk);
        let expires_at_unix_ms = {
            use octo_protocol::time::Clock;
            octo_protocol::SystemClock
                .now_unix_ms()
                .saturating_add(HOP_REQUEST_TTL_MS)
        };
        let mut envelope = NodeEnvelope::build(
            from_did.clone(),
            RecipientRef::Named(octo_ident::WireDid::new(hop_did.to_owned())),
            octo_protocol::payload_kind::IDENTITY_RESOLVE,
            payload.clone(),
            vec![],
            chain_ctx.envelope_id, // nonce: reuse envelope_id for replay-defense alignment
            expires_at_unix_ms,
            VERSION_TAG_V2,
        )
        .map_err(|e| {
            octo_ident::ResolverBackendError::Backing(format!("NodeEnvelope::build failed: {e}"))
        })?;

        // 3a. Sign the request under the resolver's own key, over the
        //     RFC-0871 signature preimage (RFC-0875 Rule G5.10, check 10).
        let preimage =
            octo_protocol::signature_preimage(&envelope.envelope_id, from_did.as_str(), &payload);
        let sig = identity.sign(&preimage).map_err(|e| {
            octo_ident::ResolverBackendError::Backing(format!("hop request signing failed: {e}"))
        })?;
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(&sig);
        envelope.authorization = vec![octo_protocol::authorization::Authorization::Signature {
            signer_did: from_did.clone(),
            sig: octo_protocol::authorization::Ed25519SignatureBytes(sig_bytes),
        }];

        // 4. Borsh-encode for the transport.
        let bytes = borsh::to_vec(&envelope).map_err(|e| {
            octo_ident::ResolverBackendError::Backing(format!(
                "NodeEnvelope borsh encode failed: {e}"
            ))
        })?;

        // 5. Send via the request/response substrate. The substrate
        //    registers a handler keyed by `envelope_id` BEFORE sending
        //    (race-safe), then awaits the reply until the timeout.
        //
        //    TransportError::Unsupported is treated as a Layer-B
        //    `Unsupported` (routed to the operator dashboard via the
        //    `From<ResolverBackendError>` bridge as
        //    `IdentityResolveError::Unsupported(RemoteBackendNotWired, ...)`).
        //    All other transport errors (timeout, adapter failure,
        //    borsh decode failure) are `Backing` — the handler's
        //    bridge maps those to `IdentityResolveError::Storage(_)` so
        //    the response surfaces the underlying cause.
        let reply_bytes = self
            .transport
            .request_response_to_peer(
                &bytes,
                envelope.envelope_id,
                &SendContext::default(),
                RESOLVE_TIMEOUT,
                hop_node_id,
            )
            .await
            .map_err(|e| match e {
                octo_transport::sender::TransportError::Unsupported(msg) => {
                    octo_ident::ResolverBackendError::Unsupported(format!(
                        "request_response_to_peer: {msg}"
                    ))
                }
                // No healthy sender can address the resolved peer. That is
                // a wiring problem, not a data problem, so it surfaces on
                // the operator's `Unsupported` channel rather than as a
                // storage failure (RFC-0876 Rule G5.19: the hop request
                // was not sent).
                octo_transport::sender::TransportError::PeerUnbound => {
                    octo_ident::ResolverBackendError::Unsupported(
                        "no healthy sender can address the peer the hop resolved to, so the hop \
                         request was not sent (RFC-0876 Rule G5.19)"
                            .to_owned(),
                    )
                }
                other => {
                    octo_ident::ResolverBackendError::Backing(format!(
                        "request_response_to_peer: {other}"
                    ))
                }
            })?;

        // 6. Decode the reply envelope. The remote resolver replies
        //    with either `IDENTITY_RESOLVE` (single-hop bare resolve
        //    per RFC-0871 §Future Work) carrying a `ResolveResponse`
        //    payload, OR `IDENTITY_RESOLVE_CHAIN_RESPONSE` (chain
        //    round-trip — the destination walked a further subchain
        //    and returns the full 5-tuple `ChainResolveResponse`).
        //    Both forms decode into `BackendResolveOutcome`.
        let reply_envelope: NodeEnvelope = borsh::from_slice(&reply_bytes).map_err(|e| {
            octo_ident::ResolverBackendError::Backing(format!(
                "reply envelope borsh decode failed: {e}"
            ))
        })?;

        // 6a. Defense-in-depth: reject replies whose `from_did` does
        //    not match the queried hop. The `NodeTransport`
        //    authentication layer is the primary defense; this check
        //    catches misrouted replies (where a peer other than the
        //    queried hop responded) — matching the substrate's
        //    invariant that the reply originates from the hop that
        //    received the request. Mismatch → `Backing`.
        if reply_envelope.from_did.as_str() != hop_did {
            return Err(octo_ident::ResolverBackendError::Backing(format!(
                "reply from_did mismatch: expected hop_did={hop_did}, got from_did={}",
                reply_envelope.from_did.as_str()
            )));
        }

        let outcome = match reply_envelope.payload_kind {
            k if k == octo_protocol::payload_kind::IDENTITY_RESOLVE => {
                let resp: ResolveResponse =
                    borsh::from_slice(&reply_envelope.payload).map_err(|e| {
                        octo_ident::ResolverBackendError::Backing(format!(
                            "ResolveResponse borsh decode failed: {e}"
                        ))
                    })?;
                BackendResolveOutcome {
                    public_key: resp.public_key,
                    signature_chain: Vec::new(),
                }
            }
            k if k == octo_protocol::payload_kind::IDENTITY_RESOLVE_CHAIN_RESPONSE => {
                let resp: crate::handlers::chain::ChainResolveResponse =
                    borsh::from_slice(&reply_envelope.payload).map_err(|e| {
                        octo_ident::ResolverBackendError::Backing(format!(
                            "ChainResolveResponse borsh decode failed: {e}"
                        ))
                    })?;

                // 6b. Bounds-check `signature_chain.len()` against the
                //    wire-format `MAX_CHAIN_HOPS` cap (255). A malicious
                //    peer could send a `ChainResolveResponse` with
                //    `signature_chain.len() >> MAX_CHAIN_HOPS` and force
                //    O(n) memory + verification work on the receiver; the
                //    local `MAX_CHAIN_HOPS` bound does NOT apply to
                //    network INPUT. Surplus → `Backing`.
                if resp.signature_chain.len() > MAX_CHAIN_HOPS {
                    return Err(octo_ident::ResolverBackendError::Backing(format!(
                        "oversized signature_chain: {} > MAX_CHAIN_HOPS={MAX_CHAIN_HOPS}",
                        resp.signature_chain.len()
                    )));
                }

                // `ChainResolveResponse` already carries the 5-tuple
                // signature chain. Convert Layer-A `HopSignature`s
                // (the wire form) to Layer-B `RawHopSignature`s (the
                // trait-object surface) at the backend boundary. The
                // field copy relies on `RawHopSignature` + `HopSignature`
                // having identical field NAMES + ORDER; a future struct
                // drift would silently lose the new field. Production
                // fix: move `From<HopSignature> for RawHopSignature` to
                // `octo-ident` (single source of truth).
                let signature_chain = resp
                    .signature_chain
                    .into_iter()
                    .map(|h| RawHopSignature {
                        hop_index: h.hop_index,
                        hop_did: h.hop_did,
                        signature: h.signature,
                        signer_pub: h.signer_pub,
                    })
                    .collect();
                BackendResolveOutcome {
                    public_key: resp.public_key,
                    signature_chain,
                }
            }
            other => {
                return Err(octo_ident::ResolverBackendError::Backing(format!(
                    "expected IDENTITY_RESOLVE or IDENTITY_RESOLVE_CHAIN_RESPONSE reply, got {other:?}"
                )));
            }
        };

        // 7. Return outcome.
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empty-transport construction: `RemoteResolverBackend::new` requires
    /// only an `Arc<NodeTransport>`. Empty `senders` Vec is valid
    /// (the transport is constructed but has no outbound).
    #[test]
    fn empty_transport_constructs() {
        let transport = Arc::new(NodeTransport::new(Vec::new()));
        let backend = RemoteResolverBackend::new(transport);
        // Field is private but the construction succeeded.
        let _ = backend;
    }

    /// `arc()` convenience returns the trait-object pointer.
    #[test]
    fn arc_returns_trait_object() {
        let transport = Arc::new(NodeTransport::new(Vec::new()));
        let backend: Arc<dyn ResolverBackend> = RemoteResolverBackend::arc(transport);
        let _: &dyn ResolverBackend = &*backend;
    }
}
