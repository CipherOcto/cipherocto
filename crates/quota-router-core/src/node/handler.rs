use std::sync::{Arc, Weak};

use async_trait::async_trait;

use octo_protocol::dispatch::VerifiedSigner;
use octo_protocol::ProtocolError;
use octo_time::wall::WallClock;
use octo_transport::receiver::{NetworkReceiver, ReceiveContext};
use octo_transport::sender::{SendContext, TransportError};

use super::announce::{RouterAnnouncePayload, RouterWithdrawPayload, SignedPayload};
use super::envelope_v2::{wrap_outbound_envelope, wrap_outbound_envelope_to};
use super::forward::{
    ForwardRejectPayload, ForwardRejectReason, ForwardRequestPayload, ForwardResponsePayload,
};
use super::gossip::{monotonic_now, CapacityGossipPayload};
use super::provider::{LocalProvider, PeerTrust, ProviderCapacity, RouterNodeId};
use super::scorer::{Destination, SelectionState};
use super::QuotaRouterNode;

fn deserialize<'a, T: serde::Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, TransportError> {
    bincode::deserialize(bytes).map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))
}

/// Map a protocol-layer refusal onto the transport error `on_receive` returns
/// (RFC-0981 FW-0981-10).
///
/// `octo-transport` is a leaf crate that does not depend on `octo-protocol`,
/// so `TransportError` cannot carry a `ProtocolError` value. It carries a
/// `ProtocolRefusal` variant naming the refusing variant class and preserving
/// the display text, and `on_receive` maps D9's budget exhaustion to
/// `BudgetExhausted` and D10's legacy refusal to `LegacyFormRemoved`.
fn protocol_refusal(error: ProtocolError) -> TransportError {
    let class = match &error {
        ProtocolError::AuthorizationFailed(_) => "AuthorizationFailed",
        ProtocolError::SenderSignerMismatch { .. } => "SenderSignerMismatch",
        ProtocolError::InvalidRecipient(_) => "InvalidRecipient",
        ProtocolError::UnknownPayloadKind(_) => "UnknownPayloadKind",
        ProtocolError::NonceReuse { .. } => "NonceReuse",
        ProtocolError::ReplayDetected(_) => "ReplayDetected",
        ProtocolError::SignerNotBound { .. } => "SignerNotBound",
        ProtocolError::TtlCeilingExceeded { .. } => "TtlCeilingExceeded",
        ProtocolError::UnknownAuthDiscriminator(_) => "UnknownAuthDiscriminator",
        _ => "ProtocolError",
    };
    TransportError::ProtocolRefusal {
        class: class.to_owned(),
        detail: error.to_string(),
    }
}

/// Maximum number of `known_peers` ids processed from one capacity gossip
/// frame (RFC-0981 FW-0981-2).
///
/// One sender cannot insert an unbounded batch of peers in a single frame;
/// the remainder of the list is ignored rather than grown into.
pub(crate) const MAX_GOSSIP_KNOWN_PEERS_PER_FRAME: usize = 32;

/// Bind a payload-asserted sender node id to the node id derived from the
/// verified signing key (RFC-0981 D4 / D6).
fn bind_sender_node_id(
    signer: &VerifiedSigner,
    asserted: RouterNodeId,
) -> Result<(), TransportError> {
    let derived = octo_protocol::node::node_id_from_signature_did(&signer.signer_did)
        .map_err(protocol_refusal)?;
    if derived.0 == asserted.0 {
        return Ok(());
    }
    Err(protocol_refusal(ProtocolError::SenderSignerMismatch {
        from_did: format!("node id {}", hex::encode(asserted.0)),
        signer_did: signer.signer_did.as_str().to_owned(),
    }))
}

/// Receiver-owned global inbound budget burst (RFC-0981 D9).
///
/// The budget is charged unconditionally as the first statement of
/// [`QuotaRouterHandler::on_receive`], before classification and before any
/// signature work. The interval is not stated by the RFC (FW-0981-13); this is
/// a bounded node-scoped token bucket with a fixed burst and refill rate.
const INBOUND_BUDGET_MAX_BURST: f64 = 1_000.0;
/// Tokens per second the global inbound budget refills at.
const INBOUND_BUDGET_REFILL_PER_SEC: f64 = 100.0;

/// Receiver-owned global outbound reply budget burst (RFC-0982 Rule D8).
///
/// A capacity-request reply charges one unit of this budget; when the budget
/// is exhausted the request is refused and no reply is emitted. D8 owns this
/// state and does not delegate its bound to RFC-0981's D9, which bounds
/// admitted inbound frames and has no outbound dimension.
const CAPACITY_REPLY_BUDGET_MAX_BURST: f64 = 32.0;
/// Tokens per second the outbound reply budget refills at.
const CAPACITY_REPLY_BUDGET_REFILL_PER_SEC: f64 = 1.0;

/// Ceiling on the `known_peers` list a capacity-request reply carries
/// (RFC-0982 Rule D8). Stated here, where the handler owns the reply; the
/// handler does not read it from the payload.
pub(crate) const MAX_CAPACITY_REPLY_PEERS: usize = 32;

/// Ceiling on the `response` bytes a `ForwardResponsePayload` may carry
/// (RFC-0982 Rule D8a). A provider completion over this ceiling is answered
/// with `ForwardRejectReason::PayloadTooLarge` instead of a broadcast outcome.
pub(crate) const MAX_FORWARD_RESPONSE_BYTES: usize = 1_048_576;

pub struct QuotaRouterHandler {
    /// Back-reference to the owning node. Wrapped in `Mutex<Weak<...>>`
    /// rather than a bare `Weak` so that `QuotaRouterNode::node_mut()`
    /// can temporarily clear the weak and let `Arc::get_mut` succeed on
    /// the inner `Arc<QuotaRouterNode>`. Without this indirection, the
    /// weak keeps `Arc::get_mut` returning `None`.
    pub(crate) node: std::sync::Mutex<Weak<QuotaRouterNode>>,
    pub(crate) provider: Arc<dyn LocalProvider>,
    pub(crate) network_key: [u8; 32],
    /// Receiver-owned global inbound budget (RFC-0981 D9). Charged first in
    /// `on_receive`, before `classify_envelope`; not keyed on any sender
    /// identity and not scoped to any payload kind.
    pub(crate) inbound_budget: std::sync::Mutex<super::ratelimit::TokenBucket>,
    /// Receiver-owned global outbound reply budget (RFC-0982 D8). Charged by
    /// `handle_capacity_request` before it emits a reply.
    pub(crate) reply_budget: std::sync::Mutex<super::ratelimit::TokenBucket>,
}

impl QuotaRouterHandler {
    /// Create a new handler wrapping the given node.
    ///
    /// The handler implements `NetworkReceiver` and processes inbound
    /// DOT envelopes (forward requests, gossip, announce, withdraw).
    /// The `Weak` reference (wrapped in a Mutex for release-ability)
    /// breaks the Arc cycle: the node owns the handler via
    /// `Arc<QuotaRouterHandler>` while the handler holds only a `Weak`
    /// back to the node — when the builder drops the node, the
    /// handler's `upgrade()` returns `None` and inbound dispatch
    /// becomes a no-op.
    pub fn new(
        node: Weak<QuotaRouterNode>,
        provider: Arc<dyn LocalProvider>,
        network_key: [u8; 32],
    ) -> Self {
        Self {
            node: std::sync::Mutex::new(node),
            provider,
            network_key,
            inbound_budget: std::sync::Mutex::new(super::ratelimit::TokenBucket::new(
                INBOUND_BUDGET_MAX_BURST,
                INBOUND_BUDGET_REFILL_PER_SEC,
            )),
            reply_budget: std::sync::Mutex::new(super::ratelimit::TokenBucket::new(
                CAPACITY_REPLY_BUDGET_MAX_BURST,
                CAPACITY_REPLY_BUDGET_REFILL_PER_SEC,
            )),
        }
    }

    /// Replace the receiver-owned inbound budget (test hook for D9 vectors).
    #[cfg(test)]
    pub(crate) fn set_inbound_budget(&self, max_tokens: f64, refill_rate: f64) {
        *self.inbound_budget.lock().unwrap() =
            super::ratelimit::TokenBucket::new(max_tokens, refill_rate);
    }

    /// Replace the receiver-owned reply budget (test hook for D8 vectors).
    #[cfg(test)]
    pub(crate) fn set_reply_budget(&self, max_tokens: f64, refill_rate: f64) {
        *self.reply_budget.lock().unwrap() =
            super::ratelimit::TokenBucket::new(max_tokens, refill_rate);
    }

    /// Upgrade the handler's `Weak` reference back to a strong `Arc`.
    /// Returns `Err` if the node has been dropped or the weak has been
    /// temporarily released for `Arc::get_mut`.
    fn upgrade_node(&self) -> Result<Arc<QuotaRouterNode>, TransportError> {
        self.node
            .lock()
            .unwrap()
            .upgrade()
            .ok_or_else(|| TransportError::AdapterFailure("node dropped".into()))
    }

    /// Temporarily clear the back-reference so `Arc::get_mut` can succeed
    /// on the inner `Arc<QuotaRouterNode>`. Returns the previously-stored
    /// weak so callers can restore it after mutation.
    pub(crate) fn release_back_ref(&self) -> Weak<QuotaRouterNode> {
        let mut guard = self.node.lock().unwrap();
        std::mem::replace(&mut *guard, Weak::new())
    }

    /// Restore a previously-released back-reference. After this call,
    /// inbound dispatch resumes reaching the node.
    pub(crate) fn restore_back_ref(&self, weak: Weak<QuotaRouterNode>) {
        *self.node.lock().unwrap() = weak;
    }
}

enum DropAction {
    Reject(ForwardRejectReason),
    LocalDispatch(ProviderCapacity),
    /// Forward to the peer whose node id is carried here (RFC-0876 Rule
    /// G5.19: the hop envelope names one peer, and the relay resolves
    /// that name before it delivers).
    Forward(RouterNodeId),
}

