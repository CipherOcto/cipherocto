use std::sync::Arc;

use async_trait::async_trait;
use octo_network::dot::adapters::PlatformAdapter;
use octo_network::dot::envelope::{DeterministicEnvelope, MessageType};
use octo_network::dot::error::PlatformAdapterError;
use octo_network::dot::BroadcastDomainId;

use crate::sender::{NetworkSender, SendContext, TransportError};
use crate::signer::EnvelopeSigner;

/// Bridges a `PlatformAdapter` to the `NetworkSender` trait.
///
/// Wraps any platform-specific adapter (Telegram, Discord, QUIC, etc.)
/// and presents it as a general-purpose `NetworkSender` that can deliver
/// payloads by constructing `DeterministicEnvelope`s.
///
/// The bridge **signs** every envelope it builds, with the key its
/// [`EnvelopeSigner`] exposes, and writes that key into `source_peer`. It
/// cannot send an unsigned frame: every verifying adapter refuses one, and
/// the two adapters that decode without verifying would accept a frame whose
/// `source_peer` is a self-asserted claim.
pub struct PlatformAdapterBridge {
    adapter: Arc<dyn PlatformAdapter>,
    domain: BroadcastDomainId,
    signer: Arc<dyn EnvelopeSigner>,
}

impl PlatformAdapterBridge {
    /// Create a new bridge for the given adapter, domain and signing key.
    ///
    /// The signer is mandatory. There is no unsigned constructor: a bridge
    /// with no key cannot produce a frame a verifying adapter will accept,
    /// and the alternative — sending one anyway — is what the two
    /// non-verifying adapters would admit.
    pub fn new(
        adapter: Arc<dyn PlatformAdapter>,
        domain: BroadcastDomainId,
        signer: Arc<dyn EnvelopeSigner>,
    ) -> Self {
        Self {
            adapter,
            domain,
            signer,
        }
    }

    /// Build the carrier envelope, signed.
    ///
    /// `source_peer` is the signer's public key, **not** `ctx.source_peer`:
    /// the adapters verify against `source_peer`, so a caller-supplied value
    /// could never be authenticated by this frame's signature. Overriding it
    /// changes `derive_envelope_id`, which covers `source_peer` — the
    /// override is bound into the id, and the id is covered by the signature.
    ///
    /// Order matters: `to_signing_bytes` includes `envelope_id`, so the id is
    /// derived first and signed second.
    ///
    /// # Errors
    /// [`TransportError::EnvelopeConstruction`] when the signer refuses.
    fn build_envelope(
        &self,
        payload: &[u8],
        ctx: &SendContext,
    ) -> Result<DeterministicEnvelope, TransportError> {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut envelope = DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [0u8; 32],
            mission_id: ctx.mission_id,
            source_peer: self.signer.public_key(),
            origin_gateway: ctx.origin_gateway,
            logical_timestamp: timestamp,
            ttl_hops: 10,
            payload_hash: *blake3::hash(payload).as_bytes(),
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        };
        envelope.envelope_id = envelope.derive_envelope_id();
        envelope.signature = self
            .signer
            .sign(&envelope.to_signing_bytes())
            .map_err(|e| TransportError::EnvelopeConstruction(format!("envelope signing: {e}")))?;
        Ok(envelope)
    }
}

fn adapter_error_to_transport(e: PlatformAdapterError) -> TransportError {
    TransportError::AdapterFailure(format!("{e}"))
}

#[async_trait]
impl NetworkSender for PlatformAdapterBridge {
    async fn send(&self, payload: &[u8], ctx: &SendContext) -> Result<(), TransportError> {
        self.adapter
            .health_check()
            .await
            .map_err(|_e| TransportError::Unhealthy)?;
        // Built before the send, and failing closed: a frame that cannot be
        // signed never reaches the adapter.
        let envelope = self.build_envelope(payload, ctx)?;
        self.adapter
            .send_message(&self.domain, &envelope, payload)
            .await
            .map_err(adapter_error_to_transport)?;
        Ok(())
    }

