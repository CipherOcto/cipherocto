use async_trait::async_trait;

/// Context for sending a payload through the transport layer.
#[derive(Debug, Default)]
pub struct SendContext {
    /// Mission-scoped identifier (zero if not mission-scoped).
    pub mission_id: [u8; 32],
    /// Priority level (0 = lowest, 255 = highest).
    pub priority: u8,
    /// Source peer public key (identifies the sending node).
    pub source_peer: [u8; 32],
    /// Gateway that first injected this envelope.
    pub origin_gateway: [u8; 32],
}

/// Errors that can occur during transport operations.
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    /// A single adapter failed to send.
    #[error("adapter failure: {0}")]
    AdapterFailure(String),

    /// All configured transports failed to deliver the payload.
    #[error("all transports failed")]
    AllTransportsFailed,

    /// Failed to construct a transport envelope from the payload.
    #[error("envelope construction failed: {0}")]
    EnvelopeConstruction(String),

    /// The transport is unhealthy and was skipped.
    #[error("transport unhealthy")]
    Unhealthy,

    /// A governance check rejected the operation (e.g. domain
    /// decommissioned, sender kicked, lifecycle Rebooting).
    #[error("governance violation: {0}")]
    GovernanceViolation(String),

    /// The transport does not implement the requested operation (e.g.
    /// `send_request` on a fire-and-forget sender like the UDP adapter).
    /// Carries a human-readable reason for diagnostics.
    ///
    /// Mission 0870k-transport-request-response: added to allow
    /// `NodeTransport::request_response` to skip senders that don't
    /// implement request/response.
    #[error("operation not supported: {0}")]
    Unsupported(String),

    /// The payload does not fit the carrier it is bound for.
    ///
    /// RFC-0858 §3.4: a relay MUST reject an envelope whose declared or
    /// measured size exceeds the carrier ceiling of the transport it arrived
    /// on. The bridge raises this instead of forwarding an envelope the
    /// carrier cannot carry.
    #[error("payload too large: {measured} bytes exceeds the ceiling of {ceiling} bytes")]
    PayloadTooLarge {
        /// The measured size of the payload that was refused.
        measured: usize,
        /// The ceiling the payload exceeded.
        ceiling: usize,
    },

    /// No healthy sender is bound to the peer the envelope names.
    ///
    /// RFC-0876 Rule G5.19: a sender that cannot resolve the name to a
    /// node it knows MUST NOT deliver the envelope. The one-peer send
    /// fails closed with this rather than falling back to the fan-out,
    /// because the fan-out delivers to peers the rule does not name.
    #[error("no healthy sender is bound to the peer the envelope names")]
    PeerUnbound,

    /// The receiver-owned global inbound budget is exhausted (RFC-0981 D9).
    ///
    /// A distinct variant so a caller can tell a D9 refusal from an adapter
    /// or construction failure; the frame is refused before classification.
    #[error("inbound budget exhausted")]
    BudgetExhausted,

    /// The legacy discriminator envelope form is removed (RFC-0981 D10).
    #[error("legacy discriminator envelope form is removed")]
    LegacyFormRemoved,

    /// A protocol-layer refusal, naming the `ProtocolError` class that
    /// refused the frame (RFC-0981 FW-0981-10).
    ///
    /// `TransportError` carries no `ProtocolError` variant because
    /// `octo-transport` is a leaf crate that does not depend on
    /// `octo-protocol`; `class` names the refusing variant and `detail`
    /// preserves its display text.
    #[error("protocol refusal ({class}): {detail}")]
    ProtocolRefusal {
        /// The refusing `ProtocolError` variant name.
        class: String,
        /// The protocol error's display text.
        detail: String,
    },
}

/// General-purpose outbound transport trait.
///
/// Any code that needs to send data through the network — sync engines,
/// agent runtimes, marketplace services — uses this trait. Implementors
/// bridge from platform-specific adapters to a uniform send interface.
#[async_trait]
pub trait NetworkSender: Send + Sync {
    /// Send a raw payload through this transport.
    async fn send(&self, payload: &[u8], context: &SendContext) -> Result<(), TransportError>;

