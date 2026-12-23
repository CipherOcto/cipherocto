//! L4: Bridge integration tests — DRS/DOM/ORR through the full transport chain.
//!
//! Exercises: bridge → NodeTransport → RecordingSender → verify payload bytes.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use parking_lot::Mutex as PMutex;

use octo_network::dom::OverlayIntent;
use octo_network::dot::gateway::{GatewayClass, GatewayIdentity};
use octo_network::drs::route::{
    compute_transport_vector_root, DeterministicRoute, ReplayGuard, RouteHop,
    TransportVector as DrsTransportVector, DEFAULT_REPLAY_WINDOW,
};
use octo_network::drs::trust::{compute_trust_root, TrustEntry, TrustState};
use octo_network::drs::{
    admit_route, AdmissionInput, AdmittedRoute, RelayMetadata, RevocationRegistry, RouteDomain,
};
use octo_network::gdp::identity::GdpGatewayIdentity;
use octo_network::gdp::overlay_endpoint::OverlayEndpoint;
use octo_network::gdp::types::GatewayCapability;
use octo_network::orr::onion::PeeledLayer;
use octo_network::orr::types::{OuterHeader, TransportVector, OUTER_HEADER_LEN, PROTOCOL_VERSION};
use octo_network::sync::TransportBroadcaster;
use octo_transport::broadcaster::NodeTransportBroadcaster;
use octo_transport::discovery::TransportDiscovery;
use octo_transport::dom_bridge::DomTransportBridge;
use octo_transport::drs_bridge::DrsTransportBridge;
use octo_transport::node_transport::NodeTransport;
use octo_transport::orr_bridge::OrrTransportBridge;
use octo_transport::sender::{NetworkSender, SendContext, TransportError};

// ─── Shared test infrastructure ─────────────────────────────────────

struct RecordingSender {
    name: String,
    payloads: PMutex<Vec<Vec<u8>>>,
    peers: PMutex<Vec<[u8; 32]>>,
}

impl RecordingSender {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            payloads: PMutex::new(Vec::new()),
            peers: PMutex::new(Vec::new()),
        }
    }

    fn last_payload(&self) -> Option<Vec<u8>> {
        self.payloads.lock().last().cloned()
    }

    fn payload_count(&self) -> usize {
        self.payloads.lock().len()
    }

    /// The source peer of the last send.
    fn last_source_peer(&self) -> Option<[u8; 32]> {
        self.peers.lock().last().copied()
    }
}

