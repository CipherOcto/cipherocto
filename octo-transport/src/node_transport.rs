use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use tokio::sync::{oneshot, Mutex};

use crate::receiver::{NetworkReceiver, ReceiveContext};
use crate::request_response::PendingRequests;
use crate::sender::{NetworkSender, SendContext, TransportError};

/// Maximum inbound payload size accepted by [`NodeTransport::dispatch`]
/// (RFC-0981 FW-0981-8).
///
/// The transport layer refuses a payload larger than this before any
/// receiver sees it. `QuotaRouterHandler::on_receive` applies the same
/// ceiling after charging its D9 budget, so a router reached through another
/// dispatch path still refuses an over-ceiling frame.
pub const MAX_INBOUND_PAYLOAD_BYTES: usize = 1_048_576;

/// Declarative transport stack that fans out or fails over to multiple senders,
/// and dispatches inbound payloads to registered receivers.
///
/// This is the consumer-facing API for any code — sync engines, agent
/// runtimes, marketplace services — that needs to send and receive data
/// through the network.
pub struct NodeTransport {
    senders: Vec<Arc<dyn NetworkSender>>,
    receivers: std::sync::Mutex<Vec<Arc<dyn NetworkReceiver>>>,
    /// In-flight request/response registry keyed by the **request's**
    /// RFC-0871 `envelope_id` (RFC-0872 Rule G5.7). Populated by
    /// `register_response_handler`; consumed by `dispatch_response`
    /// (or swept by `evict_expired_pending`).
    ///
    /// Mission 0870k-transport-request-response: generalizes the
    /// mesh-specific `PendingRequests` at
    /// `crates/quota-router-core/src/node/quota_router_node.rs:2312+`.
    pending: Arc<Mutex<PendingRequests>>,
}

impl NodeTransport {
    pub fn new(senders: Vec<Arc<dyn NetworkSender>>) -> Self {
        Self {
            senders,
            receivers: std::sync::Mutex::new(Vec::new()),
            pending: Arc::new(Mutex::new(PendingRequests::new())),
        }
    }

    /// Register a handler for inbound payloads.
    /// Handlers are called in registration order by `dispatch()`.
    /// Safe to call concurrently — receivers are protected by Mutex.
    pub fn register_receiver(&self, receiver: Arc<dyn NetworkReceiver>) {
        self.receivers.lock().unwrap().push(receiver);
    }

    /// Broadcast to all healthy transports concurrently.
    /// Returns count of successful sends.
    pub async fn broadcast(&self, payload: &[u8], ctx: &SendContext) -> usize {
        let futures: Vec<_> = self
            .senders
            .iter()
            .filter(|s| s.is_healthy())
            .map(|s| s.send(payload, ctx))
            .collect();

        let results = join_all(futures).await;
        results.into_iter().filter(|r| r.is_ok()).count()
    }

    /// Send over a sender bound to an RFC-0850 transport code.
    ///
    /// RFC-0858 §3.2 requires a relay to forward an envelope over the
    /// transport the layer's transport vector names. A sender that declares
    /// its code through [`NetworkSender::transport_type`] is **pinned** to
    /// it: only a sender whose declared code equals `transport_type` may
    /// carry the payload.
    ///
    /// The three cases are:
    ///
    /// - a healthy sender declares the requested code — it carries the
    ///   payload;
    /// - healthy senders exist and declare codes, but **none** of them
    ///   declares the requested one — the send fails closed with
    ///   [`TransportError::Unsupported`]. **This is a local policy, not a
    ///   rule of the protocol**: RFC-0858 §5.3 permits the transport layer
    ///   to fall back to another carrier, because "a fallback changes the
    ///   **carrier** the envelope is sent over and **nothing else**" — the
    ///   relay forwards the same bytes to the same next hop. A caller that
    ///   wants the fallback asks for it;
    /// - **no** healthy sender declares any code — the substrate holds no
    ///   carrier information at all, so the payload goes to the first
    ///   healthy sender. This is a substrate limitation, not a guarantee:
    ///   the caller cannot rely on the payload having travelled over the
    ///   requested code.
    pub async fn send_via_transport_type(
        &self,
        payload: &[u8],
        ctx: &SendContext,
        transport_type: u16,
    ) -> Result<(), TransportError> {
        let mut last_err = None;
        let mut any_declared = false;
        let mut matched = false;
        for sender in &self.senders {
            if !sender.is_healthy() {
                continue;
            }
            match sender.transport_type() {
                Some(code) => {
                    any_declared = true;
                    if code != transport_type {
                        continue;
                    }
                    matched = true;
                    match sender.send(payload, ctx).await {
                        Ok(()) => return Ok(()),
                        Err(e) => last_err = Some(e),
                    }
                }
                None => {
                    // The sender declares no code. It is not a candidate for
                    // a pinned send; the "no sender declares a code" case is
                    // handled after the loop.
                }
            }
        }
        if matched {
            return Err(last_err.unwrap_or(TransportError::AllTransportsFailed));
        }
        if any_declared {
            return Err(TransportError::Unsupported(format!(
                "no healthy sender declares transport type 0x{transport_type:04x}"
            )));
        }
        // No healthy sender declares a code: the substrate cannot pin the
        // payload to a carrier, so fall back to the first healthy sender.
        self.send_best(payload, ctx).await
    }