    /// Send a request and await a correlated response.
    ///
    /// Default body returns `Err(TransportError::Unsupported(...))` so
    /// existing senders (UDP adapter, `PlatformAdapterBridge`, …) remain
    /// source-compatible without modification.
    ///
    /// `envelope_id` MUST equal the `NodeEnvelope::envelope_id` field of
    /// the wrapping envelope (RFC-0871 §Algorithms step 2).
    ///
    /// **The receiver does NOT echo that id back.** Rule G5.5 forbids it: a
    /// reply correlates inside its **response nonce**, which commits to the
    /// request's `envelope_id` — the reply carries its own id, and a receiver
    /// that correlates on the reply's own id is the failure mode Rule G5.7
    /// names. This comment used to say the receiver echoes the request's id
    /// and that `NodeTransport::dispatch_response` matches by id; an
    /// implementer following it would extract the reply's own id and conclude
    /// the diagnosis was wrong.
    ///
    /// All three documents now state the same contract, so this note no
    /// longer needs to name a disagreement. `dispatch_response`'s doc says a
    /// caller MUST NOT pass the inbound reply's `envelope.envelope_id`, and
    /// `request_response`'s module doc says the reply does not echo the
    /// request's id. The contract is stated once, in RFC-0872 Rules G5.5 and
    /// G5.7.
    ///
    /// `dispatch_response` is still unwired: `NodeTransport::dispatch` hands
    /// every inbound payload to the receivers and never consults the pending
    /// registry, so an asynchronous reply is never delivered and this method
    /// can only succeed through a sender whose `send_request` returns the
    /// reply bytes synchronously.
    ///
    /// `timeout` bounds the total time waiting for the response. On
    /// expiry, returns `Err(TransportError::AllTransportsFailed)` (the
    /// existing variant — no new error).
    ///
    /// Mission 0870k-transport-request-response: defaults to `Unsupported`
    /// for backward-compat; real senders override this method to perform
    /// the actual request/response round-trip.
    async fn send_request(
        &self,
        _payload: &[u8],
        _envelope_id: [u8; 32],
        _context: &SendContext,
        _timeout: std::time::Duration,
    ) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Unsupported(
            "send_request not implemented".to_owned(),
        ))
    }

    /// Return the transport name for diagnostics.
    fn name(&self) -> &str;

    /// Whether this transport is currently healthy and can send.
    fn is_healthy(&self) -> bool;

    /// The RFC-0850 transport code this sender carries, when it declares one.
    ///
    /// RFC-0858 §3.2 requires a relay to forward an envelope over the
    /// transport the layer's transport vector names, so the substrate needs a
    /// way to bind a sender to a transport code. A sender that does not
    /// implement a platform returns `None`, which means "this sender does
    /// not declare a code" — **not** "this sender may carry any code".
    ///
    /// The default is `None` so that existing adapters keep compiling; a
    /// bridge that must forward over a named transport refuses to pick a
    /// sender that does not declare that code.
    fn transport_type(&self) -> Option<u16> {
        None
    }

    /// Send a request to **one** peer and await its correlated response.
    ///
    /// The request/response twin of [`NetworkSender::send_to_peer`], and
    /// the peer-scoped counterpart of [`NetworkSender::send_request`].
    ///
    /// The default **refuses** with [`TransportError::Unsupported`], for
    /// the same reason: a sender that cannot address one peer MUST NOT
    /// fall back to the fan-out.
    async fn send_request_to_peer(
        &self,
        _peer: [u8; 32],
        _payload: &[u8],
        _envelope_id: [u8; 32],
        _context: &SendContext,
        _timeout: std::time::Duration,
    ) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Unsupported(
            "this sender cannot address a single peer".to_owned(),
        ))
    }

    /// Send a payload to **one** peer, and to no other peer.
    ///
    /// RFC-0876 Rule G5.19: a sender that addresses an envelope to
    /// `RecipientRef::Named(did)` MUST deliver that envelope to the node
    /// whose canonical DID is `did`, and to no other node. A sender that
    /// can reach a named peer answers that here.
    ///
    /// The default **refuses** with [`TransportError::Unsupported`]: a
    /// sender that cannot address one peer MUST NOT fall back to the
    /// fan-out, because the fan-out delivers the envelope to peers the
    /// rule does not name. A substrate whose carrier reaches one peer at a
    /// time (a TCP connection to that peer, say) overrides this.
    ///
    /// `peer` is the **node id** of the peer — 32 bytes — because the
    /// transport layer is envelope-agnostic and does not know a DID form.
    /// The caller that knows the canonical DID resolves it to a node id
    /// first (RFC-0876 Rule G5.19).
    async fn send_to_peer(
        &self,
        _peer: [u8; 32],
        _payload: &[u8],
        _context: &SendContext,
    ) -> Result<(), TransportError> {
        Err(TransportError::Unsupported(
            "this sender cannot address a single peer".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_context_default() {
        let ctx = SendContext::default();
        assert_eq!(ctx.mission_id, [0u8; 32]);
        assert_eq!(ctx.priority, 0);
        assert_eq!(ctx.source_peer, [0u8; 32]);
        assert_eq!(ctx.origin_gateway, [0u8; 32]);
    }

    #[test]
    fn send_context_with_values() {
        let ctx = SendContext {
            mission_id: [1u8; 32],
            priority: 255,
            source_peer: [2u8; 32],
            origin_gateway: [3u8; 32],
        };
        assert_eq!(ctx.mission_id, [1u8; 32]);
        assert_eq!(ctx.priority, 255);
        assert_eq!(ctx.source_peer, [2u8; 32]);
        assert_eq!(ctx.origin_gateway, [3u8; 32]);
    }

    #[test]
    fn transport_error_display() {
        let cases = vec![
            (
                TransportError::AdapterFailure("test".into()),
                "adapter failure: test",
            ),
            (TransportError::AllTransportsFailed, "all transports failed"),
            (
                TransportError::EnvelopeConstruction("bad".into()),
                "envelope construction failed: bad",
            ),
            (TransportError::Unhealthy, "transport unhealthy"),
            (
                TransportError::GovernanceViolation("denied".into()),
                "governance violation: denied",
            ),
            (
                TransportError::Unsupported("send_request not implemented".into()),
                "operation not supported: send_request not implemented",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(format!("{}", err), expected);
        }
    }

    #[test]
    fn transport_error_debug() {
        let err = TransportError::AdapterFailure("test".into());
        let debug = format!("{:?}", err);
        assert!(debug.contains("AdapterFailure"));
        assert!(debug.contains("test"));
    }

    #[test]
    fn send_context_debug() {
        let ctx = SendContext::default();
        let debug = format!("{:?}", ctx);
        assert!(debug.contains("SendContext"));
        assert!(debug.contains("mission_id"));
    }
}