#[async_trait]
impl NetworkSender for RecordingSender {
    async fn send(&self, payload: &[u8], ctx: &SendContext) -> Result<(), TransportError> {
        self.payloads.lock().push(payload.to_vec());
        self.peers.lock().push(ctx.source_peer);
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn is_healthy(&self) -> bool {
        true
    }
}

fn make_identity() -> GdpGatewayIdentity {
    GdpGatewayIdentity::new(GatewayIdentity::new(
        [0x42u8; 32],
        1,
        GatewayClass::Edge,
        100,
    ))
}

fn make_discovery() -> Arc<Mutex<TransportDiscovery>> {
    let discovery = Arc::new(Mutex::new(TransportDiscovery::new(
        make_identity(),
        [0xABu8; 32],
        100,
    )));
    // The ORR bridge forwards to a next hop the discovery cache knows and
    // that advertises the transport the layer's transport vector names.
    {
        let disc = discovery.lock().unwrap();
        disc.cache_insert(
            octo_network::gdp::cache::GatewayCacheEntry {
                advertisement_hash: [0x55; 32],
                first_seen: 1000,
                last_seen: 1000,
                trust_score: 500,
                identity: GatewayIdentity {
                    gateway_id: [0x05; 32],
                    public_key: [0x05; 32],
                    network_id: 1,
                    gateway_class: GatewayClass::Edge,
                    creation_epoch: 1000,
                    supported_platforms: 0,
                    capabilities: 0,
                },
                capabilities: vec![GatewayCapability::Relay],
                endpoints: vec![OverlayEndpoint {
                    transport_type: 0x0015,
                    endpoint_hash: [0u8; 32],
                    priority: 100,
                    bandwidth_class: 0,
                    flags: 0,
                }],
            },
            1000,
        );
        // A second gateway, so a test can name a next hop other than the
        // default one.
        disc.cache_insert(
            octo_network::gdp::cache::GatewayCacheEntry {
                advertisement_hash: [0x66; 32],
                first_seen: 1000,
                last_seen: 1000,
                trust_score: 500,
                identity: GatewayIdentity {
                    gateway_id: [0xAA; 32],
                    public_key: [0xAA; 32],
                    network_id: 1,
                    gateway_class: GatewayClass::Edge,
                    creation_epoch: 1000,
                    supported_platforms: 0,
                    capabilities: 0,
                },
                capabilities: vec![GatewayCapability::Relay],
                endpoints: vec![OverlayEndpoint {
                    transport_type: 0x0015,
                    endpoint_hash: [0u8; 32],
                    priority: 100,
                    bandwidth_class: 0,
                    flags: 0,
                }],
            },
            1000,
        );
    }
    discovery
}

fn make_senders() -> (Vec<Arc<dyn NetworkSender>>, Vec<Arc<RecordingSender>>) {
    let r1 = Arc::new(RecordingSender::new("webhook"));
    let r2 = Arc::new(RecordingSender::new("quic"));
    let senders: Vec<Arc<dyn NetworkSender>> = vec![r1.clone(), r2.clone()];
    (senders, vec![r1, r2])
}

fn make_ctx(mission: u8) -> SendContext {
    SendContext {
        mission_id: [mission; 32],
        priority: 0,
        source_peer: [0x01; 32],
        origin_gateway: [0x02; 32],
    }
}

fn make_admitted_route() -> AdmittedRoute {
    use ed25519_dalek::{Signer, SigningKey};

    let signing_key = SigningKey::from_bytes(&[7u8; 32]);
    let public_key = signing_key.verifying_key().to_bytes();
    let source = GatewayIdentity::derive_gateway_id(&public_key, 1, 0);
    let domain = RouteDomain::global(1);
    let hops = vec![RouteHop {
        hop_index: 0,
        gateway_id: [0x02; 32],
        transport: DrsTransportVector {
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
    let trust = TrustState::from_entries_with_root(entries, 100, &root).unwrap();
    let revocations = RevocationRegistry::new();
    let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
    let metadata: [RelayMetadata; 0] = [];
    let input = AdmissionInput {
        receiving_domain: &domain,
        current_epoch: 100,
        algorithm: &algorithm,
        public_key: &public_key,
        signing_identity_creation_epoch: 0,
        trust_state: &trust,
        revocations: &revocations,
        mission_policy: None,
        relay_metadata: &metadata,
    };
    let mut replay = ReplayGuard::new(DEFAULT_REPLAY_WINDOW);
    admit_route(&route, &input, &mut replay).unwrap()
}

fn make_intent() -> OverlayIntent {
    OverlayIntent {
        intent_id: [0x01; 32],
        intent_type: 0x0001,
        mission_id: [0xAB; 32],
        sender_id: [0x02; 32],
        sequence: 1,
        logical_timestamp: 1000,
        expiration: 2000,
        payload_root: [0x03; 32],
        economic_weight: 5000,
        execution_class: 0x0002,
        signature: [0x04; 64],
    }
}

fn make_peeled() -> PeeledLayer {
    PeeledLayer {
        header: OuterHeader {
            route_id: [0u8; 32],
            message_id: [0u8; 32],
            layered_route_root: [0u8; 32],
            protocol_version: PROTOCOL_VERSION,
            hop_count: 3,
            dest_ephemeral_public: [0u8; 32],
            route_nonce: [0u8; 32],
            freshness_witness: 0,
        },
        record: octo_network::orr::types::HopRecord {
            hop_index: 0,
            relay_gateway: [0u8; 32],
            transport_vector_root: [0u8; 32],
            ephemeral_public_key: [0u8; 32],
            inclusion_path: [[0u8; 32]; 3],
            encrypted_next_hop: [0u8; 128],
            hop_mac: [0u8; 32],
        },
        next_gateway: [0x05; 32],
        transport: TransportVector {
            transport_type: 0x0015,
            domain_id: [0u8; 32],
            priority: 100,
            bandwidth_class: 0,
            censorship_score: 0,
        },
        plaintext: b"encrypted-hop-data".to_vec(),
        is_exit: false,
    }
}

// ─── DRS Bridge Tests ───────────────────────────────────────────────

#[tokio::test]
async fn drs_resolve_and_send_delivers_to_recording_sender() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let bridge = DrsTransportBridge::new(transport, make_discovery());

    let route = make_admitted_route();
    let ctx = make_ctx(0xAA);
    let payload = b"drs-route-payload";

    bridge
        .resolve_and_send(&route, payload, &ctx)
        .await
        .unwrap();

    // send_best picks first healthy sender — verify it received the exact payload
    let received = records[0].last_payload().unwrap();
    assert_eq!(received, payload);
}

#[tokio::test]
async fn drs_broadcast_reaches_all_senders() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let bridge = DrsTransportBridge::new(transport, make_discovery());

    let ctx = make_ctx(0xBB);
    let count = bridge.broadcast(b"drs-broadcast", &ctx).await;

    assert_eq!(count, 2);
    assert_eq!(records[0].last_payload().unwrap(), b"drs-broadcast");
    assert_eq!(records[1].last_payload().unwrap(), b"drs-broadcast");
}

#[test]
fn drs_transport_available_queries_discovery() {
    let (senders, _) = make_senders();
    let discovery = make_discovery();
    let bridge = DrsTransportBridge::new(Arc::new(NodeTransport::new(senders)), discovery.clone());

    // Empty discovery — no peers known
    assert!(!bridge.transport_available(0x0009));

    // Register a peer that supports webhook transport
    {
        let disc = discovery.lock().unwrap();
        let entry = octo_network::gdp::cache::GatewayCacheEntry {
            advertisement_hash: [0x55; 32],
            first_seen: 1000,
            last_seen: 1000,
            trust_score: 500,
            identity: GatewayIdentity {
                gateway_id: [0x77; 32],
                public_key: [0x77; 32],
                network_id: 1,
                gateway_class: GatewayClass::Edge,
                creation_epoch: 1000,
                supported_platforms: 0,
                capabilities: 0,
            },
            capabilities: vec![GatewayCapability::Relay],
            endpoints: vec![OverlayEndpoint {
                transport_type: 0x0009,
                endpoint_hash: [0u8; 32],
                priority: 100,
                bandwidth_class: 0,
                flags: 0,
            }],
        };
        disc.cache_insert(entry, 1000);
    }

    assert!(bridge.transport_available(0x0009));
    assert!(!bridge.transport_available(0x000B));
}

#[tokio::test]
async fn drs_failover_skips_unhealthy_sender() {
    struct UnhealthySender;

    #[async_trait]
    impl NetworkSender for UnhealthySender {
        async fn send(&self, _: &[u8], _: &SendContext) -> Result<(), TransportError> {
            Err(TransportError::Unhealthy)
        }
        fn name(&self) -> &str {
            "unhealthy"
        }
        fn is_healthy(&self) -> bool {
            false
        }
    }

    let healthy = Arc::new(RecordingSender::new("backup"));
    let transport = Arc::new(NodeTransport::new(vec![
        Arc::new(UnhealthySender) as Arc<dyn NetworkSender>,
        healthy.clone() as Arc<dyn NetworkSender>,
    ]));
    let bridge = DrsTransportBridge::new(transport, make_discovery());
    let ctx = make_ctx(0xCC);

    let result = bridge
        .resolve_and_send(&make_admitted_route(), b"failover-data", &ctx)
        .await;
    assert!(result.is_ok());
    assert_eq!(healthy.last_payload().unwrap(), b"failover-data");
}

// ─── DOM Bridge Tests ───────────────────────────────────────────────

#[tokio::test]
async fn dom_broadcast_intent_delivers_to_recording_sender() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let broadcaster = Arc::new(NodeTransportBroadcaster::new(transport));
    let bridge = DomTransportBridge::new(broadcaster);

    let intent = make_intent();
    let mission_id = [0xAB; 32];

    bridge.broadcast_intent(&intent, &mission_id).await.unwrap();

    // Verify payload arrives at recording senders via broadcast
    let received0 = records[0].last_payload().unwrap();
    let received1 = records[1].last_payload().unwrap();

    // Both senders should get the same payload
    assert_eq!(received0, received1);

    // Payload starts with the DGP object type header 0x0009
    let object_type = u16::from_le_bytes([received0[0], received0[1]]);
    assert_eq!(object_type, 0x0009);
}

#[tokio::test]
async fn dom_intent_object_bytes_matches_signing_bytes() {
    let intent = make_intent();
    let bytes = DomTransportBridge::intent_object_bytes(&intent);
    let signing = intent.to_signing_bytes();

    // Object bytes = 2-byte header + signing bytes
    assert_eq!(bytes.len(), 2 + signing.len());
    assert_eq!(&bytes[2..], &signing);
}

#[tokio::test]
async fn dom_broadcast_propagation_failure() {
    struct FailBroadcaster;

    #[async_trait]
    impl TransportBroadcaster for FailBroadcaster {
        async fn broadcast(&self, _: &[u8], _: &[u8; 32]) -> Result<(), std::io::Error> {
            Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                "mock",
            ))
        }
    }

    let bridge = DomTransportBridge::new(Arc::new(FailBroadcaster));
    let result = bridge.broadcast_intent(&make_intent(), &[0xAB; 32]).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn dom_multiple_intents_sequential_broadcast() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let broadcaster = Arc::new(NodeTransportBroadcaster::new(transport));
    let bridge = DomTransportBridge::new(broadcaster);

    let mission_id = [0xCD; 32];

    for seq in 1..=5u64 {
        let mut intent = make_intent();
        intent.sequence = seq;
        intent.logical_timestamp = 1000 + seq;
        bridge.broadcast_intent(&intent, &mission_id).await.unwrap();
    }

    // Each sender should have 5 payloads
    assert_eq!(records[0].payload_count(), 5);
    assert_eq!(records[1].payload_count(), 5);

    // Each payload should start with 0x0009
    for record in &records {
        for payload in record.payloads.lock().iter() {
            let ot = u16::from_le_bytes([payload[0], payload[1]]);
            assert_eq!(ot, 0x0009);
        }
    }
}

