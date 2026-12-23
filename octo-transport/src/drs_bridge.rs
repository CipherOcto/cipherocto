//! DRS Transport Bridge — connects Deterministic Route Selection (RFC-0856) to the transport stack.
//!
//! Admits a `DeterministicRoute` through the RFC-0856 admission pipeline, then
//! dispatches through `NodeTransport`; `TransportDiscovery` answers transport
//! availability queries.

use std::sync::{Arc, Mutex};

use octo_network::drs::{
    admit_route, apply_revocation, AdmissionInput, AdmittedRoute, AlgorithmId, DeterministicRoute,
    DrsError, ReplayGuard, RevocationRegistry, RouteDomain, RouteRevocation, TrustEntry, TrustRoot,
    TrustState,
};

use crate::discovery::TransportDiscovery;
use crate::node_transport::NodeTransport;
use crate::sender::{SendContext, TransportError};

/// Bridges DRS route selection to `NodeTransport` dispatch.
///
/// A `DeterministicRoute` is admitted before it may reach dispatch; the bridge
/// sends an `AdmittedRoute` via the best available `NetworkSender`.
pub struct DrsTransportBridge {
    transport: Arc<NodeTransport>,
    discovery: Arc<Mutex<TransportDiscovery>>,
}

impl DrsTransportBridge {
    /// Create a new DRS transport bridge.
    pub fn new(transport: Arc<NodeTransport>, discovery: Arc<Mutex<TransportDiscovery>>) -> Self {
        Self {
            transport,
            discovery,
        }
    }

    /// Build an epoch trust state from network entries and verify it against
    /// the consensus-carried `TrustRoot` (RFC-0856 §9.2).
    pub fn verify_trust_state(
        entries: Vec<TrustEntry>,
        epoch: u64,
        expected_root: &TrustRoot,
    ) -> Result<TrustState, DrsError> {
        TrustState::from_entries_with_root(entries, epoch, expected_root)
    }

    /// Process a revocation receipt through the RFC-0856 §14.3 gating order
    /// (signature, signer binding, receiving domain, then registry merge).
    pub fn apply_revocation_receipt(
        revocation: &RouteRevocation,
        receiving_domain: &RouteDomain,
        algorithm: &AlgorithmId,
        public_key: &[u8],
        identity_creation_epoch: u64,
        registry: &mut RevocationRegistry,
    ) -> Result<bool, DrsError> {
        apply_revocation(
            revocation,
            receiving_domain,
            algorithm,
            public_key,
            identity_creation_epoch,
            registry,
        )
    }

    /// Admit a wire-delivered route through the RFC-0856 §8.3 pipeline and send it.
    ///
    /// This is the non-test admission caller: the route is admitted before any
    /// `AdmittedRoute` exists, and a refusal never reaches `NodeTransport`.
    pub async fn admit_and_send(
        &self,
        route: &DeterministicRoute,
        input: &AdmissionInput<'_>,
        replay: &mut ReplayGuard,
        payload: &[u8],
        ctx: &SendContext,
    ) -> Result<(), TransportError> {
        let admitted = admit_route(route, input, replay).map_err(|error| {
            TransportError::GovernanceViolation(format!("DRS admission refused: {error}"))
        })?;
        self.resolve_and_send(&admitted, payload, ctx).await
    }

    /// Send a payload for a route that has passed the DRS admission pipeline.
    ///
    /// The route arrives as an [`AdmittedRoute`] so dispatch cannot accept a
    /// wire-delivered route that skipped RFC-0856 §8.3 admission. The route's
    /// `transport_vector_root` is a Merkle root and is not used for peer
    /// selection here; dispatch goes through `NodeTransport::send_best()`.
    pub async fn resolve_and_send(
        &self,
        admitted: &AdmittedRoute,
        payload: &[u8],
        ctx: &SendContext,
    ) -> Result<(), TransportError> {
        let _route = admitted.route();
        self.transport.send_best(payload, ctx).await
    }

    /// Broadcast a payload through all healthy transports, ignoring route specifics.
    ///
    /// Use when route-specific resolution is not needed (e.g., broadcast announcements).
    pub async fn broadcast(&self, payload: &[u8], ctx: &SendContext) -> usize {
        self.transport.broadcast(payload, ctx).await
    }

    /// Check if a specific transport type is available among discovered peers.
    pub fn transport_available(&self, transport_type: u16) -> bool {
        let disc = self.discovery.lock().unwrap();
        !disc.peers_with_transport(transport_type).is_empty()
    }

