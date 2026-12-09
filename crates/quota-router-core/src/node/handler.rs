use std::sync::{Arc, Weak};

use async_trait::async_trait;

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

pub struct QuotaRouterHandler {
    /// Back-reference to the owning node. Wrapped in `Mutex<Weak<...>>`
    /// rather than a bare `Weak` so that `QuotaRouterNode::node_mut()`
    /// can temporarily clear the weak and let `Arc::get_mut` succeed on
    /// the inner `Arc<QuotaRouterNode>`. Without this indirection, the
    /// weak keeps `Arc::get_mut` returning `None`.
    pub(crate) node: std::sync::Mutex<Weak<QuotaRouterNode>>,
    pub(crate) provider: Arc<dyn LocalProvider>,
    pub(crate) network_key: [u8; 32],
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
        }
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

        // Empty payload is a contract violation per the existing
        // `handler_empty_payload_is_err` unit test — preserve the
        // `Err(EnvelopeConstruction)` behavior rather than silently
        // dropping (AC-4 only covers invalid borsh on the New path,
        // not zero-length payloads).
        if payload.is_empty() {
            return Err(TransportError::EnvelopeConstruction("empty payload".into()));
        }

        // Mission 0870-c: classify the inbound payload via the
        // `classify_envelope` heuristic. Legacy form keeps the existing
        // discriminator-byte dispatch (RFC-0870 backward compat);
        // new form borsh-decodes the RFC-0871 `NodeEnvelope` and maps
        // the `payload_kind` UUID to the matching legacy handler.
        let envelope_form = classify_envelope(payload)
            .map_err(|e| TransportError::EnvelopeConstruction(e.to_string()))?;

        match envelope_form {
            super::envelope_v2::EnvelopeForm::Legacy { disc, body } => match disc {
                0xC3 => self.handle_forward_request(body, ctx).await,
                0xC4 => self.handle_forward_response(body).await,
                0xC5 => self.handle_forward_reject(body).await,
                0xC6 => self.handle_capacity_gossip(body).await,
                0xC7 => self.handle_capacity_request(body, ctx).await,
                0xCA => self.handle_router_announce(body).await,
                0xCB => self.handle_router_withdraw(body).await,
                // AC-2: unknown legacy discriminator → silent drop
                // (preserves the existing unit-test contract).
                _ => Ok(()),
            },
            super::envelope_v2::EnvelopeForm::New(bytes) => {
                // Borsh-decode the RFC-0871 NodeEnvelope. The inner
                // `envelope.payload` carries the bincode-serialized
                // handler-specific payload (same wire form as legacy
                // bodies, by RFC-0870 §NodeEnvelope Adoption).
                let envelope = match NodeEnvelope::try_from_slice(bytes) {
                    Ok(env) => env,
                    // AC-4: invalid borsh bytes that slipped past
                    // classify_envelope → silent drop (fallback to
                    // legacy no-op semantics).
                    Err(_) => return Ok(()),
                };

                // AC-3: unknown payload_kind UUID →
                // `Err(TransportError::AdapterFailure)` per RFC-0871
                // §Compatibility fail-closed. Map known UUIDs to
                // legacy handlers; reject unknown UUIDs.
                match &envelope.payload_kind {
                    k if k == &QUOTA_FORWARD_REQUEST => {
                        self.handle_forward_request(&envelope.payload, ctx).await
                    }
                    k if k == &QUOTA_FORWARD_RESPONSE => {
                        self.handle_forward_response(&envelope.payload).await
                    }
                    k if k == &QUOTA_FORWARD_REJECT => {
                        self.handle_forward_reject(&envelope.payload).await
                    }
                    k if k == &QUOTA_CAPACITY_GOSSIP => {
                        self.handle_capacity_gossip(&envelope.payload).await
                    }
                    k if k == &QUOTA_CAPACITY_REQUEST => {
                        self.handle_capacity_request(&envelope.payload, ctx).await
                    }
                    k if k == &QUOTA_ROUTER_ANNOUNCE => {
                        self.handle_router_announce(&envelope.payload).await
                    }
                    // Every node namespace has its own announce payload
                    // kind (RFC-0871 §Node Role). An announce sent under a
                    // *service* kind is not routable, so each namespace's
                    // announce kind maps to the same handler here.
                    k if k == &WALLET_ANNOUNCE => {
                        self.handle_router_announce(&envelope.payload).await
                    }
                    k if k == &IDENTITY_ANNOUNCE => {
                        self.handle_router_announce(&envelope.payload).await
                    }
                    k if k == &REPUTATION_ANNOUNCE => {
                        self.handle_router_announce(&envelope.payload).await
                    }
                    k if k == &CAPABILITY_ANNOUNCE => {
                        self.handle_router_announce(&envelope.payload).await
                    }
                    k if k == &QUOTA_ROUTER_WITHDRAW => {
                        self.handle_router_withdraw(&envelope.payload).await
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
        payload: &[u8],
        ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let node = self.upgrade_node()?;
        let req: ForwardRequestPayload = deserialize(payload)?;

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
        let sender_node_id: Option<RouterNodeId> = if let Some(sender_bytes) = ctx.sender_id {
            let sender = RouterNodeId(sender_bytes);
            let explicitly_trusted = node
                .config
                .peers
                .iter()
                .find(|p| p.node_id == sender)
                .is_some_and(|p| p.trust_level == PeerTrust::Trusted);
            if !explicitly_trusted && !req.verify_hmac(&self.network_key) {
                return Err(TransportError::AdapterFailure(
                    "forward request HMAC mismatch".into(),
                ));
            }
            Some(sender)
        } else {
            // No transport-level sender identity: there is nothing to look up,
            // so there is nothing to trust. The HMAC is the only authentication
            // available and it is required.
            if !req.verify_hmac(&self.network_key) {
                return Err(TransportError::AdapterFailure(
                    "forward request HMAC mismatch".into(),
                ));
            }
            None
        };

        // Per-peer rate limit (0870d acceptance criterion #4).
        // When the sender is identifiable we charge its bucket; otherwise
        // we fall back to a synthetic per-consumer bucket derived from
        // the consumer_id inside the request context.
        //
        // On denial we send a `ForwardReject` with `RateLimited` reason
        // so the sender's `route()` resolves via the oneshot channel
        // instead of timing out. Pre-fix the handler returned
        // `TransportError::AdapterFailure` here without sending a
        // reject, which caused sender-side `ForwardTimeout` errors that
        // were indistinguishable from generic transport timeouts and
        // broke the L2 T29 forwarded-rate-limit test.
        if let Some(sender) = sender_node_id {
            if !node.rate_limiter.lock().unwrap().check_peer(&sender) {
                self.send_forward_reject(req.request_id, ForwardRejectReason::RateLimited)
                    .await?;
                return Ok(());
            }
        } else if !node
            .rate_limiter
            .lock()
            .unwrap()
            .check_consumer(&req.context.consumer_id)
        {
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
                let response = self
                    .provider
                    .completion(&req.context.model, &req.payload, &provider)
                    .await
                    .map_err(|e| TransportError::AdapterFailure(e.to_string()))?;
                self.send_forward_response(req.request_id, response).await?;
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

    async fn handle_forward_response(&self, payload: &[u8]) -> Result<(), TransportError> {
        let resp: ForwardResponsePayload = deserialize(payload)?;
        let node = self.upgrade_node()?;
        // An outcome for a request this node relayed frees that relay's
        // slot. Outcomes are broadcast, so this also sees outcomes for
        // requests this node never relayed — `release_relay_forward` is a
        // no-op for those.
        node.release_relay_forward(resp.request_id);
        node.pending.complete(resp.request_id, resp.response);
        Ok(())
    }

    async fn handle_forward_reject(&self, payload: &[u8]) -> Result<(), TransportError> {
        let reject: ForwardRejectPayload = deserialize(payload)?;
        let node = self.upgrade_node()?;
        // A relayed request the next hop refused is resolved too, so its
        // slot is freed here as well.
        node.release_relay_forward(reject.request_id);
        node.pending
            .reject(reject.request_id, reject.reason.clone());
        // Trigger pull-gossip so we learn the rejecting peer's fresh
        // capacity. This avoids repeatedly hitting a peer whose state
        // has changed. (RFC-0870.)
        if matches!(reject.reason, ForwardRejectReason::CapacityExhausted) {
            node.request_capacity_from(reject.peer_id);
        }
        Ok(())
    }

    async fn handle_capacity_gossip(&self, payload: &[u8]) -> Result<(), TransportError> {
        let gossip: CapacityGossipPayload = deserialize(payload)?;
        if !gossip.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "capacity gossip HMAC mismatch".into(),
            ));
        }
        let node = self.upgrade_node()?;
        node.gossip_cache
            .lock()
            .unwrap()
            .merge(gossip.sender_id, gossip.capacities);
        for peer_id in gossip.known_peers {
            node.peer_cache.lock().unwrap().try_add(peer_id);
        }
        Ok(())
    }

    async fn handle_router_announce(&self, payload: &[u8]) -> Result<(), TransportError> {
        // The announce body is borsh-encoded (RFC-0871 §Algorithms).
        let announce: RouterAnnouncePayload = borsh::from_slice(payload)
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
        _payload: &[u8],
        _ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let node = self.upgrade_node()?;
        let gossip = node.build_capacity_gossip();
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

    async fn handle_router_withdraw(&self, payload: &[u8]) -> Result<(), TransportError> {
        let withdraw: RouterWithdrawPayload = deserialize(payload)?;
        if !withdraw.verify_hmac(&self.network_key) {
            return Err(TransportError::AdapterFailure(
                "router withdraw HMAC mismatch".into(),
            ));
        }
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
    use crate::node::provider::{ProviderAuth, ProviderConfig, RouterNodeId};
    use crate::node::request::{ForwardingConfig, RequestContext, RoutingPolicy};
    use crate::node::QuotaRouterNode;
    use crate::node::{
        envelope, DISC_CAPACITY_GOSSIP, DISC_FORWARD_REQUEST, DISC_FORWARD_RESPONSE,
    };
    use octo_time::wall::WallClock;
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

    fn make_node() -> Arc<QuotaRouterNode> {
        let sender = capturing_sender();
        let transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
            sender as Arc<dyn octo_transport::sender::NetworkSender>,
        ]));
        QuotaRouterNode::builder()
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
            .unwrap()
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
        let node = make_node();
        let ctx = make_ctx();
        let mut req = super::super::forward::ForwardRequestPayload {
            request_id: [1u8; 32],
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx("gpt-4o"),
            payload: b"test".to_vec(),
            ttl: 0,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        req.hmac = req.compute_hmac(&network_key_for(&node));
        let payload = envelope(DISC_FORWARD_REQUEST, &req).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    /// An unidentified sender with no valid HMAC is refused.
    ///
    /// This is the R3-2 defect: `ctx.sender_id` is absent, so the handler used
    /// to resolve the sender's trust with `.unwrap_or(PeerTrust::Trusted)` and
    /// skip verification entirely — a complete stranger's `hmac` was treated as
    /// opaque bytes and never checked. Verification is now the default, and
    /// skipping it requires an explicit `Trusted` entry in `config.peers`.
    #[tokio::test]
    async fn handle_forward_request_without_a_valid_hmac_is_refused() {
        let node = make_node();
        let ctx = make_ctx();
        let req = super::super::forward::ForwardRequestPayload {
            request_id: [9u8; 32],
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx("gpt-4o"),
            payload: b"test".to_vec(),
            ttl: 3,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        let payload = envelope(DISC_FORWARD_REQUEST, &req).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err(), "an unsigned forward request must be refused");
    }

    #[tokio::test]
    async fn handle_forward_request_no_provider_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let mut req = super::super::forward::ForwardRequestPayload {
            request_id: [2u8; 32],
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx("unsupported-model"),
            payload: b"test".to_vec(),
            ttl: 3,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        req.hmac = req.compute_hmac(&network_key_for(&node));
        let payload = envelope(DISC_FORWARD_REQUEST, &req).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    #[tokio::test]
    async fn handle_forward_request_local_dispatch() {
        let node = make_node();
        let ctx = make_ctx();
        let mut req = super::super::forward::ForwardRequestPayload {
            request_id: [3u8; 32],
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx("gpt-4o"),
            payload: b"test".to_vec(),
            ttl: 3,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        req.hmac = req.compute_hmac(&network_key_for(&node));
        let payload = envelope(DISC_FORWARD_REQUEST, &req).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    #[tokio::test]
    async fn handle_capacity_gossip_invalid_hmac_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: RouterNodeId([5u8; 32]),
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![],
            hmac: [0u8; 32],
        };
        let payload = envelope(DISC_CAPACITY_GOSSIP, &gossip).unwrap();
        let r = node.receive(&payload, &ctx).await;
        // HMAC mismatch → Err
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn handle_capacity_gossip_valid_hmac_merges() {
        let node = make_node();
        let network_key = network_key_for(&node);
        let ctx = make_ctx();
        let mut gossip = super::super::gossip::CapacityGossipPayload {
            sender_id: RouterNodeId([5u8; 32]),
            timestamp: 100,
            capacities: vec![],
            known_peers: vec![],
            hmac: [0u8; 32],
        };
        gossip.hmac = gossip.compute_hmac(&network_key);
        let payload = envelope(DISC_CAPACITY_GOSSIP, &gossip).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    #[tokio::test]
    async fn handle_capacity_request_replies() {
        let node = make_node();
        let ctx = make_ctx();
        let req = super::super::forward::CapacityRequestPayload {
            requester_id: RouterNodeId([5u8; 32]),
        };
        // 0xC7 is capacity request discriminator
        let payload = envelope(super::super::DISC_CAPACITY_REQUEST, &req).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    /// Wrap an announce payload in a signed `NodeEnvelope` for the
    /// router-announce payload kind.
    fn announce_envelope(node: &QuotaRouterNode, announce: &RouterAnnouncePayload) -> Vec<u8> {
        let body = borsh::to_vec(announce).expect("borsh");
        wrap_outbound_envelope(
            &node.identity_key,
            &node.config.network_id,
            octo_protocol::payload_kind::QUOTA_ROUTER_ANNOUNCE,
            body,
            60,
            octo_time::wall::SystemClock.unix_millis(),
        )
        .expect("envelope")
    }

    #[tokio::test]
    async fn handle_router_announce_invalid_hmac_rejects() {
        let node = make_node();
        let ctx = make_ctx();
        let announce = super::super::announce::RouterAnnounceBuilder::new(
            RouterNodeId([6u8; 32]),
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(100)
        .build(&[0u8; 32]);
        let payload = announce_envelope(&node, &announce);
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
        let key = network_key_for(&node);
        let announce = super::super::announce::RouterAnnounceBuilder::new(
            RouterNodeId([6u8; 32]),
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .supported_models(vec![])
        .timestamp_ms(octo_time::wall::SystemClock.unix_millis())
        .build(&key);
        let payload = announce_envelope(&node, &announce);
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok(), "a valid announce must be accepted");
        let kinds = node
            .peer_cache
            .lock()
            .unwrap()
            .served_payload_kinds(&RouterNodeId([6u8; 32]))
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
        let key = network_key_for(&node);
        let stale = super::super::announce::RouterAnnounceBuilder::new(
            RouterNodeId([6u8; 32]),
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(100)
        .build(&key);
        let payload = announce_envelope(&node, &stale);
        assert!(
            node.receive(&payload, &ctx).await.is_err(),
            "an announce older than the TTL must be refused"
        );

        let ahead = super::super::announce::RouterAnnounceBuilder::new(
            RouterNodeId([6u8; 32]),
            crate::node::provider::NetworkId([2u8; 32]),
        )
        .timestamp_ms(u64::MAX)
        .build(&key);
        let payload = announce_envelope(&node, &ahead);
        assert!(
            node.receive(&payload, &ctx).await.is_err(),
            "an announce stamped at the maximum must be refused"
        );

        assert!(
            node.peer_cache.lock().unwrap().direct_ids().is_empty(),
            "a refused announce must cache nothing"
        );
    }

    /// AC4 — a route that times out leaves no pending entry.
    ///
    /// The sender accepts the forward and never answers, so `route()` takes
    /// the timeout branch. Before the fix that branch left the entry and its
    /// oneshot sender in the map for the life of the process.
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

        // A peer serving a model the local provider does not, so the only
        // destination is remote.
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
                // Zero whole seconds, so the sweep's window is "registered
                // in an earlier second".
                forward_timeout: Duration::from_millis(10),
                max_payload_bytes: 1 << 20,
            })
            .build()
            .unwrap();

        // `monotonic_now` counts whole seconds since process start; waiting
        // past the first second makes the registered-at-zero entry old
        // enough to sweep whatever the process start time was.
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
        let withdraw = super::super::announce::RouterWithdrawPayload {
            node_id: RouterNodeId([7u8; 32]),
            reason: super::super::announce::WithdrawReason::Graceful,
            timestamp_ms: 100,
            hmac: [0u8; 32],
        };
        let payload = envelope(super::super::DISC_ROUTER_WITHDRAW, &withdraw).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn handle_forward_response_unknown_id_is_ok() {
        let node = make_node();
        let ctx = make_ctx();
        let resp = super::super::forward::ForwardResponsePayload {
            request_id: [99u8; 32], // unknown request_id
            response: b"result".to_vec(),
            executed_by: super::super::provider::ProviderId([1u8; 32]),
            latency_ms: 100,
        };
        let payload = envelope(DISC_FORWARD_RESPONSE, &resp).unwrap();
        let r = node.receive(&payload, &ctx).await;
        assert!(r.is_ok());
    }

    /// Regression: the router announce extension must borsh round-trip
    /// when it carries a pricing policy. The announce body has exactly
    /// one codec (borsh, RFC-0871 §Algorithms); the pricing policy rides
    /// inside the router extension, which is where the amount-bearing
    /// `Dqa` field lives.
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
    ///
    /// The defect was a **default**: a sender absent from the peer table
    /// resolved to a trust level that skipped HMAC verification, so a complete
    /// stranger's `hmac` was treated as opaque bytes and never checked. The
    /// default is what made it possible, so the gate forbids the default
    /// rather than pinning the current lookup.
    ///
    /// Verification is now the default and skipping it requires an explicit
    /// `Trusted` entry in `config.peers`. Reintroducing a defaulted trust level
    /// anywhere in this crate would restore the defect, so this scans every
    /// `.rs` file under `src/` rather than this file alone — the original
    /// defect would have been just as reachable from `mod.rs` or a future
    /// module.
    ///
    /// Comments are stripped before matching, because both this file's prose
    /// and the handler's own history comment name the removed expression
    /// literally. The needles are assembled at runtime so this test's own body
    /// cannot match itself.
    #[test]
    fn no_defaulted_peer_trust_on_an_authentication_decision() {
        use std::path::{Path, PathBuf};

        // Assembled at runtime: a literal would match this function's own body.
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

        // A gate that scans nothing cannot fail. Pin that it actually swept
        // the crate, so a moved or renamed source root cannot make this pass
        // vacuously.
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
                // Strip line comments (`//`, `///`, `//!`). The removed
                // expression is named in prose in two places in this file.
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

    /// A node whose **relay** branch is reachable: a cached peer serves a
    /// model this node does not, so destination selection names the peer and
    /// the handler takes `DropAction::Forward` rather than dispatching
    /// locally or rejecting.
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
        let mut req = super::super::forward::ForwardRequestPayload {
            request_id,
            network_id: crate::node::provider::NetworkId([2u8; 32]),
            context: make_request_ctx("claude-3"),
            payload: b"test".to_vec(),
            ttl: 3,
            origin_node: RouterNodeId([3u8; 32]),
            hop_count: 0,
            created_at: 0,
            hmac: [0u8; 32],
        };
        req.hmac = req.compute_hmac(&network_key_for(node));
        envelope(DISC_FORWARD_REQUEST, &req).unwrap()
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

        let resp = super::super::forward::ForwardResponsePayload {
            request_id: [0xB1; 32],
            response: b"done".to_vec(),
            executed_by: ProviderId([1u8; 32]),
            latency_ms: 1,
        };
        let payload = envelope(DISC_FORWARD_RESPONSE, &resp).unwrap();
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
    /// `now_secs` is injected, so the expiry is measured rather than slept
    /// through.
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
}