#[async_trait]
impl NetworkReceiver for QuotaRouterHandler {
    async fn on_receive(&self, payload: &[u8], ctx: &ReceiveContext) -> Result<(), TransportError> {
        use borsh::BorshDeserialize;
        use octo_protocol::payload_kind::{
            CAPABILITY_ANNOUNCE, IDENTITY_ANNOUNCE, QUOTA_CAPACITY_GOSSIP, QUOTA_CAPACITY_REQUEST,
            QUOTA_FORWARD_REJECT, QUOTA_FORWARD_REQUEST, QUOTA_FORWARD_RESPONSE,
            QUOTA_ROUTER_ANNOUNCE, QUOTA_ROUTER_WITHDRAW, REPUTATION_ANNOUNCE, WALLET_ANNOUNCE,
        };
        use octo_protocol::NodeEnvelope;

        use super::envelope_v2::classify_envelope;

        // RFC-0981 Rule D9: charge the receiver-owned global inbound budget as
        // the FIRST statement of on_receive, before classify_envelope — and
        // therefore before the borsh decode, before check 5/10, before any
        // payload_kind exists. The charge is unconditional and pre-signature.
        // `TransportError` has no budget variant (FW-0981-10), so the refusal
        // is carried in `AdapterFailure`.
        if !self.inbound_budget.lock().unwrap().try_consume(1.0) {
            return Err(TransportError::BudgetExhausted);
        }

        // RFC-0981 FW-0981-8: refuse an over-ceiling frame after the D9 charge
        // and before `classify_envelope`, so a router reached by a dispatch
        // path that does not apply the transport ceiling still refuses it.
        if payload.len() > octo_transport::node_transport::MAX_INBOUND_PAYLOAD_BYTES {
            return Err(TransportError::PayloadTooLarge {
                measured: payload.len(),
                ceiling: octo_transport::node_transport::MAX_INBOUND_PAYLOAD_BYTES,
            });
        }

        // Empty payload is a contract violation per the existing
        // `handler_empty_payload_is_err` unit test — preserve the
        // `Err(EnvelopeConstruction)` behavior rather than silently
        // dropping (AC-4 only covers invalid borsh on the New path,
        // not zero-length payloads).
        if payload.is_empty() {
            return Err(TransportError::EnvelopeConstruction("empty payload".into()));
        }

        // Classify the inbound payload. RFC-0981 D10 removes the legacy
        // dispatch branch: a Legacy-classified frame is refused and no payload
        // kind is dispatched from a legacy discriminator. The refusal mapping
        // is FW-0981-10; `Unsupported` names the removed form.
        let envelope_form = classify_envelope(payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;

        match envelope_form {
            super::envelope_v2::EnvelopeForm::Legacy { .. } => {
                Err(TransportError::LegacyFormRemoved)
            }
            super::envelope_v2::EnvelopeForm::New(bytes) => {
                // Borsh-decode the RFC-0871 NodeEnvelope. The inner
                // `envelope.payload` carries the bincode-serialized
                // handler-specific payload.
                let envelope = match NodeEnvelope::try_from_slice(bytes) {
                    Ok(env) => env,
                    // AC-4: invalid borsh bytes that slipped past
                    // classify_envelope → silent drop. The D9 budget above was
                    // still charged.
                    Err(_) => return Ok(()),
                };

                // RFC-0981 Rule D11: call admit on the New branch after decode
                // and before any handler, refusing a frame admit rejects.
                // D4a: admit_with_signer surfaces the verified signer DID for
                // the handler-level sender binding (D4/D6).
                let node = self.upgrade_node()?;
                let signer = node
                    .dispatcher
                    .admit_with_signer(&envelope)
                    .map_err(protocol_refusal)?;

                // AC-3: unknown payload_kind UUID →
                // `Err(TransportError::AdapterFailure)` per RFC-0871
                // §Compatibility fail-closed. Each handler receives the
                // `NodeEnvelope` and the verified signer.
                match &envelope.payload_kind {
                    k if k == &QUOTA_FORWARD_REQUEST => {
                        self.handle_forward_request(&envelope, &signer, ctx).await
                    }
                    k if k == &QUOTA_FORWARD_RESPONSE => {
                        self.handle_forward_response(&envelope, &signer).await
                    }
                    k if k == &QUOTA_FORWARD_REJECT => {
                        self.handle_forward_reject(&envelope, &signer).await
                    }
                    k if k == &QUOTA_CAPACITY_GOSSIP => {
                        self.handle_capacity_gossip(&envelope, &signer).await
                    }
                    k if k == &QUOTA_CAPACITY_REQUEST => {
                        self.handle_capacity_request(&envelope, &signer, ctx).await
                    }
                    k if k == &QUOTA_ROUTER_ANNOUNCE => {
                        self.handle_router_announce(&envelope, &signer).await
                    }
                    // Every node namespace has its own announce payload
                    // kind (RFC-0871 §Node Role). An announce sent under a
                    // *service* kind is not routable, so each namespace's
                    // announce kind maps to the same handler here.
                    k if k == &WALLET_ANNOUNCE => {
                        self.handle_router_announce(&envelope, &signer).await
                    }
                    k if k == &IDENTITY_ANNOUNCE => {
                        self.handle_router_announce(&envelope, &signer).await
                    }
                    k if k == &REPUTATION_ANNOUNCE => {
                        self.handle_router_announce(&envelope, &signer).await
                    }
                    k if k == &CAPABILITY_ANNOUNCE => {
                        self.handle_router_announce(&envelope, &signer).await
                    }
                    k if k == &QUOTA_ROUTER_WITHDRAW => {
                        self.handle_router_withdraw(&envelope, &signer).await
                    }
                    _ => Err(TransportError::AdapterFailure(format!(
                        "unknown payload_kind UUID: {:?}",
                        envelope.payload_kind
                    ))),
                }
            }
        }
    }

    fn name(&self) -> &str {
        "quota-router-handler"
    }
}

impl QuotaRouterHandler {
    async fn handle_forward_request(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        _signer: &VerifiedSigner,
        ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let node = self.upgrade_node()?;
        let req: ForwardRequestPayload = deserialize(&envelope.payload)?;

        // HMAC verification (RFC-0870).
        //
        // **The default is verification, not trust.** This used to resolve an
        // unknown sender with `.unwrap_or(PeerTrust::Trusted)` and then verify
        // the HMAC only when the resolved level was `Verified` — so a sender
        // that was **not in the peer table at all**, a complete stranger, was
        // treated as unchecked and its `ForwardRequestPayload.hmac` was
        // treated as opaque bytes and never verified. The naming is inverted
        // too: `Trusted` means *unchecked* and `Verified` means *checked*, so
        // any reader of `PeerTrust::Trusted` reasonably concludes the opposite.
        //
        // Now: skipping verification requires an **explicit** `Trusted` entry
        // in `config.peers` for that sender. An unknown sender, and a sender
        // the transport did not identify at all, must present a valid HMAC.
        // Note that this makes A1a consequential in the safe direction: a
        // transport key id that misses `config.peers` (which is keyed by node
        // ids) now demands a valid HMAC instead of silently skipping it.
        //
        // The enum is not renamed here: `PeerTrust` is parsed from operator
        // configuration and from the CLI, so renaming a variant would change
        // that surface. The inversion is documented instead.
        let explicitly_trusted = ctx.sender_id.is_some_and(|sender_bytes| {
            let sender = RouterNodeId(sender_bytes);
            node.config
                .peers
                .iter()
                .find(|p| p.node_id == sender)
                .is_some_and(|p| p.trust_level == PeerTrust::Trusted)
        });
        if !explicitly_trusted && !req.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "forward request HMAC mismatch".into(),
            ));
        }

        // RFC-0981 D9a: both inbound call sites (the old per-peer `check_peer`
        // and the None-branch `check_consumer`) are re-keyed onto the single
        // node-scoped inbound spend bucket. Neither keys on a sender identity.
        //
        // On denial we send a `ForwardReject` with `RateLimited` reason
        // so the sender's `route()` resolves via the oneshot channel
        // instead of timing out.
        if !node.rate_limiter.lock().unwrap().check_inbound() {
            self.send_forward_reject(req.request_id, ForwardRejectReason::RateLimited)
                .await?;
            return Ok(());
        }

        if req.ttl == 0 {
            self.send_forward_reject(req.request_id, ForwardRejectReason::TtlExpired)
                .await?;
            return Ok(());
        }

        let action = {
            let local: Vec<ProviderCapacity> = node
                .config
                .providers
                .iter()
                .map(|p| ProviderCapacity::from_config(p, node.config.node_id))
                .collect();
            let peer_caps = node.gossip_cache.lock().unwrap().snapshot();
            let selection = node.select_destinations_with_state(
                &req.context,
                &local,
                &peer_caps,
                &node.config.policy,
            );

            match selection {
                SelectionState::Matched(destinations) => match destinations.first() {
                    Some(Destination::Local { provider, .. }) => {
                        DropAction::LocalDispatch(provider.clone())
                    }
                    Some(Destination::Remote { peer_id, .. }) => DropAction::Forward(*peer_id),
                    None => unreachable!(),
                },
                SelectionState::CapacityExhausted => {
                    DropAction::Reject(ForwardRejectReason::CapacityExhausted)
                }
                SelectionState::NoMatch => DropAction::Reject(ForwardRejectReason::NoProvider),
            }
        };

        match action {
            DropAction::Reject(reason) => {
                self.send_forward_reject(req.request_id, reason).await?;
            }
            DropAction::LocalDispatch(provider) => {
                // RFC-0982 Rule D8a: the local-dispatch branch is gated by the
                // same `max_concurrent_forwards` slot admission as the relay
                // branch, so a Broadcast-admitted request cannot force
                // unbounded concurrent provider work. A refusal answers with a
                // reject the origin can resolve.
                if !node.try_admit_relay_forward(req.request_id, monotonic_now()) {
                    if let Some(m) = &node.metrics {
                        m.record_outcome("rate_limited");
                    }
                    self.send_forward_reject(req.request_id, ForwardRejectReason::RateLimited)
                        .await?;
                    return Ok(());
                }
                let result = self
                    .provider
                    .completion(&req.context.model, &req.payload, &provider)
                    .await;
                let completion = match result {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        node.release_relay_forward(req.request_id);
                        return Err(TransportError::AdapterFailure(e.to_string()));
                    }
                };
                // RFC-0982 Rule D8a: the response size is bounded at a stated
                // constant; an over-ceiling response is refused as
                // `PayloadTooLarge` rather than broadcast.
                let outcome = if completion.len() > MAX_FORWARD_RESPONSE_BYTES {
                    self.send_forward_reject(req.request_id, ForwardRejectReason::PayloadTooLarge)
                        .await
                } else {
                    self.send_forward_response(req.request_id, completion).await
                };
                node.release_relay_forward(req.request_id);
                outcome?;
            }
            DropAction::Forward(peer_id) => {
                // The relay branch sends and returns: it holds no oneshot, so
                // nothing bounds how many relayed requests this node has
                // outstanding. The cap is the same one `route()` enforces,
                // and the refusal is a reject the origin can resolve rather
                // than a timeout it cannot tell from a dead peer.
                if !node.try_admit_relay_forward(req.request_id, monotonic_now()) {
                    if let Some(m) = &node.metrics {
                        m.record_outcome("rate_limited");
                    }
                    self.send_forward_reject(req.request_id, ForwardRejectReason::RateLimited)
                        .await?;
                    return Ok(());
                }
                if let Err(e) = self.relay_forward(&node, &req, peer_id).await {
                    // The slot is this node's own state, so a send that
                    // failed must not keep it: the request never left.
                    node.release_relay_forward(req.request_id);
                    return Err(e);
                }
            }
        }

        Ok(())
    }

    /// Deliver one hop of a relayed forward request.
    ///
    /// Split out of `handle_forward_request` so that **every** failure path
    /// returns to the caller, which frees the relay slot it admitted. A
    /// relay that admitted a slot and then failed inside the send would
    /// otherwise hold that slot until the timeout for a request that never
    /// left this node.
    async fn relay_forward(
        &self,
        node: &QuotaRouterNode,
        req: &ForwardRequestPayload,
        peer_id: RouterNodeId,
    ) -> Result<(), TransportError> {
        // RFC-0876 Rule G5.19: the hop names the peer it is for by
        // canonical DID, and the relay resolves that name to a node
        // id before it delivers. A name that resolves to no cached
        // peer is **not** forwarded.
        let destination_did = octo_protocol::node::canonical_did_from_key(peer_id.as_bytes());
        let resolved_peer = node
            .resolve_named_recipient(&destination_did)
            .map_err(|e| TransportError::AdapterFailure(e.to_string()))?;
        let fwd_bytes = {
            let mut fwd = req.clone();
            fwd.ttl -= 1;
            fwd.hop_count += 1;
            let body = bincode::serialize(&fwd)
                .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
            wrap_outbound_envelope_to(
                &node.identity_key,
                &node.config.network_id,
                octo_protocol::recipient::RecipientRef::Named(destination_did.clone()),
                octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
                body,
                u64::from(node.config.forwarding.max_ttl),
                octo_time::wall::SystemClock.unix_millis(),
            )
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?
        };
        // To the one peer the name resolved to, and to no other
        // peer (RFC-0876 Rule G5.19).
        node.transport
            .send_to_peer(&fwd_bytes, &SendContext::default(), resolved_peer.0)
            .await
    }

    async fn handle_forward_response(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        _signer: &VerifiedSigner,
    ) -> Result<(), TransportError> {
        let resp: ForwardResponsePayload = deserialize(&envelope.payload)?;
        let node = self.upgrade_node()?;
        // RFC-0982 Rule D7: an outcome completes or releases a relay slot on
        // `request_id` alone, and an outcome whose id matches no live entry
        // is refused — it completes and releases nothing.
        let live = node.pending_origin(resp.request_id).is_some()
            || node
                .relay_forwards
                .lock()
                .unwrap()
                .contains_key(&resp.request_id);
        if !live {
            return Err(TransportError::AdapterFailure(
                "forward response names no live request".into(),
            ));
        }
        // An outcome for a request this node relayed frees that relay's
        // slot; `release_relay_forward` is a no-op when the live entry was
        // this node's own pending request.
        node.release_relay_forward(resp.request_id);
        node.pending.complete(resp.request_id, resp.response);
        Ok(())
    }

    async fn handle_forward_reject(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        _signer: &VerifiedSigner,
    ) -> Result<(), TransportError> {
        let reject: ForwardRejectPayload = deserialize(&envelope.payload)?;
        let node = self.upgrade_node()?;
        // RFC-0982 Rule D7: a reject completes or frees a relay slot on
        // `request_id` alone, and an id naming no live entry is refused.
        let live = node.pending_origin(reject.request_id).is_some()
            || node
                .relay_forwards
                .lock()
                .unwrap()
                .contains_key(&reject.request_id);
        if !live {
            return Err(TransportError::AdapterFailure(
                "forward reject names no live request".into(),
            ));
        }
        // A relayed request the next hop refused is resolved too, so its
        // slot is freed here as well.
        node.release_relay_forward(reject.request_id);
        node.pending
            .reject(reject.request_id, reject.reason.clone());
        // RFC-0981 D5: `reject.peer_id` is payload-asserted and is not bound
        // by D4. It MUST NOT be used to address an outbound action, so no
        // outbound helper is driven from it here. (`request_capacity_from` is
        // a no-op today; if it is ever implemented, binding `reject.peer_id`
        // under D4 becomes mandatory first.)
        let _ = reject.peer_id;
        Ok(())
    }

    async fn handle_capacity_gossip(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        signer: &VerifiedSigner,
    ) -> Result<(), TransportError> {
        let gossip: CapacityGossipPayload = deserialize(&envelope.payload)?;
        if !gossip.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "capacity gossip HMAC mismatch".into(),
            ));
        }
        // RFC-0981 D4: `gossip.sender_id` is sender-bound — it MUST equal the
        // node id derived from the verified signing key.
        bind_sender_node_id(signer, gossip.sender_id)?;
        let node = self.upgrade_node()?;
        node.gossip_cache
            .lock()
            .unwrap()
            .merge(gossip.sender_id, gossip.capacities);
        // RFC-0981 D5: `known_peers` ids are payload-asserted and D4 does not
        // bind them; `try_add` inserts `PeerTrust::Untrusted`, never `Verified`.
        // FW-0981-2: one sender may insert at most
        // `MAX_GOSSIP_KNOWN_PEERS_PER_FRAME` ids per frame, attributed to the
        // sender so one sender cannot grow the cache past its own bound.
        let gossip_sender = gossip.sender_id;
        for peer_id in gossip
            .known_peers
            .into_iter()
            .take(MAX_GOSSIP_KNOWN_PEERS_PER_FRAME)
        {
            node.peer_cache
                .lock()
                .unwrap()
                .try_add_from(gossip_sender, peer_id);
        }
        Ok(())
    }

    async fn handle_router_announce(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        signer: &VerifiedSigner,
    ) -> Result<(), TransportError> {
        // The announce body is borsh-encoded (RFC-0871 §Algorithms).
        let announce: RouterAnnouncePayload = borsh::from_slice(&envelope.payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        if !announce.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "router announce HMAC mismatch".into(),
            ));
        }
        if announce.version != octo_protocol::node::ANNOUNCE_PAYLOAD_VERSION {
            return Err(TransportError::AdapterFailure(format!(
                "unsupported announce version: {}",
                announce.version
            )));
        }
        // RFC-0981 D4 (all five announce kinds): `announce.node_id` is
        // sender-bound — it MUST equal the node id derived from the verified
        // signing key. Only after this check may the announce enter the peer
        // cache as `Verified` (D5).
        bind_sender_node_id(signer, announce.node_id)?;
        // The announce's own timestamp decides how long it may be cached, so
        // it is checked against this node's clock before it is cached at all:
        // an announce stamped far in the future would otherwise never expire,
        // and a captured one would keep re-inserting a withdrawn peer.
        let now_ms = octo_time::wall::SystemClock.unix_millis();
        if !super::announce_is_fresh(announce.timestamp_ms, now_ms) {
            return Err(TransportError::AdapterFailure(format!(
                "router announce timestamp {} is outside the freshness window",
                announce.timestamp_ms
            )));
        }
        let node = self.upgrade_node()?;
        // The router extension carries the provider inventory. A node that
        // serves no router kinds (a wallet, a resolver) carries no router
        // extension, and there is nothing to merge.
        if let Ok(extension) = super::announce::router_extension(&announce) {
            node.gossip_cache
                .lock()
                .unwrap()
                .merge(announce.node_id, extension.capacities.clone());
            node.peer_cache
                .lock()
                .unwrap()
                .add_direct(announce.node_id, extension.capacities);
        }
        // RFC-0871 §Node Role: a node's role IS the set of payload kinds it
        // serves. The announce is cached against those kinds, not against a
        // model name — the previous model-overlap gate dropped every
        // announce from a node that served no LLM models (a wallet, for
        // instance) even though the announce was perfectly valid.
        node.peer_cache.lock().unwrap().add_announced(
            announce.node_id,
            &announce.served_payload_kinds,
            announce.timestamp_ms,
        );
        Ok(())
    }

    async fn handle_capacity_request(
        &self,
        _envelope: &octo_protocol::NodeEnvelope,
        _signer: &VerifiedSigner,
        _ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let node = self.upgrade_node()?;
        // RFC-0982 Rule D8: a capacity-request reply is a mesh-wide broadcast,
        // so it emits only when both hold — the reply's `known_peers` list is
        // capped at `MAX_CAPACITY_REPLY_PEERS`, and the receiver's own global
        // reply budget has a remaining allowance, which the reply decrements.
        // When the budget is exhausted the request is refused and no reply is
        // emitted.
        if !self.reply_budget.lock().unwrap().try_consume(1.0) {
            return Ok(());
        }
        let mut gossip = node.build_capacity_gossip();
        gossip.known_peers.truncate(MAX_CAPACITY_REPLY_PEERS);
        let body = bincode::serialize(&gossip)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let payload_bytes = wrap_outbound_envelope(
            &node.identity_key,
            &node.config.network_id,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        node.transport
            .send_best(&payload_bytes, &SendContext::default())
            .await
    }

    async fn handle_router_withdraw(
        &self,
        envelope: &octo_protocol::NodeEnvelope,
        signer: &VerifiedSigner,
    ) -> Result<(), TransportError> {
        let withdraw: RouterWithdrawPayload = deserialize(&envelope.payload)?;
        if !withdraw.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "router withdraw HMAC mismatch".into(),
            ));
        }
        // RFC-0981 D4/D6: a withdraw may only withdraw its sender — the
        // asserted `node_id` MUST equal the node id derived from the verified
        // signing key, or the frame is refused `SenderSignerMismatch`.
        bind_sender_node_id(signer, withdraw.node_id)?;
        let node = self.upgrade_node()?;
        node.peer_cache.lock().unwrap().remove(withdraw.node_id);
        Ok(())
    }

    async fn send_forward_response(
        &self,
        request_id: [u8; 32],
        response: Vec<u8>,
    ) -> Result<(), TransportError> {
        // v1: uses send_best which broadcasts. F8 (per-peer routing)
        // will replace with targeted send to origin_node.
        let node = self.upgrade_node()?;
        let payload = ForwardResponsePayload {
            request_id,
            response,
            executed_by: node.primary_provider_id(),
            latency_ms: 0,
        };
        let body = bincode::serialize(&payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let payload_bytes = wrap_outbound_envelope(
            &node.identity_key,
            &node.config.network_id,
            octo_protocol::payload_kind::QUOTA_FORWARD_RESPONSE,
            body,
            60,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        node.transport
            .send_best(&payload_bytes, &SendContext::default())
            .await
    }

    async fn send_forward_reject(
        &self,
        request_id: [u8; 32],
        reason: ForwardRejectReason,
    ) -> Result<(), TransportError> {
        let node = self.upgrade_node()?;
        let payload = ForwardRejectPayload {
            request_id,
            peer_id: node.config.node_id,
            reason,
        };
        let body = bincode::serialize(&payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        let payload_bytes = wrap_outbound_envelope(
            &node.identity_key,
            &node.config.network_id,
            octo_protocol::payload_kind::QUOTA_FORWARD_REJECT,
            body,
            60,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;
        node.transport
            .send_best(&payload_bytes, &SendContext::default())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::envelope_v2;
    use crate::node::provider::{ProviderAuth, ProviderConfig, RouterNodeId};
    use crate::node::ratelimit;
    use crate::node::request::{ForwardingConfig, RequestContext, RoutingPolicy};
    use crate::node::QuotaRouterNode;
    use ed25519_dalek::{Signer, SigningKey};
    use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
    use octo_protocol::payload_kind::PayloadKindId;
    use octo_protocol::recipient::RecipientRef;
    use octo_time::wall::WallClock;
    use rand::RngCore;
    use std::sync::Arc;

    /// A sender that actually transmits, so a test whose subject is the
    /// handler's decision is not asserting against a placeholder's lie.
    ///
    /// The default builder installs `LocalProviderSender`, which transmits
    /// nothing and now **refuses** rather than answering `Ok(())`. A handler
    /// test that ends in an outbound envelope — a forward response, a forward
    /// reject — needs a sender that can carry what the handler decided to send,
    /// or the test asserts that a node with no carrier is a working node.
    struct CapturingSender {
        sent: std::sync::Mutex<Vec<Vec<u8>>>,
        /// What the sender was asked to deliver to **one** named peer, which
        /// is the relay branch's path. Kept apart from the fan-out so a test
        /// can tell a relayed forward from a broadcast reject.
        peer_sent: std::sync::Mutex<Vec<([u8; 32], Vec<u8>)>>,
    }

    #[async_trait]
    impl octo_transport::sender::NetworkSender for CapturingSender {
        async fn send(&self, payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            self.sent.lock().unwrap().push(payload.to_vec());
            Ok(())
        }
        async fn send_to_peer(
            &self,
            peer: [u8; 32],
            payload: &[u8],
            _ctx: &SendContext,
        ) -> Result<(), TransportError> {
            self.peer_sent
                .lock()
                .unwrap()
                .push((peer, payload.to_vec()));
            Ok(())
        }
        fn name(&self) -> &str {
            "capturing-test-sender"
        }
        fn is_healthy(&self) -> bool {
            true
        }
    }

    fn capturing_sender() -> Arc<CapturingSender> {
        Arc::new(CapturingSender {
            sent: std::sync::Mutex::new(Vec::new()),
            peer_sent: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn make_node_with_sender() -> (Arc<QuotaRouterNode>, Arc<CapturingSender>) {
        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender.clone() as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig::default())
            .transport(transport)
            .build()
            .unwrap();
        (node, sender)
    }

    fn make_node() -> Arc<QuotaRouterNode> {
        make_node_with_sender().0
    }

    /// The mesh HMAC key the node derives from its shared secret.
    fn network_key_for(node: &QuotaRouterNode) -> [u8; 32] {
        octo_protocol::node::derive_network_key(
            &node.config.network_secret,
            &node.config.network_id,
        )
        .expect("hkdf")
    }

    fn make_ctx() -> ReceiveContext {
        ReceiveContext {
            source_transport: "test".into(),
            mission_id: [0u8; 32],
            sender_id: None,
        }
    }

    fn make_request_ctx(model: &str) -> RequestContext {
        RequestContext {
            model: model.to_string(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        }
    }

    /// A deterministic Ed25519 identity seed for a test sender/peer.
    fn sender_key(seed: u8) -> [u8; 32] {
        [seed; 32]
    }

    /// The node id derived from an identity key (public key bytes).
    fn node_id_for_key(key: &[u8; 32]) -> RouterNodeId {
        RouterNodeId(SigningKey::from_bytes(key).verifying_key().to_bytes())
    }

    /// Build a signed `New`-form `NodeEnvelope` addressed to `recipient` with
    /// an explicit expiry, encoded for the wire.
    fn signed_envelope_with_expiry(
        recipient: RecipientRef,
        key: &[u8; 32],
        kind: PayloadKindId,
        body: Vec<u8>,
        expires_at: u64,
    ) -> Vec<u8> {
        let from_did = envelope_v2::node_signature_did(key);
        let mut nonce = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut nonce);
        let mut env = octo_protocol::NodeEnvelope::build(
            from_did.clone(),
            recipient,
            kind,
            body,
            vec![],
            nonce,
            expires_at,
            octo_protocol::envelope::VERSION_TAG_V2,
        )
        .expect("envelope");
        let preimage =
            octo_protocol::signature_preimage(&env.envelope_id, from_did.as_str(), &env.payload);
        let sig = SigningKey::from_bytes(key).sign(&preimage);
        env.authorization = vec![Authorization::Signature {
            signer_did: from_did,
            sig: Ed25519SignatureBytes::from_signature(&sig),
        }];
        envelope_v2::encode_node_envelope(&env).expect("encode")
    }

    /// Build a signed `New`-form frame addressed to `node` with a live TTL.
    fn signed_envelope_to(
        node: &QuotaRouterNode,
        key: &[u8; 32],
        kind: PayloadKindId,
        body: Vec<u8>,
        ttl_secs: u64,
    ) -> Vec<u8> {
        let now = octo_time::wall::SystemClock.unix_millis();
        signed_envelope_with_expiry(
            RecipientRef::Direct(node.config.node_id.0),
            key,
            kind,
            body,
            now.saturating_add(ttl_secs.saturating_mul(1000)),
        )
    }

    /// Build a signed `New`-form frame addressed to `node` that is already
    /// expired (for the D11 admit-refusal vector).
    fn expired_envelope_to(
        node: &QuotaRouterNode,
        key: &[u8; 32],
        kind: PayloadKindId,
        body: Vec<u8>,
    ) -> Vec<u8> {
        let now = octo_time::wall::SystemClock.unix_millis();
        signed_envelope_with_expiry(
            RecipientRef::Direct(node.config.node_id.0),
            key,
            kind,
            body,
            now.saturating_sub(1_000),
        )
    }

    fn forward_request_body(
        node: &QuotaRouterNode,
        request_id: [u8; 32],
        model: &str,
        ttl: u8,
        valid_hmac: bool,
    ) -> Vec<u8> {
        let mut req = super::super::forward::ForwardRequestPayload {
            request_id,
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx(model),
            payload: b"test".to_vec(),
            ttl,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        if valid_hmac {
            req.hmac = req.compute_hmac(&network_key_for(node));
        }
        bincode::serialize(&req).expect("bincode request")
    }

    #[tokio::test]
    async fn handler_unknown_discriminator_is_ok() {
        let node = make_node();
        let ctx = make_ctx();
        let r = node.receive(&[0xFF], &ctx).await;
        assert!(r.is_ok());
    }

    #[tokio::test]
    async fn handler_empty_payload_is_err() {
        let node = make_node();
        let ctx = make_ctx();
        let r = node.receive(&[], &ctx).await;
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn handle_forward_request_ttl_zero_rejects() {
        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x33);
        let body = forward_request_body(&node, [1u8; 32], "gpt-4o", 0, true);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
        assert_eq!(sender.sent.lock().unwrap().len(), 1);
    }

    /// An unidentified sender with no valid HMAC is refused.
    #[tokio::test]
    async fn handle_forward_request_without_a_valid_hmac_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x33);
        let body = forward_request_body(&node, [9u8; 32], "gpt-4o", 3, false);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err(), "an unsigned forward request must be refused");
    }

    #[tokio::test]
    async fn handle_forward_request_no_provider_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x33);
        let body = forward_request_body(&node, [2u8; 32], "unsupported-model", 3, true);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    #[tokio::test]
    async fn handle_forward_request_local_dispatch() {
        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x33);
        let body = forward_request_body(&node, [3u8; 32], "gpt-4o", 3, true);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
        assert_eq!(sender.sent.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn handle_capacity_gossip_invalid_hmac_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x55);
        let gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: node_id_for_key(&key),
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![],
            hmac: [0u8; 32],
        };
        let body = bincode::serialize(&gossip).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        // HMAC mismatch → Err
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn handle_capacity_gossip_valid_hmac_merges() {
        let node = make_node();
        let network_key = network_key_for(&node);
        let ctx = make_ctx();
        let key = sender_key(0x55);
        let sender_id = node_id_for_key(&key);
        let mut gossip = super::super::gossip::CapacityGossipPayload {
            sender_id,
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![],
            hmac: [0u8; 32],
        };
        gossip.hmac = gossip.compute_hmac(&network_key);
        let body = bincode::serialize(&gossip).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
        let snap = node.gossip_cache.lock().unwrap().snapshot();
        assert!(snap.iter().any(|(id, _)| *id == sender_id));
    }

    #[tokio::test]
    async fn handle_capacity_request_replies() {
        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x55);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_REQUEST,
            vec![],
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
        assert_eq!(sender.sent.lock().unwrap().len(), 1);
    }

    /// Wrap an announce payload in a signed `NodeEnvelope` addressed to the
    /// node under test, signed by `signer_key`.
    fn announce_envelope(
        node: &QuotaRouterNode,
        signer_key: &[u8; 32],
        announce: &RouterAnnouncePayload,
    ) -> Vec<u8> {
        let body = borsh::to_vec(announce).expect("borsh");
        signed_envelope_to(
            node,
            signer_key,
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            body,
            60,
        )
    }

    fn fresh_announce(node: &QuotaRouterNode, peer_id: RouterNodeId) -> RouterAnnouncePayload {
        let key = network_key_for(node);
        super::super::announce::RouterAnnounceBuilder::new(
            peer_id,
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .supported_models(vec![])
        .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
        .build(&key)
    }

    #[tokio::test]
    async fn handle_router_announce_invalid_hmac_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x60);
        let announce = super::super::announce::RouterAnnounceBuilder::new(
            node_id_for_key(&key),
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(100)
        .build(&[0u8; 32]);
        let payload = announce_envelope(&node, &key, &announce);
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err());
    }

    /// A wallet announces the payload kinds it serves. The announce must
    /// be accepted and cached even though it carries no LLM model
    /// inventory — the model-overlap gate used to drop exactly this kind
    /// of announce.
    #[tokio::test]
    async fn handle_router_announce_caches_served_kinds_without_model_overlap() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x60);
        let peer_id = node_id_for_key(&key);
        let announce = fresh_announce(&node, peer_id);
        let payload = announce_envelope(&node, &key, &announce);
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok(), "a valid announce must be accepted");
        let kinds = node
            .peer_cache
            .lock()
            .unwrap()
            .served_payload_kinds(&peer_id)
            .to_vec();
        assert!(
            kinds.contains(&octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP),
            "the announced served kinds must be cached, got {kinds:?}"
        );
    }

    /// AC2 — an announce stamped outside the freshness window is refused
    /// before it is cached, so a captured announce cannot keep re-inserting
    /// a withdrawn peer.
    #[tokio::test]
    async fn handle_router_announce_outside_the_freshness_window_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x60);
        let peer_id = node_id_for_key(&key);
        let net_key = network_key_for(&node);
        let stale = super::super::announce::RouterAnnounceBuilder::new(
            peer_id,
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(100)
        .build(&net_key);
        let payload = announce_envelope(&node, &key, &stale);
        assert!(
            node.receive(&payload, &ctx).await.is_err(),
            "an announce older than the TTL must be refused"
        );

        let ahead = super::super::announce::RouterAnnounceBuilder::new(
            peer_id,
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(u64::MAX)
        .build(&net_key);
        let payload = announce_envelope(&node, &key, &ahead);
        assert!(
            node.receive(&payload, &ctx).await.is_err(),
            "an announce stamped at the maximum must be refused"
        );

        assert!(
            node.peer_cache.lock().unwrap().direct_ids().is_empty(),
            "a refused announce must cache nothing"
        );
    }

    // ── RFC-0981 test vectors ───────────────────────────────────────────────

    /// TV-0981-7 (D4) — an announce whose `node_id` is not derived from the
    /// signing key is refused `SenderSignerMismatch`.
    #[tokio::test]
    async fn tv_0981_7_announce_node_id_not_derived_from_signing_key_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let signer_key = sender_key(0x61);
        let asserted = node_id_for_key(&sender_key(0x62));
        let announce = fresh_announce(&node, asserted);
        let payload = announce_envelope(&node, &signer_key, &announce);
        let err = node
            .receive(&payload, &ctx)
            .await
            .expect_err("mismatched announce node_id must be refused");
        assert!(
            err.to_string().contains("does not name the signing key"),
            "expected SenderSignerMismatch mapped to TransportError, got {err}"
        );
        assert!(
            node.peer_cache.lock().unwrap().direct_ids().is_empty(),
            "a mismatched announce must cache nothing"
        );
    }

    /// TV-0981-8 (D4) — a gossip whose `sender_id` is not derived from the
    /// signing key is refused `SenderSignerMismatch`.
    #[tokio::test]
    async fn tv_0981_8_gossip_sender_id_not_derived_from_signing_key_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x63);
        let asserted = node_id_for_key(&sender_key(0x64));
        let mut gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: asserted,
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![],
            hmac: [0u8; 32],
        };
        gossip.hmac = gossip.compute_hmac(&network_key_for(&node));
        let body = bincode::serialize(&gossip).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
        );
        let err = node
            .receive(&payload, &ctx)
            .await
            .expect_err("mismatched gossip sender_id must be refused");
        assert!(
            err.to_string().contains("does not name the signing key"),
            "expected SenderSignerMismatch mapped to TransportError, got {err}"
        );
        assert!(node.gossip_cache.lock().unwrap().snapshot().is_empty());
    }

    /// TV-0981-9 (D5) — a peer id in gossip's `known_peers` never enters the
    /// peer cache as `Verified`; a signer-derived announce id may.
    #[tokio::test]
    async fn tv_0981_9_gossip_known_peers_never_verified_but_signer_derived_announce_is() {
        let node = make_node();
        let ctx = make_ctx();
        let known_peer = RouterNodeId([0x77; 32]);

        // Gossip carrying a payload-asserted known_peers id.
        let gossip_key = sender_key(0x65);
        let gossip_sender = node_id_for_key(&gossip_key);
        let mut gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: gossip_sender,
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![known_peer],
            hmac: [0u8; 32],
        };
        gossip.hmac = gossip.compute_hmac(&network_key_for(&node));
        let body = bincode::serialize(&gossip).unwrap();
        let payload = signed_envelope_to(
            &node,
            &gossip_key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("gossip with a matching sender_id is admitted");
        assert_ne!(
            node.peer_cache.lock().unwrap().trust_level(&known_peer),
            Some(PeerTrust::Verified),
            "a payload-asserted known_peers id must not enter as Verified (D5)"
        );

        // Announce whose node_id equals the signer-derived id.
        let announce_key = sender_key(0x66);
        let announce_node_id = node_id_for_key(&announce_key);
        let announce = fresh_announce(&node, announce_node_id);
        let payload = announce_envelope(&node, &announce_key, &announce);
        node.receive(&payload, &ctx)
            .await
            .expect("a signer-derived announce is admitted");
        assert_eq!(
            node.peer_cache
                .lock()
                .unwrap()
                .trust_level(&announce_node_id),
            Some(PeerTrust::Verified),
            "a signer-derived announce id may enter as Verified (D5)"
        );
    }

    /// TV-0981-10 (D6) — a withdraw naming another node is refused
    /// `SenderSignerMismatch`, and withdraw only removes the sender's own id.
    #[tokio::test]
    async fn tv_0981_10_withdraw_naming_another_node_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let victim = RouterNodeId([0x7a; 32]);
        node.peer_cache.lock().unwrap().add_direct(victim, vec![]);
        let attacker = sender_key(0x67);
        let net_key = network_key_for(&node);
        let mut withdraw = super::super::announce::RouterWithdrawPayload {
            node_id: victim,
            reason: super::super::announce::WithdrawReason::Graceful,
            timestamp_ms: 100,
            hmac: [0u8; 32],
        };
        withdraw.hmac = withdraw.compute_hmac(&net_key);
        let body = bincode::serialize(&withdraw).unwrap();
        let payload = signed_envelope_to(
            &node,
            &attacker,
            octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
            body,
            60,
        );
        let err = node
            .receive(&payload, &ctx)
            .await
            .expect_err("withdraw of another node must be refused");
        assert!(
            err.to_string().contains("does not name the signing key"),
            "expected SenderSignerMismatch mapped to TransportError, got {err}"
        );
        assert!(
            node.peer_cache
                .lock()
                .unwrap()
                .direct_ids()
                .contains(&victim),
            "a refused withdraw must not remove the victim"
        );
    }

    /// TV-0981-17 (D10) — a legacy-discriminator frame of any kind is refused.
    #[tokio::test]
    async fn tv_0981_17_legacy_discriminator_frame_of_any_kind_is_refused() {
        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        for disc in [0xC3u8, 0xC4, 0xC5, 0xC6, 0xC7, 0xCA, 0xCB] {
            let payload = [disc, 0x01, 0x02, 0x03];
            let r = node.receive(&payload, &ctx).await;
            assert!(
                matches!(r, Err(TransportError::LegacyFormRemoved)),
                "legacy disc 0x{disc:02X} must be refused, got {r:?}"
            );
        }
        assert!(
            sender.sent.lock().unwrap().is_empty(),
            "no legacy frame may reach a handler"
        );
    }

    /// TV-0981-22 (D9) — an empty payload, a failed borsh decode, and a frame
    /// of an unknown kind each consume the global budget, because the charge
    /// is the first statement of `on_receive`.
    #[tokio::test]
    async fn tv_0981_22_unclassified_frames_still_consume_the_global_budget() {
        let node = make_node();
        let ctx = make_ctx();
        node.handler.set_inbound_budget(3.0, 0.0);

        // 1. empty payload (consumes one unit; refused as EnvelopeConstruction)
        let r = node.receive(&[], &ctx).await;
        assert!(matches!(r, Err(TransportError::EnvelopeConstruction(_))));

        // 2. a frame that fails borsh decode (classifies New, consumes one)
        let _ = node.receive(&[0x00, 0x01, 0x02], &ctx).await;

        // 3. a frame of an unknown kind (valid envelope, admit rejects it,
        //    consumes one)
        let key = sender_key(0x68);
        let unknown = PayloadKindId::from_bytes([0xEE; 16]);
        let payload = signed_envelope_to(&node, &key, unknown, vec![1, 2, 3], 60);
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err(), "unknown payload kind must be refused");

        // The budget is now exhausted: the next frame is refused at the first
        // statement of on_receive, before classification.
        let r = node.receive(&[], &ctx).await;
        let err = r.expect_err("budget must be exhausted");
        assert!(
            matches!(err, TransportError::BudgetExhausted),
            "expected the budget refusal, got {err}"
        );
    }

    /// FW-0981-8: a frame over the transport ceiling is refused before
    /// classification and after the D9 budget charge.
    #[tokio::test]
    async fn fw_0981_8_over_ceiling_frame_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let payload = vec![0u8; octo_transport::node_transport::MAX_INBOUND_PAYLOAD_BYTES + 1];
        let err = node
            .receive(&payload, &ctx)
            .await
            .expect_err("an over-ceiling frame must be refused");
        assert!(
            matches!(err, TransportError::PayloadTooLarge { measured, ceiling }
                if measured == octo_transport::node_transport::MAX_INBOUND_PAYLOAD_BYTES + 1
                    && ceiling == octo_transport::node_transport::MAX_INBOUND_PAYLOAD_BYTES),
            "got {err:?}"
        );
    }

    /// FW-0981-10: a handler-level protocol refusal names the refusing
    /// ProtocolError class, and the budget and legacy refusals have their own
    /// variants.
    #[tokio::test]
    async fn fw_0981_10_protocol_refusal_names_the_protocol_error_class() {
        let (node, _sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x71);
        // An announce whose asserted node_id is not the signer-derived id.
        let announce = fresh_announce(&node, RouterNodeId([0x7fu8; 32]));
        let payload = announce_envelope(&node, &key, &announce);
        let err = node
            .receive(&payload, &ctx)
            .await
            .expect_err("a mismatched announce must be refused");
        assert!(
            matches!(&err, TransportError::ProtocolRefusal { class, .. }
                if class == "SenderSignerMismatch"),
            "got {err:?}"
        );
    }

    /// TV-0981-24 (D9a) — an inbound flood does not rate-limit the node's own
    /// `route()`, because inbound and outbound buckets are separate.
    #[tokio::test]
    async fn tv_0981_24_inbound_flood_does_not_rate_limit_route() {
        let node = make_node();
        let ctx = make_ctx();
        *node.rate_limiter.lock().unwrap() = ratelimit::RateLimiter::new(0, 2);
        let key = sender_key(0x69);

        for i in 0u8..3 {
            let body = forward_request_body(&node, [0x10 + i; 32], "gpt-4o", 3, true);
            let payload = signed_envelope_to(
                &node,
                &key,
                octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
                body,
                60,
            );
            let r = node.receive(&payload, &ctx).await;
            assert!(
                r.is_ok(),
                "forward {i} must be answered (possibly RateLimited)"
            );
        }

        // The inbound bucket (burst 2) is exhausted, but the outbound route()
        // bucket is untouched.
        let context = make_request_ctx("gpt-4o");
        let r = node.route(&context, b"test").await;
        assert!(
            r.is_ok(),
            "an inbound flood must not rate-limit the node's own route(), got {r:?}"
        );
    }

    /// TV-0981-32 (FW-0981-2) — one gossip sender processes at most
    /// `MAX_GOSSIP_KNOWN_PEERS_PER_FRAME` `known_peers` ids per frame, and the
    /// peer cache holds at most `MAX_DISCOVERED_PEERS_PER_SENDER` discovered
    /// entries for that sender.
    #[tokio::test]
    async fn tv_0981_32_gossip_known_peers_is_capped_per_frame_and_per_sender() {
        let node = make_node();
        let ctx = make_ctx();
        let gossip_key = sender_key(0x67);
        let gossip_sender = node_id_for_key(&gossip_key);
        let known_peers: Vec<RouterNodeId> = (0u8..40).map(|i| RouterNodeId([i; 32])).collect();
        let mut gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: gossip_sender,
            timestamp: 100,
            capacities: vec![],
            known_peers: known_peers.clone(),
            hmac: [0u8; 32],
        };
        gossip.hmac = gossip.compute_hmac(&network_key_for(&node));
        let body = bincode::serialize(&gossip).unwrap();
        let payload = signed_envelope_to(
            &node,
            &gossip_key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_GOSSIP,
            body,
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("gossip with a matching sender_id is admitted");

        let cache = node.peer_cache.lock().unwrap();
        let owned = cache
            .discovered
            .values()
            .filter(|info| info.discovered_by == Some(gossip_sender))
            .count();
        assert_eq!(
            owned,
            crate::node::MAX_DISCOVERED_PEERS_PER_SENDER,
            "one sender must hold at most its own discovered bound"
        );
        // With the sender's own bound evicting its oldest entries, the last id
        // the frame processes is index 31: index 31 is retained, and index 32
        // was never seen because the per-frame cap stopped at 32.
        assert!(
            cache.trust_level(&known_peers[31]).is_some(),
            "the 32nd known peer must be processed"
        );
        assert!(
            cache.trust_level(&known_peers[32]).is_none(),
            "a known_peers id past the per-frame cap must never be processed"
        );
    }

    /// TV-0981-30 (D11) — a `New`-form frame whose `admit` fails never
    /// reaches a handler.
    #[tokio::test]
    async fn tv_0981_30_frame_rejected_by_admit_never_reaches_a_handler() {
        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x6a);
        // A forward request that a handler would answer with a response.
        let body = forward_request_body(&node, [0xAA; 32], "gpt-4o", 3, true);
        let payload = expired_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err(), "expired envelope must be refused by admit");
        assert!(
            sender.sent.lock().unwrap().is_empty(),
            "a frame admit rejects must never reach a handler"
        );
    }

    // ── retained handler tests ──────────────────────────────────────────────

    /// AC4 — a route that times out leaves no pending entry.
    #[tokio::test]
    async fn a_timed_out_route_leaves_no_pending_entry() {
        use crate::node::provider::{ModelPricing, ProviderCapacity, ProviderHealth, ProviderId};
        use std::time::Duration;

        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender.clone() as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig {
                max_ttl: 3,
                max_concurrent_forwards: 4,
                forward_timeout: Duration::from_millis(10),
                max_payload_bytes: 1 << 20,
            })
            .transport(transport)
            .build()
            .unwrap();

        let peer = RouterNodeId([5u8; 32]);
        node.peer_cache.lock().unwrap().add_direct(peer, vec![]);
        node.gossip_cache.lock().unwrap().merge(
            peer,
            vec![ProviderCapacity {
                provider_id: ProviderId([7u8; 32]),
                provider_name: "anthropic".into(),
                router_node_id: peer,
                models: vec!["claude-3".into()],
                requests_remaining: 10,
                pricing: vec![ModelPricing {
                    model: "claude-3".into(),
                    price_per_1k_tokens: 3,
                }],
                status: ProviderHealth::Healthy,
                latency_ms: 200,
                success_rate_bps: 9500,
                last_updated: 0,
            }],
        );

        let context = RequestContext {
            model: "claude-3".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };

        let err = node.route(&context, b"payload").await.unwrap_err();
        assert!(
            matches!(err, crate::node::RouterNodeError::ForwardTimeout),
            "expected the timeout branch, got {err:?}"
        );
        assert_eq!(
            node.pending.len(),
            0,
            "the timeout branch must leave no pending entry"
        );
    }

    /// AC3 — the sweep runs on the `route()` path, so an entry whose
    /// `route()` future was dropped by its caller cannot occupy the registry
    /// for ever.
    #[tokio::test]
    async fn route_sweeps_a_pending_entry_no_exit_path_removed() {
        use std::time::Duration;

        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig {
                max_ttl: 3,
                max_concurrent_forwards: 4,
                forward_timeout: Duration::from_millis(10),
                max_payload_bytes: 1 << 20,
            })
            .build()
            .unwrap();

        tokio::time::sleep(Duration::from_millis(1_100)).await;
        let (tx, _rx) = tokio::sync::oneshot::channel();
        node.pending
            .insert_at([9u8; 32], tx, RouterNodeId([1u8; 32]), 0);
        assert_eq!(node.pending.len(), 1);

        let context = RequestContext {
            model: "gpt-4o".into(),
            preferred_provider: None,
            model_group: None,
            input_tokens: None,
            max_output_tokens: None,
            tags: None,
            max_price_per_1k_tokens: None,
            max_latency_ms: None,
            policy_override: None,
            consumer_id: [0u8; 32],
            priority: 0,
            deadline: None,
        };
        let result = node.route(&context, b"test").await;
        assert!(
            result.is_ok(),
            "the local route must succeed, got {result:?}"
        );

        assert_eq!(
            node.pending.len(),
            0,
            "route() must sweep an entry no exit path removed"
        );
    }

    #[tokio::test]
    async fn handle_router_withdraw_invalid_hmac_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x6b);
        let withdraw = super::super::announce::RouterWithdrawPayload {
            node_id: node_id_for_key(&key),
            reason: super::super::announce::WithdrawReason::Graceful,
            timestamp_ms: 100,
            hmac: [0u8; 32],
        };
        let body = bincode::serialize(&withdraw).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_ROUTER_WITHDRAW,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err());
    }

    /// TV-0982-8: an outcome naming a `request_id` that matches no live entry
    /// is refused and completes or rejects nothing (RFC-0982 D7).
    #[tokio::test]
    async fn handle_forward_response_unknown_id_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let key = sender_key(0x6c);
        let resp = super::super::forward::ForwardResponsePayload {
            request_id: [99u8; 32],
            response: b"result".to_vec(),
            executed_by: super::super::provider::ProviderId([1u8; 32]),
            latency_ms: 100,
        };
        let body = bincode::serialize(&resp).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_RESPONSE,
            body,
            60,
        );
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err(), "an outcome for no live entry must be refused");
    }

    /// Regression: the router announce extension must borsh round-trip
    /// when it carries a pricing policy.
    #[test]
    fn router_announce_payload_pricing_policy_roundtrip() {
        use super::super::announce::{RouterAnnounceBuilder, RouterAnnouncePayload};
        use super::super::provider::NetworkId;

        let announce = RouterAnnounceBuilder::new(RouterNodeId([1u8; 32]), NetworkId([2u8; 32]))
            .pricing_policy(Some(super::super::announce::PricingPolicy {
                drain_per_query: octo_determin::Dqa::new(100, 0).expect("dqa"),
                accepted_payment_capabilities: vec![[0u8; 16]],
                settlement_recipient: None,
            }))
            .timestamp_ms(100)
            .build(&[42u8; 32]);
        let bytes = borsh::to_vec(&announce).expect("serialize");
        let back: RouterAnnouncePayload = borsh::from_slice(&bytes).expect("deserialize");
        let extension = super::super::announce::router_extension(&back).expect("extension");
        assert_eq!(
            extension.pricing_policy.as_ref().map(|p| p.drain_per_query),
            Some(octo_determin::Dqa::new(100, 0).expect("dqa"))
        );
    }

    /// Regression gate for the R3-2 authentication defect.
    #[test]
    fn no_defaulted_peer_trust_on_an_authentication_decision() {
        use std::path::{Path, PathBuf};

        let unwrap_or = ["unwrap", "_or(PeerTrust::"].concat();
        let unwrap_or_else = ["unwrap", "_or_else(|| PeerTrust::"].concat();
        let or_insert = ["or_insert", "_with(|| PeerTrust::"].concat();
        let needles = [
            unwrap_or.as_str(),
            unwrap_or_else.as_str(),
            or_insert.as_str(),
        ];

        fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
            let entries = std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
            for entry in entries {
                let entry = entry.expect("dir entry");
                let path = entry.path();
                if path.is_dir() {
                    rust_files(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }

        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);

        assert!(
            files.len() >= 20,
            "expected to scan the crate's sources, found only {} under {}",
            files.len(),
            src.display()
        );

        let mut checked = 0usize;
        for path in &files {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            for (idx, line) in text.lines().enumerate() {
                let code = match line.find("//") {
                    Some(at) => &line[..at],
                    None => line,
                };
                for needle in needles {
                    if code.contains(needle) {
                        panic!(
                            "a PeerTrust default was introduced on an authentication \
                             decision: {}:{} matches `{needle}`\n  {line}\n\
                             Skipping verification must require an explicit entry in \
                             config.peers, never a default.",
                            path.display(),
                            idx + 1
                        );
                    }
                }
                checked += 1;
            }
        }

        assert!(
            checked >= 1000,
            "expected to scan the crate's lines, scanned only {checked}"
        );
    }

    fn make_relay_node(cap: u32) -> (Arc<QuotaRouterNode>, Arc<CapturingSender>) {
        use super::super::provider::{ModelPricing, ProviderCapacity, ProviderHealth, ProviderId};

        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender.clone() as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig {
                max_concurrent_forwards: cap,
                ..ForwardingConfig::default()
            })
            .transport(transport)
            .build()
            .unwrap();

        let peer = RouterNodeId([7u8; 32]);
        let capacity = ProviderCapacity {
            provider_id: ProviderId([8u8; 32]),
            provider_name: "remote".into(),
            router_node_id: peer,
            models: vec!["claude-3".into()],
            requests_remaining: 100,
            pricing: vec![ModelPricing {
                model: "claude-3".into(),
                price_per_1k_tokens: 3,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 100,
            success_rate_bps: 9500,
            last_updated: 0,
        };
        node.peer_cache
            .lock()
            .unwrap()
            .add_direct(peer, vec![capacity.clone()]);
        node.gossip_cache
            .lock()
            .unwrap()
            .merge(peer, vec![capacity]);
        (node, sender)
    }

    /// A signed forward request for a model only the cached peer serves, so
    /// the handler's selection names that peer.
    fn relay_request(node: &QuotaRouterNode, request_id: [u8; 32]) -> Vec<u8> {
        let key = sender_key(0x6d);
        let body = forward_request_body(node, request_id, "claude-3", 3, true);
        signed_envelope_to(
            node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        )
    }

    /// The relay branch sends and returns, so nothing used to bound how many
    /// relayed requests a node had outstanding — the cap `route()` enforces
    /// for its own forwards did not apply here.
    #[tokio::test]
    async fn a_relay_forward_beyond_the_cap_is_refused() {
        let (node, sender) = make_relay_node(1);
        let ctx = make_ctx();

        let first = node.receive(&relay_request(&node, [0xA1; 32]), &ctx).await;
        assert!(first.is_ok(), "the first relayed forward must be admitted");
        assert_eq!(
            sender.peer_sent.lock().unwrap().len(),
            1,
            "the first hop must be delivered to the named peer"
        );

        let second = node.receive(&relay_request(&node, [0xA2; 32]), &ctx).await;
        assert!(
            second.is_ok(),
            "a refusal answers with a reject the origin can resolve, not a transport error"
        );
        assert_eq!(
            sender.peer_sent.lock().unwrap().len(),
            1,
            "a hop beyond the cap must not be delivered"
        );
        assert_eq!(
            sender.sent.lock().unwrap().len(),
            1,
            "the refusal must reach the origin as a reject"
        );
    }

    /// A relayed request's outcome arrives over the mesh, and it frees the
    /// slot the relay admitted.
    #[tokio::test]
    async fn a_relayed_forward_frees_its_slot_when_its_outcome_arrives() {
        use super::super::provider::ProviderId;

        let (node, sender) = make_relay_node(1);
        let ctx = make_ctx();

        node.receive(&relay_request(&node, [0xB1; 32]), &ctx)
            .await
            .expect("the first relayed forward must be admitted");
        assert_eq!(sender.peer_sent.lock().unwrap().len(), 1);

        let key = sender_key(0x6e);
        let resp = super::super::forward::ForwardResponsePayload {
            request_id: [0xB1; 32],
            response: b"done".to_vec(),
            executed_by: ProviderId([1u8; 32]),
            latency_ms: 1,
        };
        let body = bincode::serialize(&resp).unwrap();
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_RESPONSE,
            body,
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("an outcome for a relayed request must be accepted");

        node.receive(&relay_request(&node, [0xB2; 32]), &ctx)
            .await
            .expect("a resolved relay must free its slot");
        assert_eq!(
            sender.peer_sent.lock().unwrap().len(),
            2,
            "the second hop must be admitted once the first has resolved"
        );
    }

    /// A slot whose outcome never arrives must not hold the cap for ever.
    #[test]
    fn a_relay_slot_expires_when_no_outcome_arrives() {
        let (node, _sender) = make_relay_node(1);
        let timeout = node.config.forwarding.forward_timeout.as_secs().max(1);

        assert!(node.try_admit_relay_forward([1u8; 32], 100));
        assert!(
            !node.try_admit_relay_forward([2u8; 32], 100),
            "the cap must refuse a second live slot"
        );
        assert!(
            node.try_admit_relay_forward([2u8; 32], 100 + timeout + 1),
            "an expired slot must not hold the cap for ever"
        );
    }
    // ── RFC-0982 test vectors ───────────────────────────────────────────────

    /// TV-0982-7: a behavioural probe from D2's const into the `New`-branch
    /// match detects a kind in the const the match does not dispatch. Every
    /// kind in `ROUTER_DISPATCHED_PAYLOAD_KINDS` reaches a handler arm; none
    /// falls through to the unknown-kind refusal.
    #[tokio::test]
    async fn tv_0982_7_every_dispatched_kind_reaches_a_handler_arm() {
        let (node, _sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x7a);
        for kind in crate::node::ROUTER_DISPATCHED_PAYLOAD_KINDS {
            let payload = signed_envelope_to(&node, &key, kind, vec![1, 2, 3], 60);
            if let Err(err) = node.receive(&payload, &ctx).await {
                let text = err.to_string();
                assert!(
                    !text.contains("unknown payload_kind UUID"),
                    "kind {kind:?} fell through the New-branch match: {text}"
                );
            }
        }
    }

    /// A node whose routing selects a cached remote peer and whose forward
    /// times out quickly, so `route()` can be exercised without a responder.
    fn make_route_node(
        forward_timeout: std::time::Duration,
    ) -> (Arc<QuotaRouterNode>, Arc<CapturingSender>) {
        use super::super::provider::{ModelPricing, ProviderCapacity, ProviderHealth, ProviderId};

        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender.clone() as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig {
                forward_timeout,
                ..ForwardingConfig::default()
            })
            .transport(transport)
            .build()
            .unwrap();

        let peer = RouterNodeId([7u8; 32]);
        let capacity = ProviderCapacity {
            provider_id: ProviderId([8u8; 32]),
            provider_name: "remote".into(),
            router_node_id: peer,
            models: vec!["claude-3".into()],
            requests_remaining: 100,
            pricing: vec![ModelPricing {
                model: "claude-3".into(),
                price_per_1k_tokens: 3,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 100,
            success_rate_bps: 9500,
            last_updated: 0,
        };
        node.peer_cache
            .lock()
            .unwrap()
            .add_direct(peer, vec![capacity.clone()]);
        node.gossip_cache
            .lock()
            .unwrap()
            .merge(peer, vec![capacity]);
        (node, sender)
    }

    fn captured_forward_envelope(
        sender: &CapturingSender,
        index: usize,
    ) -> octo_protocol::NodeEnvelope {
        use borsh::BorshDeserialize as _;
        let payloads = sender.peer_sent.lock().unwrap();
        octo_protocol::NodeEnvelope::try_from_slice(&payloads[index].1)
            .expect("the addressed send carries a NodeEnvelope")
    }

    /// TV-0982-9: two forwards issued in the same second carry distinct,
    /// CSPRNG-derived `request_id`s (RFC-0982 Rule D7).
    ///
    /// TV-0982-11 (route path): neither forward is emitted under `Broadcast`
    /// (RFC-0982 Rule D7a) — `route()` wraps with `RecipientRef::Named`.
    #[tokio::test]
    async fn tv_0982_9_two_forwards_in_one_second_carry_distinct_request_ids() {
        let (node, sender) = make_route_node(std::time::Duration::from_millis(20));
        let ctx = make_request_ctx("claude-3");
        let _ = node.route(&ctx, b"one").await;
        let _ = node.route(&ctx, b"two").await;

        assert_eq!(sender.peer_sent.lock().unwrap().len(), 2);
        let first = captured_forward_envelope(&sender, 0);
        let second = captured_forward_envelope(&sender, 1);
        let r1: ForwardRequestPayload = bincode::deserialize(&first.payload).unwrap();
        let r2: ForwardRequestPayload = bincode::deserialize(&second.payload).unwrap();
        assert_ne!(
            r1.request_id, r2.request_id,
            "two forwards in one second must carry distinct CSPRNG request ids"
        );
        // The old derivation hashed consumer_id with a one-second clock.
        let mut old = blake3::Hasher::new();
        old.update(&ctx.consumer_id);
        old.update(&super::super::gossip::monotonic_now().to_le_bytes());
        let old_id = *old.finalize().as_bytes();
        assert_ne!(
            r1.request_id, old_id,
            "request id must not be clock-derived"
        );

        for env in [&first, &second] {
            assert!(
                matches!(
                    env.to_node_id,
                    octo_protocol::recipient::RecipientRef::Named(_)
                ),
                "a forward request MUST NOT be emitted under Broadcast (D7a), got {:?}",
                env.to_node_id
            );
        }
    }

    /// TV-0982-10: a relayed forward request preserving the origin's
    /// `request_id` is admitted, and the relayed envelope keeps the origin's
    /// id unchanged (RFC-0982 Rule D7b).
    ///
    /// TV-0982-11 (relay path): the relay emits the request under `Named`,
    /// never under `Broadcast` (Rule D7a).
    #[tokio::test]
    async fn tv_0982_10_relayed_forward_preserves_the_origin_request_id() {
        let (node, sender) = make_relay_node(4);
        let ctx = make_ctx();
        let request_id = [0xD1u8; 32];
        node.receive(&relay_request(&node, request_id), &ctx)
            .await
            .expect("relayed forward admitted");

        let env = captured_forward_envelope(&sender, 0);
        let fwd: ForwardRequestPayload = bincode::deserialize(&env.payload).unwrap();
        assert_eq!(
            fwd.request_id, request_id,
            "the relay must preserve the origin's request_id (D7b)"
        );
        assert!(
            matches!(
                env.to_node_id,
                octo_protocol::recipient::RecipientRef::Named(_)
            ),
            "a relayed forward MUST NOT be emitted under Broadcast (D7a)"
        );
    }

    /// TV-0982-12: a capacity-request reply is capped and charged to the
    /// global reply budget, and refused when that budget is exhausted
    /// (RFC-0982 Rule D8).
    #[tokio::test]
    async fn tv_0982_12_capacity_reply_is_capped_and_budget_charged() {
        use super::MAX_CAPACITY_REPLY_PEERS;

        let (node, sender) = make_node_with_sender();
        let handler = node.handler.clone();
        handler.set_reply_budget(1.0, 0.0);
        let ctx = make_ctx();
        let key = sender_key(0x7b);

        // Populate more direct peers than the reply cap.
        for i in 0..(MAX_CAPACITY_REPLY_PEERS + 8) {
            let mut id = [0u8; 32];
            id[0] = i as u8;
            id[1] = 0xE1;
            node.peer_cache
                .lock()
                .unwrap()
                .add_direct(RouterNodeId(id), vec![]);
        }

        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_REQUEST,
            vec![1, 2, 3],
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("the first capacity request answers");
        assert_eq!(sender.sent.lock().unwrap().len(), 1);
        let reply_env = {
            use borsh::BorshDeserialize as _;
            let sent = sender.sent.lock().unwrap();
            octo_protocol::NodeEnvelope::try_from_slice(&sent[0]).expect("reply envelope")
        };
        let gossip: super::super::gossip::CapacityGossipPayload =
            bincode::deserialize(&reply_env.payload).unwrap();
        assert!(
            gossip.known_peers.len() <= MAX_CAPACITY_REPLY_PEERS,
            "the reply known_peers list must be capped at {MAX_CAPACITY_REPLY_PEERS}, got {}",
            gossip.known_peers.len()
        );

        // The budget is now exhausted; the second request emits no reply.
        let payload2 = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_CAPACITY_REQUEST,
            vec![1, 2, 3],
            60,
        );
        node.receive(&payload2, &ctx)
            .await
            .expect("an exhausted budget refuses the request without error");
        assert_eq!(
            sender.sent.lock().unwrap().len(),
            1,
            "an exhausted reply budget must not emit a second reply"
        );
    }
    /// RFC-0982 Rule D8a: the local-dispatch branch is gated by the same
    /// `max_concurrent_forwards` slot admission as the relay branch.
    #[tokio::test]
    async fn d8a_local_dispatch_is_slot_gated() {
        use super::super::gossip::monotonic_now;

        let (node, sender) = make_node_with_sender();
        let ctx = make_ctx();
        let key = sender_key(0x33);
        let request_id = [3u8; 32];
        // Saturate the node's slot cap so this request's local dispatch is
        // refused at the same admission the relay branch uses.
        let cap = node.config.forwarding.max_concurrent_forwards;
        for i in 0..cap {
            let mut id = [0u8; 32];
            id[..4].copy_from_slice(&i.to_le_bytes());
            assert!(
                node.try_admit_relay_forward(id, monotonic_now()),
                "occupy slot {i} of the cap"
            );
        }
        let body = forward_request_body(&node, request_id, "gpt-4o", 3, true);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("a slot refusal answers with a reject");
        let sent = sender.sent.lock().unwrap();
        assert_eq!(sent.len(), 1, "the refusal answers with a forward reject");
        use borsh::BorshDeserialize as _;
        let env = octo_protocol::NodeEnvelope::try_from_slice(&sent[0]).unwrap();
        let reject: ForwardRejectPayload = bincode::deserialize(&env.payload).unwrap();
        assert_eq!(reject.reason, ForwardRejectReason::RateLimited);
    }

    struct OversizeProvider;

    #[async_trait]
    impl super::super::provider::LocalProvider for OversizeProvider {
        async fn completion(
            &self,
            _model: &str,
            _messages: &[u8],
            _params: &super::super::provider::ProviderCapacity,
        ) -> Result<Vec<u8>, super::super::provider::ProviderError> {
            Ok(vec![0u8; super::MAX_FORWARD_RESPONSE_BYTES + 1])
        }
        async fn health_check(&self) -> super::super::provider::ProviderHealth {
            super::super::provider::ProviderHealth::Healthy
        }
        fn supported_models(&self) -> Vec<String> {
            vec!["gpt-4o".into()]
        }
    }

    /// RFC-0982 Rule D8a: a completion over the stated response ceiling is
    /// answered with `PayloadTooLarge`, not broadcast as an oversized outcome.
    #[tokio::test]
    async fn d8a_oversize_response_is_refused_as_payload_too_large() {
        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender.clone() as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        let node = QuotaRouterNode::builder()
            .node_id(RouterNodeId([1u8; 32]))
            .network_id(crate::node::provider::NetworkId([2u8; 32]))
            .network_secret([9u8; 32])
            .provider(ProviderConfig {
                name: "openai".into(),
                endpoint: "https://api.openai.com".into(),
                auth: ProviderAuth::ApiKey("test".into()),
                models: vec!["gpt-4o".into()],
            })
            .policy(RoutingPolicy::Balanced)
            .forwarding(ForwardingConfig::default())
            .transport(transport)
            .primary_provider_override(Arc::new(OversizeProvider))
            .build()
            .unwrap();

        let ctx = make_ctx();
        let key = sender_key(0x34);
        let body = forward_request_body(&node, [4u8; 32], "gpt-4o", 3, true);
        let payload = signed_envelope_to(
            &node,
            &key,
            octo_protocol::payload_kind::QUOTA_FORWARD_REQUEST,
            body,
            60,
        );
        node.receive(&payload, &ctx)
            .await
            .expect("an over-ceiling response answers with a reject");
        let sent = sender.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        use borsh::BorshDeserialize as _;
        let env = octo_protocol::NodeEnvelope::try_from_slice(&sent[0]).unwrap();
        let reject: ForwardRejectPayload = bincode::deserialize(&env.payload).unwrap();
        assert_eq!(reject.reason, ForwardRejectReason::PayloadTooLarge);
    }
}