    /// Find all peers that support a given transport type.
    pub fn peers_with_transport(&self, transport_type: u16) -> Vec<[u8; 32]> {
        let disc = self.discovery.lock().unwrap();
        disc.peers_with_transport(transport_type)
    }

    /// Get the transport layer reference.
    pub fn transport(&self) -> &Arc<NodeTransport> {
        &self.transport
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sender::NetworkSender;
    use async_trait::async_trait;
    use octo_network::dot::gateway::{GatewayClass, GatewayIdentity};
    use octo_network::drs::route::{
        compute_transport_vector_root, RouteHop, TransportVector, DEFAULT_REPLAY_WINDOW,
    };
    use octo_network::drs::trust::{compute_trust_root, TrustEntry};
    use octo_network::drs::RelayMetadata;
    use octo_network::gdp::identity::GdpGatewayIdentity;

    struct MockSender {
        name: String,
        healthy: bool,
    }

    #[async_trait]
    impl NetworkSender for MockSender {
        async fn send(&self, _payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            Ok(())
        }
        fn name(&self) -> &str {
            &self.name
        }
        fn is_healthy(&self) -> bool {
            self.healthy
        }
    }

    fn make_discovery() -> Arc<Mutex<TransportDiscovery>> {
        let identity = GdpGatewayIdentity::new(GatewayIdentity::new(
            [0x42u8; 32],
            1,
            GatewayClass::Edge,
            100,
        ));
        Arc::new(Mutex::new(TransportDiscovery::new(
            identity,
            [0xABu8; 32],
            100,
        )))
    }

    fn make_bridge() -> DrsTransportBridge {
        let transport = Arc::new(NodeTransport::new(vec![Arc::new(MockSender {
            name: "webhook".into(),
            healthy: true,
        })
            as Arc<dyn NetworkSender>]));
        DrsTransportBridge::new(transport, make_discovery())
    }

    struct AdmitFixture {
        route: DeterministicRoute,
        domain: RouteDomain,
        trust: TrustState,
        revocations: RevocationRegistry,
        algorithm: AlgorithmId,
        public_key: [u8; 32],
        metadata: [RelayMetadata; 0],
    }

    impl AdmitFixture {
        fn input(&self) -> AdmissionInput<'_> {
            AdmissionInput {
                receiving_domain: &self.domain,
                current_epoch: 100,
                algorithm: &self.algorithm,
                public_key: &self.public_key,
                signing_identity_creation_epoch: 0,
                trust_state: &self.trust,
                revocations: &self.revocations,
                mission_policy: None,
                relay_metadata: &self.metadata,
            }
        }
    }

    fn fixture() -> AdmitFixture {
        use ed25519_dalek::{Signer, SigningKey};

        let signing_key = SigningKey::from_bytes(&[7u8; 32]);
        let public_key = signing_key.verifying_key().to_bytes();
        let source = GatewayIdentity::derive_gateway_id(&public_key, 1, 0);
        let domain = RouteDomain::global(1);
        let hops = vec![RouteHop {
            hop_index: 0,
            gateway_id: [0x02; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 900_000,
                censorship_score: 800_000,
                cost_class: 100,
            },
        }];
        let mut route = DeterministicRoute {
            route_id: [0u8; 32],
            domain,
            source_gateway: source,
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 500_000,
            trust_epoch: 100,
            bandwidth_class: 100,
            latency_class: 50,
            censorship_resistance_class: 200,
            route_cost: 1000,
            route_epoch: 100,
            valid_until_epoch: 0,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: Vec::new(),
        };
        route.transport_vector_root = compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        route.signature = signing_key
            .sign(&route.to_signing_bytes())
            .to_bytes()
            .to_vec();

        let entries = vec![TrustEntry {
            gateway_id: source,
            composite: 4_750_000,
        }];
        let root = compute_trust_root(&entries, 100).unwrap();
        let trust = DrsTransportBridge::verify_trust_state(entries, 100, &root).unwrap();
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        AdmitFixture {
            route,
            domain,
            trust,
            revocations: RevocationRegistry::new(),
            algorithm,
            public_key,
            metadata: [],
        }
    }