    /// Send to the best available transport (failover).
    /// Tries transports in order, skips unhealthy, returns first success.
    pub async fn send_best(&self, payload: &[u8], ctx: &SendContext) -> Result<(), TransportError> {
        let mut last_err = None;
        for sender in &self.senders {
            if !sender.is_healthy() {
                continue;
            }
            match sender.send(payload, ctx).await {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }
        if last_err.is_some() {
            Err(TransportError::AllTransportsFailed)
        } else {
            Err(TransportError::Unhealthy)
        }
    }

    /// Send to the **one** peer named by `peer_id` (RFC-0876 Rule G5.19).
    ///
    /// The payload goes to the one peer whose node id is `peer_id`, and to
    /// no other peer. The send is offered to each healthy sender in turn;
    /// a sender that cannot address one peer answers
    /// [`TransportError::Unsupported`] and the next one is tried. When no
    /// healthy sender can address that peer the send fails closed with
    /// [`TransportError::PeerUnbound`]: a sender that cannot address one
    /// peer MUST NOT fall back to the fan-out, because the fan-out
    /// delivers the envelope to peers the rule does not name.
    pub async fn send_to_peer(
        &self,
        payload: &[u8],
        ctx: &SendContext,
        peer_id: [u8; 32],
    ) -> Result<(), TransportError> {
        let mut last_err: Option<TransportError> = None;
        let mut attempted = false;
        for sender in &self.senders {
            if !sender.is_healthy() {
                continue;
            }
            match sender.send_to_peer(peer_id, payload, ctx).await {
                Ok(()) => return Ok(()),
                Err(TransportError::Unsupported(_)) => {
                    // This sender cannot address one peer. The next one may.
                }
                Err(e) => {
                    attempted = true;
                    last_err = Some(e);
                }
            }
        }
        if !attempted {
            // No healthy sender can address that peer, so the envelope was
            // not delivered. The fan-out is not a fallback.
            return Err(TransportError::PeerUnbound);
        }
        Err(last_err.unwrap_or(TransportError::PeerUnbound))
    }

    /// Send a request to the **one** peer bound to `peer_id` and await its
    /// correlated response (RFC-0876 Rule G5.19).
    ///
    /// The one-peer twin of [`NodeTransport::request_response`]: the same
    /// correlation by RFC-0871 `envelope_id`, the same timeout, and the
    /// same fail-closed refusal when no healthy sender is bound to the
    /// peer.
    pub async fn request_response_to_peer(
        &self,
        payload: &[u8],
        envelope_id: [u8; 32],
        context: &SendContext,
        timeout: Duration,
        peer_id: [u8; 32],
    ) -> Result<Vec<u8>, TransportError> {
        // Register the response handler BEFORE sending, for the same
        // reason `request_response` does: the reply can arrive before
        // the await begins.
        let rx = {
            let mut pending = self.pending.lock().await;
            pending
                .register(envelope_id)
                .map_err(|_| TransportError::AllTransportsFailed)?
        };

        // The request goes to the one peer named by `peer_id`. A sender
        // that cannot address one peer answers `Unsupported` and the next
        // one is tried; when none can, the request fails closed.
        let mut last_err: Option<TransportError> = None;
        let mut sent = false;
        let mut attempted = false;
        for sender in &self.senders {
            if !sender.is_healthy() {
                continue;
            }
            match sender
                .send_request_to_peer(peer_id, payload, envelope_id, context, timeout)
                .await
            {
                Ok(reply) => {
                    sent = true;
                    if !reply.is_empty() {
                        let mut pending = self.pending.lock().await;
                        let _ = pending.complete(envelope_id, reply);
                    }
                    break;
                }
                Err(TransportError::Unsupported(_)) => {
                    // This sender cannot address one peer. The next one may.
                }
                Err(e) => {
                    attempted = true;
                    last_err = Some(e);
                }
            }
        }

        if !sent {
            let mut pending = self.pending.lock().await;
            pending.cancel(envelope_id);
            if !attempted {
                // No healthy sender can address that peer, so the request
                // was not sent. The fan-out is not a fallback.
                return Err(TransportError::PeerUnbound);
            }
            return Err(last_err.unwrap_or(TransportError::AllTransportsFailed));
        }

        if !sent {
            let mut pending = self.pending.lock().await;
            pending.cancel(envelope_id);
            return Err(last_err.unwrap_or(TransportError::AllTransportsFailed));
        }

        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(payload)) => Ok(payload),
            Ok(Err(_)) => Err(TransportError::AllTransportsFailed),
            Err(_elapsed) => {
                let mut pending = self.pending.lock().await;
                pending.cancel(envelope_id);
                Err(TransportError::AllTransportsFailed)
            }
        }
    }

    /// Dispatch an inbound payload to all registered receivers.
    /// Calls `on_receive()` on each receiver in registration order.
    /// Returns first error (fail-fast) or Ok if all succeed.
    pub async fn dispatch(
        &self,
        payload: &[u8],
        ctx: &ReceiveContext,
    ) -> Result<(), TransportError> {
        if payload.len() > MAX_INBOUND_PAYLOAD_BYTES {
            return Err(TransportError::PayloadTooLarge {
                measured: payload.len(),
                ceiling: MAX_INBOUND_PAYLOAD_BYTES,
            });
        }
        let receivers: Vec<_> = self.receivers.lock().unwrap().clone();
        for receiver in &receivers {
            receiver.on_receive(payload, ctx).await?;
        }
        Ok(())
    }

    /// Send a request via the first sender that does NOT return
    /// `TransportError::Unsupported`. Await the response until `timeout`
    /// elapses, matching it by the **request's** RFC-0871 `envelope_id` —
    /// the id passed here, which is the registry key (RFC-0872 Rule G5.7) —
    /// via the `register_response_handler` / `dispatch_response` pair.
    ///
    /// Mission 0870k-transport-request-response: high-level API.
    /// Caller MUST compute `envelope_id` per RFC-0871 §Algorithms step 2
    /// BEFORE calling this method (the substrate only correlates; it
    /// does not interpret envelope semantics).
    ///
    /// Returns the reply payload bytes (caller decodes per the reply
    /// envelope's `payload_kind`). On timeout returns
    /// `Err(TransportError::AllTransportsFailed)`.
    pub async fn request_response(
        &self,
        payload: &[u8],
        envelope_id: [u8; 32],
        context: &SendContext,
        timeout: Duration,
    ) -> Result<Vec<u8>, TransportError> {
        // Register the response handler BEFORE sending so the reply
        // dispatch path can find it (avoid race where reply arrives
        // before handler is registered).
        let rx = {
            let mut pending = self.pending.lock().await;
            pending
                .register(envelope_id)
                .map_err(|_| TransportError::AllTransportsFailed)?
        };

        // Try senders in order; skip Unsupported. The returned `Vec<u8>`
        // from a successful `send_request` is the synchronous response
        // (substrate auto-delivers it to the registered handler).
        // Async senders return `Ok(())` (empty payload) and rely on
        // `dispatch_response` to deliver the reply later.
        let mut last_err: Option<TransportError> = None;
        let mut sent = false;
        for sender in &self.senders {
            if !sender.is_healthy() {
                continue;
            }
            match sender
                .send_request(payload, envelope_id, context, timeout)
                .await
            {
                Ok(payload) => {
                    sent = true;
                    // Sync reply: deliver via complete() so the
                    // awaiting caller gets the bytes without waiting
                    // for the full timeout. Empty payload means "async;
                    // will deliver via dispatch_response".
                    if !payload.is_empty() {
                        let mut pending = self.pending.lock().await;
                        // Best-effort: if cancel races us, ignore.
                        let _ = pending.complete(envelope_id, payload);
                    }
                    break;
                }
                Err(TransportError::Unsupported(_)) => continue,
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if !sent {
            // Remove the handler we registered — nobody will reply.
            // Use `cancel` (not `complete(empty)`) so the receiver
            // gets cancelled cleanly without seeing a fake payload.
            let mut pending = self.pending.lock().await;
            pending.cancel(envelope_id);
            return Err(last_err.unwrap_or(TransportError::Unsupported(
                "no sender implements send_request".to_owned(),
            )));
        }

        // Await the reply or the timeout.
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(payload)) => Ok(payload),
            Ok(Err(_)) => Err(TransportError::AllTransportsFailed),
            Err(_elapsed) => {
                // Sweep the stale entry via cancel — receiver is
                // already cancelled by the timeout.
                let mut pending = self.pending.lock().await;
                pending.cancel(envelope_id);
                Err(TransportError::AllTransportsFailed)
            }
        }
    }

    /// Register an expectation for a response to the request whose
    /// RFC-0871 `envelope_id` is `envelope_id` — the **request's** id,
    /// which is the registry key (RFC-0872 Rule G5.7). Returns a
    /// `oneshot::Receiver<Vec<u8>>` that resolves when
    /// `dispatch_response` is called with that same id, or the receiver
    /// is dropped (timeout / cancellation).
    ///
    /// Use this when the caller wants to register a handler without
    /// going through `request_response` (e.g. intermediate nodes
    /// forwarding a request and binding both the forward and the
    /// return path).
    pub async fn register_response_handler(
        &self,
        envelope_id: [u8; 32],
    ) -> Result<oneshot::Receiver<Vec<u8>>, TransportError> {
        let mut pending = self.pending.lock().await;
        pending
            .register(envelope_id)
            .map_err(|_| TransportError::AllTransportsFailed)
    }

    /// Deliver a reply to the pending request registered under
    /// `envelope_id`, which is the **request's** RFC-0871 envelope id.
    ///
    /// RFC-0872 Rule G5.7 correlates a request with its response by the
    /// request's envelope id, not by the response's: the reply carries an
    /// envelope id of its own, computed over its own content (Rule G5.5),
    /// and the request's id reaches the reply only inside the response
    /// nonce (Rule G5.2). A caller MUST NOT pass the inbound reply's
    /// `envelope.envelope_id` here — that id is never a registry key, and
    /// a reply handed back under it never matches a pending request.
    /// Recovering the request's id from an inbound reply is the caller's
    /// job; this substrate only correlates.
    ///
    /// **No inbound path calls this method today.**
    /// [`NodeTransport::dispatch`] hands every inbound payload to the
    /// receivers and never consults the pending registry, so an
    /// asynchronous reply is never delivered and
    /// [`NodeTransport::request_response`] can only succeed through a
    /// sender whose `send_request` returns the reply bytes synchronously.
    /// Wiring the inbound half is open work; this method is public so test
    /// infrastructure can inject responses directly.
    ///
    /// Fails closed with `Err(TransportError::AllTransportsFailed)` when no
    /// pending request is registered under `envelope_id`, or when the
    /// awaiting caller has already cancelled. Nothing falls through to
    /// `NetworkReceiver::on_receive` from here: an unknown reply is an
    /// error the caller must handle, not a payload this method
    /// re-dispatches.
    pub async fn dispatch_response(
        &self,
        envelope_id: [u8; 32],
        payload: Vec<u8>,
    ) -> Result<(), TransportError> {
        let mut pending = self.pending.lock().await;
        pending
            .complete(envelope_id, payload)
            .map_err(|_| TransportError::AllTransportsFailed)
    }

    /// Sweep stale pending entries older than `timeout`. Returns count
    /// of entries evicted. Called by background sweeper tasks or on
    /// shutdown.
    pub async fn evict_expired_pending(&self, timeout: Duration) -> usize {
        use std::time::Instant;

        let mut pending = self.pending.lock().await;
        pending.evict_expired(Instant::now(), timeout)
    }

    /// Number of in-flight pending entries. For diagnostics/tests.
    pub async fn pending_count(&self) -> usize {
        let pending = self.pending.lock().await;
        pending.len()
    }

    /// Return list of healthy transport names.
    pub fn healthy_transports(&self) -> Vec<String> {
        self.senders
            .iter()
            .filter(|s| s.is_healthy())
            .map(|s| s.name().to_string())
            .collect()
    }

    /// Return count of total transports.
    pub fn transport_count(&self) -> usize {
        self.senders.len()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use async_trait::async_trait;

    use crate::node_transport::NodeTransport;
    use crate::sender::{NetworkSender, SendContext, TransportError};

    /// Maximum inbound payload size accepted by [`NodeTransport::dispatch`]
    /// (RFC-0981 FW-0981-8).
    ///
    /// The transport layer refuses a payload larger than this before any
    /// receiver sees it. `QuotaRouterHandler::on_receive` applies the same
    /// ceiling after charging its D9 budget, so a router reached through another
    /// dispatch path still refuses an over-ceiling frame.
    pub const MAX_INBOUND_PAYLOAD_BYTES: usize = 1_048_576;

    struct MockSender {
        name: String,
        healthy: bool,
        should_fail: bool,
    }

    impl MockSender {
        fn new(name: &str) -> Self {
            Self {
                name: name.to_string(),
                healthy: true,
                should_fail: false,
            }
        }

        fn unhealthy(name: &str) -> Self {
            Self {
                name: name.to_string(),
                healthy: false,
                should_fail: false,
            }
        }

        fn failing(name: &str) -> Self {
            Self {
                name: name.to_string(),
                healthy: true,
                should_fail: true,
            }
        }
    }

    /// A sender that can address **one** peer (RFC-0876 Rule G5.19).
    ///
    /// It records the peer it was asked to address, so a test can pin that
    /// the delivery went to that peer and to no other.
    struct PeerSender {
        name: String,
        healthy: bool,
        seen: std::sync::Mutex<Vec<[u8; 32]>>,
    }

    impl PeerSender {
        fn new(name: &str) -> Self {
            Self {
                name: name.to_string(),
                healthy: true,
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn seen(&self) -> Vec<[u8; 32]> {
            self.seen.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl NetworkSender for PeerSender {
        async fn send(&self, _payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            Ok(())
        }

        async fn send_to_peer(
            &self,
            peer: [u8; 32],
            _payload: &[u8],
            _ctx: &SendContext,
        ) -> Result<(), TransportError> {
            if !self.healthy {
                return Err(TransportError::Unhealthy);
            }
            self.seen.lock().unwrap().push(peer);
            Ok(())
        }

        fn name(&self) -> &str {
            &self.name
        }

        fn is_healthy(&self) -> bool {
            self.healthy
        }
    }

    /// RFC-0876 Rule G5.19: the one-peer send reaches the peer it names,
    /// and the fan-out is not a fallback.
    ///
    /// A sender that cannot address one peer answers `Unsupported`, and
    /// the sender that can answers it. The peer-targeted send must reach
    /// the second one and record **only** the peer it was asked for.
    #[tokio::test]
    async fn send_to_peer_reaches_the_named_peer_and_no_other() {
        let plain = Arc::new(MockSender::new("plain"));
        let peer_sender = Arc::new(PeerSender::new("peer"));
        let transport = NodeTransport::new(vec![plain, peer_sender.clone()]);

        transport
            .send_to_peer(b"payload", &ctx(), [0x11u8; 32])
            .await
            .expect("the peer sender answers");

        assert_eq!(
            peer_sender.seen(),
            vec![[0x11u8; 32]],
            "the delivery must reach the named peer, and only it"
        );
    }

    /// RFC-0876 Rule G5.19: when no sender can address the named peer,
    /// the send fails closed. It MUST NOT fall back to the fan-out.
    #[tokio::test]
    async fn send_to_peer_fails_closed_when_no_sender_can_address_the_peer() {
        let plain = Arc::new(MockSender::new("plain"));
        let transport = NodeTransport::new(vec![plain]);

        let err = transport
            .send_to_peer(b"payload", &ctx(), [0x22u8; 32])
            .await
            .expect_err("no sender can address the peer");

        assert!(
            matches!(err, TransportError::PeerUnbound),
            "the refusal must be the unbound-peer error, got {err:?}"
        );
    }

    /// RFC-0876 Rule G5.19: the request twin fails closed the same way,
    /// and it does not leave a pending response registered.
    #[tokio::test]
    async fn request_response_to_peer_fails_closed_when_no_sender_can_address_the_peer() {
        let plain = Arc::new(MockSender::new("plain"));
        let transport = NodeTransport::new(vec![plain]);

        let err = transport
            .request_response_to_peer(
                b"payload",
                [0x33u8; 32],
                &ctx(),
                Duration::from_millis(50),
                [0x44u8; 32],
            )
            .await
            .expect_err("no sender can address the peer");

        assert!(
            matches!(err, TransportError::PeerUnbound),
            "the refusal must be the unbound-peer error, got {err:?}"
        );
    }

    #[async_trait]
    impl NetworkSender for MockSender {
        async fn send(&self, _payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            if self.should_fail {
                Err(TransportError::AdapterFailure(self.name.clone()))
            } else {
                Ok(())
            }
        }

        fn name(&self) -> &str {
            &self.name
        }

        fn is_healthy(&self) -> bool {
            self.healthy
        }
    }

    fn ctx() -> SendContext {
        SendContext {
            mission_id: [0u8; 32],
            priority: 0,
            source_peer: [0u8; 32],
            origin_gateway: [0u8; 32],
        }
    }

    fn senders(list: Vec<MockSender>) -> Vec<Arc<dyn NetworkSender>> {
        list.into_iter()
            .map(|s| Arc::new(s) as Arc<dyn NetworkSender>)
            .collect()
    }

    #[tokio::test]
    async fn broadcast_all_healthy() {
        let t = NodeTransport::new(senders(vec![
            MockSender::new("a"),
            MockSender::new("b"),
            MockSender::new("c"),
        ]));
        assert_eq!(t.broadcast(b"data", &ctx()).await, 3);
    }

    #[tokio::test]
    async fn broadcast_skips_unhealthy() {
        let t = NodeTransport::new(senders(vec![
            MockSender::new("a"),
            MockSender::unhealthy("b"),
            MockSender::new("c"),
        ]));
        assert_eq!(t.broadcast(b"data", &ctx()).await, 2);
    }

    #[tokio::test]
    async fn broadcast_all_unhealthy() {
        let t = NodeTransport::new(senders(vec![
            MockSender::unhealthy("a"),
            MockSender::unhealthy("b"),
        ]));
        assert_eq!(t.broadcast(b"data", &ctx()).await, 0);
    }

    #[tokio::test]
    async fn broadcast_skips_failing() {
        let t = NodeTransport::new(senders(vec![
            MockSender::new("a"),
            MockSender::failing("b"),
            MockSender::new("c"),
        ]));
        assert_eq!(t.broadcast(b"data", &ctx()).await, 2);
    }

    #[tokio::test]
    async fn send_best_first_success() {
        let t = NodeTransport::new(senders(vec![MockSender::new("a"), MockSender::new("b")]));
        assert!(t.send_best(b"data", &ctx()).await.is_ok());
    }

    #[tokio::test]
    async fn send_best_failover() {
        let t = NodeTransport::new(senders(vec![
            MockSender::failing("a"),
            MockSender::new("b"),
        ]));
        assert!(t.send_best(b"data", &ctx()).await.is_ok());
    }

    #[tokio::test]
    async fn send_best_all_fail() {
        let t = NodeTransport::new(senders(vec![
            MockSender::failing("a"),
            MockSender::failing("b"),
        ]));
        let result = t.send_best(b"data", &ctx()).await;
        assert!(matches!(result, Err(TransportError::AllTransportsFailed)));
    }

    #[tokio::test]
    async fn send_best_skips_unhealthy() {
        let t = NodeTransport::new(senders(vec![
            MockSender::unhealthy("a"),
            MockSender::new("b"),
        ]));
        assert!(t.send_best(b"data", &ctx()).await.is_ok());
    }

    #[tokio::test]
    async fn send_best_all_unhealthy() {
        let t = NodeTransport::new(senders(vec![
            MockSender::unhealthy("a"),
            MockSender::unhealthy("b"),
        ]));
        assert!(matches!(
            t.send_best(b"data", &ctx()).await,
            Err(TransportError::Unhealthy)
        ));
    }

    #[test]
    fn healthy_transports() {
        let t = NodeTransport::new(senders(vec![
            MockSender::new("a"),
            MockSender::unhealthy("b"),
            MockSender::new("c"),
        ]));
        assert_eq!(t.healthy_transports(), vec!["a", "c"]);
    }

    #[test]
    fn transport_count() {
        let t = NodeTransport::new(senders(vec![MockSender::new("a"), MockSender::new("b")]));
        assert_eq!(t.transport_count(), 2);
    }

    #[test]
    fn transport_count_empty() {
        let t = NodeTransport::new(vec![]);
        assert_eq!(t.transport_count(), 0);
    }

    #[tokio::test]
    async fn broadcast_empty_senders() {
        let t = NodeTransport::new(vec![]);
        assert_eq!(t.broadcast(b"data", &ctx()).await, 0);
    }

    // === Payload transport regression tests ===

    use std::sync::Mutex;

    /// CapturingSender records payloads received by send().
    struct CapturingSender {
        captured: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl CapturingSender {
        fn new(captured: Arc<Mutex<Vec<Vec<u8>>>>) -> Self {
            Self { captured }
        }
    }

    #[async_trait]
    impl NetworkSender for CapturingSender {
        async fn send(&self, payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            self.captured.lock().unwrap().push(payload.to_vec());
            Ok(())
        }
        fn name(&self) -> &str {
            "capturing"
        }
        fn is_healthy(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn send_best_passes_payload_to_sender() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let t = NodeTransport::new(vec![Arc::new(CapturingSender::new(captured.clone()))]);
        let payload = b"test payload for send_best";
        t.send_best(payload, &ctx()).await.unwrap();
        let payloads = captured.lock().unwrap();
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0], b"test payload for send_best");
    }

    #[tokio::test]
    async fn broadcast_passes_payload_to_all_senders() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let t = NodeTransport::new(vec![
            Arc::new(CapturingSender::new(captured.clone())),
            Arc::new(CapturingSender::new(captured.clone())),
        ]);
        let payload = b"broadcast payload";
        let count = t.broadcast(payload, &ctx()).await;
        assert_eq!(count, 2);
        let payloads = captured.lock().unwrap();
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0], b"broadcast payload");
        assert_eq!(payloads[1], b"broadcast payload");
    }

    #[tokio::test]
    async fn failover_preserves_payload() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let t = NodeTransport::new(vec![
            Arc::new(MockSender::failing("fail")),
            Arc::new(CapturingSender::new(captured.clone())),
        ]);
        let payload = b"failover payload";
        t.send_best(payload, &ctx()).await.unwrap();
        let payloads = captured.lock().unwrap();
        assert_eq!(payloads.len(), 1);
        assert_eq!(payloads[0], b"failover payload");
    }

    // === Receiver dispatch tests ===

    use crate::receiver::{NetworkReceiver, ReceiveContext};

    struct MockReceiver {
        name: String,
        captured: Arc<Mutex<Vec<Vec<u8>>>>,
        should_fail: bool,
    }

    impl MockReceiver {
        fn new(name: &str) -> Self {
            Self {
                name: name.to_string(),
                captured: Arc::new(Mutex::new(Vec::new())),
                should_fail: false,
            }
        }

        fn failing(name: &str) -> Self {
            Self {
                name: name.to_string(),
                captured: Arc::new(Mutex::new(Vec::new())),
                should_fail: true,
            }
        }

        fn captured(&self) -> Vec<Vec<u8>> {
            self.captured.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl NetworkReceiver for MockReceiver {
        async fn on_receive(
            &self,
            payload: &[u8],
            _ctx: &ReceiveContext,
        ) -> Result<(), TransportError> {
            if self.should_fail {
                Err(TransportError::AdapterFailure(self.name.clone()))
            } else {
                self.captured.lock().unwrap().push(payload.to_vec());
                Ok(())
            }
        }

        fn name(&self) -> &str {
            &self.name
        }
    }

    fn recv_ctx() -> ReceiveContext {
        ReceiveContext {
            source_transport: "test".to_string(),
            mission_id: [0u8; 32],
            sender_id: None,
        }
    }

    #[tokio::test]
    async fn dispatch_empty_receivers() {
        let t = NodeTransport::new(vec![]);
        assert!(t.dispatch(b"data", &recv_ctx()).await.is_ok());
    }

    #[tokio::test]
    async fn dispatch_single_receiver() {
        let receiver = Arc::new(MockReceiver::new("rx1"));
        let rx_clone = Arc::clone(&receiver);
        let t = NodeTransport::new(vec![]);
        t.register_receiver(receiver);
        t.dispatch(b"hello", &recv_ctx()).await.unwrap();
        assert_eq!(rx_clone.captured(), vec![b"hello".to_vec()]);
    }

    #[tokio::test]
    async fn dispatch_multiple_receivers() {
        let rx1 = Arc::new(MockReceiver::new("rx1"));
        let rx2 = Arc::new(MockReceiver::new("rx2"));
        let rx1_clone = Arc::clone(&rx1);
        let rx2_clone = Arc::clone(&rx2);
        let t = NodeTransport::new(vec![]);
        t.register_receiver(rx1);
        t.register_receiver(rx2);
        t.dispatch(b"data", &recv_ctx()).await.unwrap();
        assert_eq!(rx1_clone.captured(), vec![b"data".to_vec()]);
        assert_eq!(rx2_clone.captured(), vec![b"data".to_vec()]);
    }

    #[tokio::test]
    async fn dispatch_fail_fast_on_first_error() {
        let rx1 = Arc::new(MockReceiver::failing("rx1"));
        let rx2 = Arc::new(MockReceiver::new("rx2"));
        let rx2_clone = Arc::clone(&rx2);
        let t = NodeTransport::new(vec![]);
        t.register_receiver(rx1);
        t.register_receiver(rx2);
        let result = t.dispatch(b"data", &recv_ctx()).await;
        assert!(matches!(result, Err(TransportError::AdapterFailure(_))));
        // rx2 should NOT have been called (fail-fast)
        assert_eq!(rx2_clone.captured(), Vec::<Vec<u8>>::new());
    }

    /// FW-0981-8: a payload over the transport ceiling is refused before any
    /// receiver sees it.
    #[tokio::test]
    async fn dispatch_refuses_an_over_ceiling_payload() {
        let receiver = Arc::new(MockReceiver::new("rx1"));
        let rx_clone = Arc::clone(&receiver);
        let t = NodeTransport::new(vec![]);
        t.register_receiver(receiver);
        let payload = vec![0u8; MAX_INBOUND_PAYLOAD_BYTES + 1];
        let err = t.dispatch(&payload, &recv_ctx()).await.unwrap_err();
        assert!(
            matches!(
                err,
                TransportError::PayloadTooLarge {
                    measured,
                    ceiling
                } if measured == MAX_INBOUND_PAYLOAD_BYTES + 1
                    && ceiling == MAX_INBOUND_PAYLOAD_BYTES
            ),
            "got {err:?}"
        );
        assert!(
            rx_clone.captured().is_empty(),
            "an over-ceiling payload must not reach a receiver"
        );
    }

    #[tokio::test]
    async fn dispatch_preserves_payload() {
        let receiver = Arc::new(MockReceiver::new("rx1"));
        let rx_clone = Arc::clone(&receiver);
        let t = NodeTransport::new(vec![]);
        t.register_receiver(receiver);
        let payload = b"exact payload bytes";
        t.dispatch(payload, &recv_ctx()).await.unwrap();
        assert_eq!(rx_clone.captured(), vec![payload.to_vec()]);
    }

    // === Request/response tests (mission 0870k AC-7..AC-10) ===

    /// Mock sender that records `send_request` calls + returns a
    /// canned response.
    struct MockRequestSender {
        name: String,
        canned_response: Vec<u8>,
    }

    impl MockRequestSender {
        fn new(name: &str, response: &[u8]) -> Self {
            Self {
                name: name.to_string(),
                canned_response: response.to_vec(),
            }
        }
    }

    #[async_trait]
    impl NetworkSender for MockRequestSender {
        async fn send(&self, _payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            Ok(())
        }

        async fn send_request(
            &self,
            _payload: &[u8],
            _envelope_id: [u8; 32],
            _context: &SendContext,
            _timeout: Duration,
        ) -> Result<Vec<u8>, TransportError> {
            Ok(self.canned_response.clone())
        }

        fn name(&self) -> &str {
            &self.name
        }

        fn is_healthy(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn request_response_unsupported_sender_returns_error() {
        // MockSender has the default `send_request = Err(Unsupported)` body.
        let t = NodeTransport::new(senders(vec![MockSender::new("unsupported-a")]));
        let result = t
            .request_response(b"req", [1u8; 32], &ctx(), Duration::from_millis(50))
            .await;
        assert!(matches!(result, Err(TransportError::Unsupported(_))));
        // Pending entry should be cleaned up after the cancel.
        assert_eq!(t.pending_count().await, 0);
    }

    #[tokio::test]
    async fn request_response_round_trip_via_mock_sender() {
        // Sender returns canned reply synchronously, so the substrate
        // completes the pending entry itself. No reply envelope id is
        // involved: correlation is by the request's envelope_id, which is
        // the key registered here (RFC-0872 Rule G5.7).
        let envelope_id = [42u8; 32];
        let reply_payload = b"reply bytes";
        let t = NodeTransport::new(vec![Arc::new(MockRequestSender::new(
            "mocksendreq",
            reply_payload,
        ))]);

        let result = t
            .request_response(b"req", envelope_id, &ctx(), Duration::from_secs(1))
            .await
            .expect("request_response succeeds");
        assert_eq!(result, reply_payload);
        // Pending registry is empty after round-trip.
        assert_eq!(t.pending_count().await, 0);
    }

    #[tokio::test]
    async fn dispatch_response_unknown_envelope_id_returns_err() {
        let t = NodeTransport::new(vec![]);
        let result = t.dispatch_response([99u8; 32], b"orphan".to_vec()).await;
        assert!(matches!(result, Err(TransportError::AllTransportsFailed)));
        // No panic; pending registry stays empty.
        assert_eq!(t.pending_count().await, 0);
    }

    #[tokio::test]
    async fn register_response_handler_drop_on_caller_cancel() {
        let t = NodeTransport::new(vec![]);
        let envelope_id = [7u8; 32];
        let rx = t
            .register_response_handler(envelope_id)
            .await
            .expect("register");
        assert_eq!(t.pending_count().await, 1);
        drop(rx); // caller cancels
                  // dispatch_response now fails (ReceiverDropped) but entry is
                  // removed.
        let result = t.dispatch_response(envelope_id, b"too-late".to_vec()).await;
        assert!(matches!(result, Err(TransportError::AllTransportsFailed)));
        assert_eq!(t.pending_count().await, 0);
    }
}