    async fn send_to_peer(
        &self,
        peer: [u8; 32],
        payload: &[u8],
        ctx: &SendContext,
    ) -> Result<(), TransportError> {
        self.adapter
            .health_check()
            .await
            .map_err(|_e| TransportError::Unhealthy)?;
        let envelope = self.build_envelope(payload, ctx)?;
        match self
            .adapter
            .send_message_to_peer(peer, &self.domain, &envelope, payload)
            .await
        {
            Ok(_receipt) => Ok(()),
            // The adapter cannot address one peer: surface `Unsupported` so
            // `NodeTransport` tries the next sender and fails closed with
            // `PeerUnbound` rather than falling back to the fan-out.
            Err(PlatformAdapterError::Unimplemented { platform, action }) => {
                Err(TransportError::Unsupported(format!("{platform}: {action}")))
            }
            Err(e) => Err(adapter_error_to_transport(e)),
        }
    }

    fn name(&self) -> &str {
        self.adapter.platform_type().name()
    }

    fn is_healthy(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use octo_network::dot::adapters::{
        CapabilityReport, DeliveryReceipt, PlatformAdapter, RawPlatformMessage,
    };
    use octo_network::dot::envelope::DeterministicEnvelope;
    use octo_network::dot::error::PlatformAdapterError;
    use octo_network::dot::{BroadcastDomainId, PlatformType};

    use crate::adapter_bridge::PlatformAdapterBridge;
    use crate::sender::{NetworkSender, SendContext, TransportError};

    /// Mock adapter that always succeeds.
    struct MockAdapter {
        platform_type: PlatformType,
    }

    impl MockAdapter {
        fn new(pt: PlatformType) -> Self {
            Self { platform_type: pt }
        }
    }

    #[async_trait]
    impl PlatformAdapter for MockAdapter {
        async fn send_message(
            &self,
            _domain: &BroadcastDomainId,
            _envelope: &DeterministicEnvelope,
            _payload: &[u8],
        ) -> Result<DeliveryReceipt, PlatformAdapterError> {
            Ok(DeliveryReceipt {
                platform_message_id: "mock-001".to_string(),
                delivered_at: 1000,
            })
        }

        async fn receive_messages(
            &self,
            _domain: &BroadcastDomainId,
        ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
            Ok(vec![])
        }

        fn canonicalize(
            &self,
            _raw: &RawPlatformMessage,
        ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
            Ok(DeterministicEnvelope::default())
        }

        fn capabilities(&self) -> CapabilityReport {
            CapabilityReport {
                max_payload_bytes: 4096,
                supports_fragmentation: false,
                supports_encryption: false,
                supports_raw_binary: true,
                rate_limit_per_second: 100,
                media_capabilities: None,
                ..Default::default()
            }
        }

        fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
            BroadcastDomainId::new(self.platform_type, platform_id)
        }

        fn platform_type(&self) -> PlatformType {
            self.platform_type
        }
    }

    /// Mock adapter that always fails.
    struct FailingMockAdapter;

    #[async_trait]
    impl PlatformAdapter for FailingMockAdapter {
        async fn send_message(
            &self,
            _domain: &BroadcastDomainId,
            _envelope: &DeterministicEnvelope,
            _payload: &[u8],
        ) -> Result<DeliveryReceipt, PlatformAdapterError> {
            Err(PlatformAdapterError::Unreachable {
                platform: "mock-fail".to_string(),
                reason: "simulated failure".to_string(),
            })
        }

        async fn receive_messages(
            &self,
            _domain: &BroadcastDomainId,
        ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
            Ok(vec![])
        }

        fn canonicalize(
            &self,
            _raw: &RawPlatformMessage,
        ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
            Ok(DeterministicEnvelope::default())
        }

        fn capabilities(&self) -> CapabilityReport {
            CapabilityReport {
                max_payload_bytes: 4096,
                supports_fragmentation: false,
                supports_encryption: false,
                supports_raw_binary: true,
                rate_limit_per_second: 100,
                media_capabilities: None,
                ..Default::default()
            }
        }

        fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
            BroadcastDomainId::new(PlatformType::Webhook, platform_id)
        }

        fn platform_type(&self) -> PlatformType {
            PlatformType::Webhook
        }
    }

    fn test_domain() -> BroadcastDomainId {
        BroadcastDomainId::new(PlatformType::Webhook, "test.example.com")
    }

    /// A real signing key, so the frames these tests build are the frames a
    /// verifying adapter would accept.
    fn test_signer() -> Arc<dyn crate::signer::EnvelopeSigner> {
        crate::signer::testing::TestSigner::shared([0x5Au8; 32])
    }

    fn test_ctx() -> SendContext {
        SendContext {
            mission_id: [1u8; 32],
            priority: 128,
            source_peer: [0xAAu8; 32],
            origin_gateway: [0xBBu8; 32],
        }
    }

    // === NetworkSender trait tests ===

    #[tokio::test]
    async fn bridge_send_success() {
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(MockAdapter::new(PlatformType::Telegram));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());

        assert!(bridge.is_healthy());
        assert_eq!(bridge.name(), "telegram");

        let result = bridge.send(b"hello world", &test_ctx()).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn bridge_send_failure() {
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(FailingMockAdapter);
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());

        let result = bridge.send(b"payload", &test_ctx()).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TransportError::AdapterFailure(msg) => {
                assert!(msg.contains("mock-fail"));
            }
            other => panic!("expected AdapterFailure, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn bridge_name_matches_platform_type() {
        let pairs = vec![
            (PlatformType::Discord, "discord"),
            (PlatformType::Matrix, "matrix"),
            (PlatformType::Nostr, "nostr"),
            (PlatformType::Signal, "signal"),
            (PlatformType::IRC, "irc"),
            (PlatformType::Slack, "slack"),
            (PlatformType::WhatsApp, "whatsapp"),
            (PlatformType::Webhook, "webhook"),
            (PlatformType::NativeP2P, "native-p2p"),
            (PlatformType::Bluetooth, "bluetooth"),
            (PlatformType::LoRa, "lora"),
            (PlatformType::WebRTC, "webrtc"),
            (PlatformType::Bluesky, "bluesky"),
            (PlatformType::Twitter, "twitter"),
            (PlatformType::Reddit, "reddit"),
            (PlatformType::WeChat, "wechat"),
            (PlatformType::DingTalk, "dingtalk"),
            (PlatformType::Lark, "lark"),
            (PlatformType::QQ, "qq"),
            (PlatformType::Quic, "quic"),
        ];

        for (pt, expected_name) in pairs {
            let adapter: Arc<dyn PlatformAdapter> = Arc::new(MockAdapter::new(pt));
            let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());
            assert_eq!(bridge.name(), expected_name, "wrong name for {pt:?}");
        }
    }

    // === SendContext tests ===

    #[test]
    fn send_context_construction() {
        let ctx = SendContext {
            mission_id: [42u8; 32],
            priority: 255,
            source_peer: [0x11u8; 32],
            origin_gateway: [0x22u8; 32],
        };
        assert_eq!(ctx.mission_id, [42u8; 32]);
        assert_eq!(ctx.priority, 255);
        assert_eq!(ctx.source_peer, [0x11u8; 32]);
        assert_eq!(ctx.origin_gateway, [0x22u8; 32]);
    }

    // === TransportError tests ===

    #[test]
    fn transport_error_display() {
        let e1 = TransportError::AdapterFailure("test".to_string());
        assert!(format!("{e1}").contains("test"));

        let e2 = TransportError::AllTransportsFailed;
        assert!(format!("{e2}").contains("all transports failed"));

        let e3 = TransportError::EnvelopeConstruction("bad payload".to_string());
        assert!(format!("{e3}").contains("bad payload"));

        let e4 = TransportError::Unhealthy;
        assert!(format!("{e4}").contains("unhealthy"));
    }

    // === Envelope construction tests ===

    #[tokio::test]
    async fn bridge_constructs_valid_envelope() {
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(MockAdapter::new(PlatformType::Webhook));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());

        let ctx = SendContext {
            mission_id: [0xABu8; 32],
            priority: 100,
            source_peer: [0xCCu8; 32],
            origin_gateway: [0xDDu8; 32],
        };

        let result = bridge.send(b"test payload", &ctx).await;
        assert!(result.is_ok());
    }

    // === Payload transport regression tests ===

    use std::sync::Mutex;

    /// CaptureAdapter records the payload received by send_message.
    struct CaptureAdapter {
        captured: Arc<Mutex<Vec<u8>>>,
    }

    impl CaptureAdapter {
        fn new(captured: Arc<Mutex<Vec<u8>>>) -> Self {
            Self { captured }
        }
    }

    #[async_trait]
    impl PlatformAdapter for CaptureAdapter {
        async fn send_message(
            &self,
            _domain: &BroadcastDomainId,
            _envelope: &DeterministicEnvelope,
            payload: &[u8],
        ) -> Result<DeliveryReceipt, PlatformAdapterError> {
            self.captured.lock().unwrap().extend_from_slice(payload);
            Ok(DeliveryReceipt {
                platform_message_id: "capture-001".to_string(),
                delivered_at: 1000,
            })
        }

        async fn receive_messages(
            &self,
            _: &BroadcastDomainId,
        ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
            Ok(vec![])
        }
        fn canonicalize(
            &self,
            _: &RawPlatformMessage,
        ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
            Ok(DeterministicEnvelope::default())
        }
        fn capabilities(&self) -> CapabilityReport {
            CapabilityReport {
                max_payload_bytes: 65536,
                supports_raw_binary: true,
                ..Default::default()
            }
        }
        fn domain_id(&self, _: &str) -> BroadcastDomainId {
            BroadcastDomainId::new(PlatformType::Webhook, "test")
        }
        fn platform_type(&self) -> PlatformType {
            PlatformType::Webhook
        }
    }

    #[tokio::test]
    async fn bridge_passes_exact_payload_to_adapter() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(CaptureAdapter::new(captured.clone()));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());
        let payload = b"hello world payload data";
        bridge.send(payload, &test_ctx()).await.unwrap();
        assert_eq!(*captured.lock().unwrap(), payload);
    }

    #[tokio::test]
    async fn bridge_empty_payload_passes_through() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(CaptureAdapter::new(captured.clone()));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());
        bridge.send(b"", &test_ctx()).await.unwrap();
        assert!(captured.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn bridge_large_payload_not_truncated() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(CaptureAdapter::new(captured.clone()));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());
        let large = vec![0xABu8; 1024 * 1024]; // 1MB
        bridge.send(&large, &test_ctx()).await.unwrap();
        assert_eq!(captured.lock().unwrap().len(), 1024 * 1024);
        assert_eq!(*captured.lock().unwrap(), large);
    }

    #[tokio::test]
    async fn bridge_sequential_sends_independent_payloads() {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(CaptureAdapter::new(captured.clone()));
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());
        bridge.send(b"first", &test_ctx()).await.unwrap();
        bridge.send(b"second", &test_ctx()).await.unwrap();
        assert_eq!(*captured.lock().unwrap(), b"firstsecond");
    }

    // === Integration: NetworkSender as trait object ===

    #[tokio::test]
    async fn bridge_as_trait_object() {
        let adapter: Arc<dyn PlatformAdapter> = Arc::new(MockAdapter::new(PlatformType::Telegram));
        let bridge: Arc<dyn NetworkSender> = Arc::new(PlatformAdapterBridge::new(
            adapter,
            test_domain(),
            test_signer(),
        ));

        assert!(bridge.is_healthy());
        assert_eq!(bridge.name(), "telegram");
        assert!(bridge.send(b"data", &test_ctx()).await.is_ok());
    }

    /// An adapter that records the envelope it was handed, so a test can
    /// inspect the frame rather than only the send's result.
    struct EnvelopeCaptureAdapter {
        seen: Arc<Mutex<Vec<DeterministicEnvelope>>>,
    }

    #[async_trait]
    impl PlatformAdapter for EnvelopeCaptureAdapter {
        async fn send_message(
            &self,
            _domain: &BroadcastDomainId,
            envelope: &DeterministicEnvelope,
            _payload: &[u8],
        ) -> Result<DeliveryReceipt, PlatformAdapterError> {
            self.seen.lock().unwrap().push(envelope.clone());
            Ok(DeliveryReceipt {
                platform_message_id: "capture-env".to_string(),
                delivered_at: 1000,
            })
        }

        async fn receive_messages(
            &self,
            _: &BroadcastDomainId,
        ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
            Ok(vec![])
        }

        fn canonicalize(
            &self,
            _: &RawPlatformMessage,
        ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
            Ok(DeterministicEnvelope::default())
        }

        fn capabilities(&self) -> CapabilityReport {
            CapabilityReport {
                max_payload_bytes: 65536,
                supports_raw_binary: true,
                ..Default::default()
            }
        }

        fn domain_id(&self, _: &str) -> BroadcastDomainId {
            BroadcastDomainId::new(PlatformType::Webhook, "test")
        }

        fn platform_type(&self) -> PlatformType {
            PlatformType::Webhook
        }
    }

    /// A1a — the bridge signs, and the frame verifies through the **exact**
    /// call a verifying adapter makes. Before this change the bridge wrote
    /// `signature: [0u8; 64]`, which every verifying adapter refuses.
    #[tokio::test]
    async fn the_bridge_signs_and_the_envelope_verifies() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> =
            Arc::new(EnvelopeCaptureAdapter { seen: seen.clone() });
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());

        bridge.send(b"payload", &test_ctx()).await.unwrap();

        let seen = seen.lock().unwrap();
        let env = &seen[0];
        env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)
            .expect("the bridge's frame must verify the way an adapter checks it");
        assert_eq!(
            env.envelope_id,
            env.derive_envelope_id(),
            "the id must be derived, not claimed"
        );
        assert_ne!(env.signature, [0u8; 64], "the frame must not be unsigned");
    }

    /// A1a — `source_peer` is the **verification key**, so the caller's claim
    /// cannot stand. The override is bound into the envelope id, which covers
    /// `source_peer`.
    #[tokio::test]
    async fn the_bridge_overrides_source_peer_with_its_own_key() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> =
            Arc::new(EnvelopeCaptureAdapter { seen: seen.clone() });
        let bridge = PlatformAdapterBridge::new(adapter, test_domain(), test_signer());

        let ctx = test_ctx();
        assert_eq!(ctx.source_peer, [0xAAu8; 32]);
        bridge.send(b"payload", &ctx).await.unwrap();

        let seen = seen.lock().unwrap();
        let env = &seen[0];
        assert_eq!(
            env.source_peer,
            crate::signer::testing::TestSigner::public_key([0x5Au8; 32]),
            "source_peer is the key the adapter verifies against"
        );
        let mut with_caller_key = env.clone();
        with_caller_key.source_peer = ctx.source_peer;
        assert_ne!(
            env.envelope_id,
            with_caller_key.derive_envelope_id(),
            "the override must be bound into the id, not labelled beside it"
        );
    }

    /// A1a — a signer that refuses stops the send. The bridge must not degrade
    /// to an unsigned frame, which the two non-verifying adapters would admit.
    #[tokio::test]
    async fn a_refusing_signer_fails_closed_and_sends_nothing() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let adapter: Arc<dyn PlatformAdapter> =
            Arc::new(EnvelopeCaptureAdapter { seen: seen.clone() });
        let bridge = PlatformAdapterBridge::new(
            adapter,
            test_domain(),
            Arc::new(crate::signer::testing::RefusingSigner),
        );

        let err = bridge
            .send(b"payload", &test_ctx())
            .await
            .expect_err("an unsigned frame must never reach the adapter");
        assert!(
            matches!(err, TransportError::EnvelopeConstruction(_)),
            "expected EnvelopeConstruction, got {err:?}"
        );
        assert!(
            seen.lock().unwrap().is_empty(),
            "the adapter must not have been called at all"
        );
    }
}