// ─── ORR Bridge Tests ───────────────────────────────────────────────

#[tokio::test]
async fn orr_forward_hop_delivers_inner_payload() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let bridge = OrrTransportBridge::new(transport, make_discovery());

    let peeled = make_peeled();
    let mission_id = [0xDE; 32];

    bridge.forward_hop(&peeled, &mission_id).await.unwrap();

    // The forwarded bytes are the outer header followed by the inner layer
    // (RFC-0858 §3.2 step 16).
    let received = records[0].last_payload().unwrap();
    assert_eq!(
        received.len(),
        OUTER_HEADER_LEN + b"encrypted-hop-data".len()
    );
    assert_eq!(&received[..OUTER_HEADER_LEN], &peeled.header.to_bytes());
    assert_eq!(&received[OUTER_HEADER_LEN..], b"encrypted-hop-data");
}

#[tokio::test]
async fn orr_forward_hop_sets_next_gateway_as_source() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let bridge = OrrTransportBridge::new(transport, make_discovery());

    let mut peeled = make_peeled();
    // A next hop other than the default one, and one the discovery knows.
    peeled.next_gateway = [0xAA; 32];
    let mission_id = [0xBF; 32];

    let result = bridge.forward_hop(&peeled, &mission_id).await;
    assert!(result.is_ok());
    // The next hop is the send's source peer.
    assert_eq!(records[0].last_source_peer(), Some([0xAA; 32]));
}