    #[tokio::test]
    async fn resolve_and_send_succeeds() {
        let bridge = make_bridge();
        let f = fixture();
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        let ctx = SendContext {
            mission_id: [0xAB; 32],
            priority: 0,
            source_peer: [0x01; 32],
            origin_gateway: [0x02; 32],
        };
        let result = bridge
            .admit_and_send(&f.route, &f.input(), &mut replay, b"payload", &ctx)
            .await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn admit_and_send_refuses_unadmitted_route_without_dispatch() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CountingSender(Arc<AtomicUsize>);

        #[async_trait]
        impl NetworkSender for CountingSender {
            async fn send(
                &self,
                _payload: &[u8],
                _ctx: &SendContext,
            ) -> Result<(), TransportError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            fn name(&self) -> &str {
                "counting"
            }
            fn is_healthy(&self) -> bool {
                true
            }
        }

        let sends = Arc::new(AtomicUsize::new(0));
        let transport = Arc::new(NodeTransport::new(vec![
            Arc::new(CountingSender(sends.clone())) as Arc<dyn NetworkSender>,
        ]));
        let bridge = DrsTransportBridge::new(transport, make_discovery());
        let f = fixture();
        let mut bad = f.route.clone();
        bad.trust_score = 999_999;
        bad.route_id = bad.compute_route_id();
        let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
        let ctx = SendContext {
            mission_id: [0xAB; 32],
            priority: 0,
            source_peer: [0x01; 32],
            origin_gateway: [0x02; 32],
        };
        let result = bridge
            .admit_and_send(&bad, &f.input(), &mut replay, b"payload", &ctx)
            .await;
        assert!(matches!(
            result,
            Err(TransportError::GovernanceViolation(ref msg)) if msg.contains("DRS admission refused")
        ));
        assert_eq!(sends.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn verify_trust_state_rejects_a_mismatched_root() {
        let f = fixture();
        let entries = vec![TrustEntry {
            gateway_id: f.route.source_gateway,
            composite: 4_750_000,
        }];
        let mut wrong = compute_trust_root(&entries, 100).unwrap();
        wrong.entry_count = 99;
        assert!(matches!(
            DrsTransportBridge::verify_trust_state(entries, 100, &wrong),
            Err(DrsError::TrustRootEntryCountMismatch { .. })
        ));
    }

    #[test]
    fn apply_revocation_receipt_gates_signature_and_domain() {
        use ed25519_dalek::{Signer, SigningKey};

        let f = fixture();
        let signing_key = SigningKey::from_bytes(&[7u8; 32]);
        let mut revocation = RouteRevocation {
            version: 1,
            gateway_id: f.route.source_gateway,
            domain: f.domain,
            route_ids: vec![[0x11; 32]],
            revocation_epoch: 100,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: Vec::new(),
        };
        revocation.signature = signing_key
            .sign(&revocation.to_signing_bytes())
            .to_bytes()
            .to_vec();
        let mut registry = RevocationRegistry::new();
        assert!(DrsTransportBridge::apply_revocation_receipt(
            &revocation,
            &f.domain,
            &f.algorithm,
            &f.public_key,
            0,
            &mut registry,
        )
        .unwrap());
        let mut forged = revocation.clone();
        forged.signature[0] ^= 1;
        assert!(matches!(
            DrsTransportBridge::apply_revocation_receipt(
                &forged,
                &f.domain,
                &f.algorithm,
                &f.public_key,
                0,
                &mut registry,
            ),
            Err(DrsError::SignatureVerificationFailed)
        ));
        let other = RouteDomain::global(2);
        assert!(matches!(
            DrsTransportBridge::apply_revocation_receipt(
                &revocation,
                &other,
                &f.algorithm,
                &f.public_key,
                0,
                &mut registry,
            ),
            Err(DrsError::DomainMismatch { .. })
        ));
    }

    #[tokio::test]
    async fn broadcast_returns_sender_count() {
        let bridge = make_bridge();
        let ctx = SendContext {
            mission_id: [0xAB; 32],
            priority: 0,
            source_peer: [0x01; 32],
            origin_gateway: [0x02; 32],
        };
        let count = bridge.broadcast(b"data", &ctx).await;
        assert_eq!(count, 1);
    }

    #[test]
    fn transport_available_returns_false_for_empty_discovery() {
        let bridge = make_bridge();
        assert!(!bridge.transport_available(0x0009));
    }

    #[test]
    fn peers_with_transport_empty_for_unknown() {
        let bridge = make_bridge();
        let peers = bridge.peers_with_transport(0x0009);
        assert!(peers.is_empty());
    }
}