#[tokio::test]
async fn orr_forward_hop_empty_payload() {
    let (senders, records) = make_senders();
    let transport = Arc::new(NodeTransport::new(senders));
    let bridge = OrrTransportBridge::new(transport, make_discovery());

    let mut peeled = make_peeled();
    peeled.plaintext = vec![];

    bridge.forward_hop(&peeled, &[0xCE; 32]).await.unwrap();

    // An empty inner layer still gets sent, behind the outer header.
    assert_eq!(records[0].payload_count(), 1);
    let received = records[0].last_payload().unwrap();
    assert_eq!(received.len(), OUTER_HEADER_LEN);
    assert_eq!(&received[..], &peeled.header.to_bytes());
}

#[tokio::test]
async fn orr_transport_supported_queries_discovery() {
    let (senders, _) = make_senders();
    let discovery = make_discovery();
    let bridge = OrrTransportBridge::new(Arc::new(NodeTransport::new(senders)), discovery.clone());

    assert!(!bridge.transport_supported(0x0009));

    // Register peer with WebRTC transport
    {
        let disc = discovery.lock().unwrap();
        let entry = octo_network::gdp::cache::GatewayCacheEntry {
            advertisement_hash: [0x88; 32],
            first_seen: 500,
            last_seen: 500,
            trust_score: 800,
            identity: GatewayIdentity {
                gateway_id: [0x99; 32],
                public_key: [0x99; 32],
                network_id: 1,
                gateway_class: GatewayClass::Edge,
                creation_epoch: 500,
                supported_platforms: 0,
                capabilities: 0,
            },
            capabilities: vec![GatewayCapability::Relay],
            endpoints: vec![OverlayEndpoint {
                transport_type: 0x000D, // WebRTC
                endpoint_hash: [0u8; 32],
                priority: 200,
                bandwidth_class: 0,
                flags: 0,
            }],
        };
        disc.cache_insert(entry, 500);
    }

    assert!(bridge.transport_supported(0x000D));
    assert!(!bridge.transport_supported(0x000B));
}

#[tokio::test]
async fn orr_forward_hop_all_senders_unhealthy() {
    struct UnhealthySender;

    #[async_trait]
    impl NetworkSender for UnhealthySender {
        async fn send(&self, _: &[u8], _: &SendContext) -> Result<(), TransportError> {
            Err(TransportError::Unhealthy)
        }
        fn name(&self) -> &str {
            "dead"
        }
        fn is_healthy(&self) -> bool {
            false
        }
    }

    let transport = Arc::new(NodeTransport::new(vec![
        Arc::new(UnhealthySender) as Arc<dyn NetworkSender>
    ]));
    let bridge = OrrTransportBridge::new(transport, make_discovery());

    let result = bridge.forward_hop(&make_peeled(), &[0xFF; 32]).await;
    assert!(result.is_err());
}
