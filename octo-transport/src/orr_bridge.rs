//! ORR Transport Bridge — connects Onion Relay Routing (RFC-0858) to the transport stack.
//!
//! Forwards peeled onion hops through the transport layer.
//!
//! **What the bridge is responsible for.** RFC-0858 §3.2 gives a relay a
//! fixed procedure, and the bridge carries out the forwarding half of it:
//! it rebuilds the outgoing wire form, checks that the envelope fits the
//! carrier it is bound for, and hands the bytes to a transport that the
//! layer's transport vector names. The bridge does **not** re-derive any
//! key material, and it does not decide whether the layer is legitimate —
//! that is `octo_network::orr::onion::peel`'s job, and it has already run
//! by the time a `PeeledLayer` reaches the bridge.

use std::sync::{Arc, Mutex};

use octo_network::dot::domain::PlatformType;
use octo_network::orr::onion::PeeledLayer;
use octo_network::orr::route;
use octo_network::orr::types;

use crate::discovery::TransportDiscovery;
use crate::node_transport::NodeTransport;
use crate::sender::{SendContext, TransportError};

/// Bridges ORR hop forwarding to `NodeTransport` dispatch.
///
/// Given a `PeeledLayer` (the result of onion peeling at a relay), the bridge
/// rebuilds the outgoing wire form, checks the envelope against the carrier's
/// ceiling and the protocol's own bound, and dispatches it over the
/// transport the layer's transport vector names.
pub struct OrrTransportBridge {
    transport: Arc<NodeTransport>,
    discovery: Arc<Mutex<TransportDiscovery>>,
}

impl OrrTransportBridge {
    /// Create a new ORR transport bridge.
    pub fn new(transport: Arc<NodeTransport>, discovery: Arc<Mutex<TransportDiscovery>>) -> Self {
        Self {
            transport,
            discovery,
        }
    }

    /// The bytes a relay forwards after peeling one layer.
    ///
    /// **F19 reversed this.** Before RFC-0858's §Per-Hop Outer Headers this
    /// built `peeled.header.to_bytes() ‖ peeled.plaintext` — the relay
    /// re-emitted **its own** outer header. That is precisely what made every
    /// header field hop-invariant, and therefore what let an adversary at a
    /// route's entry and at its exit join their two observations with no
    /// timing analysis at all: `route_id`, `message_id`,
    /// `dest_ephemeral_public`, `freshness_witness` and `layered_route_root`
    /// were the same 32-byte constants at both ends. §What This Protocol Does
    /// Not Do item 12, the cheapest attack in the protocol.
    ///
    /// The relay now emits the decrypted inner layer **verbatim**. That layer
    /// already begins with the next hop's own outer header, which the source
    /// placed there, so the next hop parses a header addressed to it rather
    /// than one addressed to the relay that forwarded it. The relay's own
    /// header is consumed and never forwarded.
    ///
    /// This **removes** a step from the forwarding path rather than adding
    /// one: there is no header substitution to perform, no derivation the
    /// relay must make, and nothing to fit into the instruction block's 26
    /// reserved bytes.
    pub fn outgoing_wire_form(peeled: &PeeledLayer) -> Vec<u8> {
        peeled.plaintext.clone()
    }

    /// The ceiling the carrier of `transport_type` places on the onion's own
    /// bytes, or `None` when the carrier places no ceiling.
    ///
    /// §2.7.7: the carrier's ceiling bounds the DOT envelope, so the DOT
    /// overhead comes off it first and what is left bounds the onion.
    pub fn carrier_ceiling(transport_type: u16) -> Option<usize> {
        PlatformType::from_u16(transport_type)
            .and_then(route::carrier_max_payload)
            .map(|ceiling| ceiling.saturating_sub(route::DOT_OVERHEAD))
    }

    /// Whether the next hop is reachable over the transport the layer named.
    ///
    /// The transport vector names the carrier the **next hop** is reached
    /// over, so the bridge checks that the discovery cache knows the next
    /// hop's gateway and that the gateway advertises that transport.
    ///
    /// **A gateway the bridge cannot reach is a drop in this
    /// implementation.** RFC-0858 §5.3 permits the transport layer to fall
    /// back to another carrier — "a fallback changes the **carrier** the
    /// envelope is sent over and **nothing else**" — so this is a **local
    /// policy**, not a rule of the protocol: the RFC requires the same bytes
    /// to reach the same next hop, and this bridge declines to send them
    /// rather than send them over a carrier the layer did not name.
    pub fn next_hop_reachable(&self, peeled: &PeeledLayer) -> bool {
        let disc = self.discovery.lock().unwrap();
        disc.peer_supports_transport(&peeled.next_gateway, peeled.transport.transport_type)
    }

    /// Forward a peeled onion hop to the next relay.
    ///
    /// Takes the `PeeledLayer` from onion peeling and sends the outgoing wire
    /// form through the transport the layer's transport vector names.
    ///
    /// The checks run in the order §3.2 fixes: the size bounds come before
    /// the send, so an envelope that is too large for its carrier is refused
    /// rather than handed to a carrier that cannot carry it.
    pub async fn forward_hop(
        &self,
        peeled: &PeeledLayer,
        mission_id: &[u8; 32],
    ) -> Result<(), TransportError> {
        let wire = Self::outgoing_wire_form(peeled);

        // The protocol's own bound on the envelope for this route's hop
        // count (§3.4). The forwarded bytes are a suffix of the envelope
        // that arrived, so this can only fire when the layer was built
        // outside the protocol's bounds — the check is here so that a
        // mis-built layer never leaves the node.
        let protocol_ceiling = types::max_envelope_len(peeled.header.hop_count);
        if wire.len() > protocol_ceiling {
            return Err(TransportError::PayloadTooLarge {
                measured: wire.len(),
                ceiling: protocol_ceiling,
            });
        }

        // The carrier's own ceiling, for the carrier the layer named.
        if let Some(ceiling) = Self::carrier_ceiling(peeled.transport.transport_type) {
            if wire.len() > ceiling {
                return Err(TransportError::PayloadTooLarge {
                    measured: wire.len(),
                    ceiling,
                });
            }
        }

        // The next hop must be reachable over the named transport.
        if !self.next_hop_reachable(peeled) {
            return Err(TransportError::Unsupported(format!(
                "next hop does not support transport type 0x{:04x}",
                peeled.transport.transport_type
            )));
        }

        let ctx = SendContext {
            mission_id: *mission_id,
            priority: 1,
            source_peer: peeled.next_gateway,
            origin_gateway: [0u8; 32],
        };
        self.transport
            .send_via_transport_type(&wire, &ctx, peeled.transport.transport_type)
            .await
    }

    /// Check if a specific transport type is supported for routing.
    pub fn transport_supported(&self, transport_type: u16) -> bool {
        let disc = self.discovery.lock().unwrap();
        !disc.peers_with_transport(transport_type).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sender::NetworkSender;
    use async_trait::async_trait;
    use octo_network::dot::gateway::{GatewayClass, GatewayIdentity};
    use octo_network::gdp::cache::GatewayCacheEntry;
    use octo_network::gdp::identity::GdpGatewayIdentity;
    use octo_network::gdp::overlay_endpoint::OverlayEndpoint;
    use octo_network::gdp::types::GatewayCapability;

    /// The RFC-0850 code of the Webhook carrier.
    const WEBHOOK: u16 = 0x0009;
    /// The RFC-0850 code of the Telegram carrier, whose ceiling is 4096.
    const TELEGRAM: u16 = 0x0001;

    struct MockSender {
        name: String,
        healthy: bool,
        code: Option<u16>,
        payloads: std::sync::Mutex<Vec<Vec<u8>>>,
    }

    impl MockSender {
        fn new(name: &str, healthy: bool, code: Option<u16>) -> Self {
            Self {
                name: name.into(),
                healthy,
                code,
                payloads: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl NetworkSender for MockSender {
        async fn send(&self, payload: &[u8], _ctx: &SendContext) -> Result<(), TransportError> {
            self.payloads.lock().unwrap().push(payload.to_vec());
            Ok(())
        }
        fn name(&self) -> &str {
            &self.name
        }
        fn is_healthy(&self) -> bool {
            self.healthy
        }
        fn transport_type(&self) -> Option<u16> {
            self.code
        }
    }

    fn make_discovery() -> Arc<Mutex<TransportDiscovery>> {
        let identity = GdpGatewayIdentity::new(GatewayIdentity::new(
            [0x42u8; 32],
            1,
            GatewayClass::Edge,
            100,
        ));
        let discovery = Arc::new(Mutex::new(TransportDiscovery::new(
            identity,
            [0xABu8; 32],
            100,
        )));
        // The next hop is a gateway that advertises the Webhook carrier.
        {
            let disc = discovery.lock().unwrap();
            disc.cache_insert(
                GatewayCacheEntry {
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
                        transport_type: WEBHOOK,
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

    fn make_bridge(senders: Vec<Arc<dyn NetworkSender>>) -> OrrTransportBridge {
        OrrTransportBridge::new(Arc::new(NodeTransport::new(senders)), make_discovery())
    }

    /// A `PeeledLayer` with the fields the bridge does not read filled in.
    fn peeled_layer() -> PeeledLayer {
        PeeledLayer {
            header: types::OuterHeader {
                route_id: [0u8; 32],
                message_id: [0u8; 32],
                layered_route_root: [0u8; 32],
                protocol_version: types::PROTOCOL_VERSION,
                hop_count: 3,
                dest_ephemeral_public: [0u8; 32],
                route_nonce: [0u8; 32],
                freshness_witness: 0,
            },
            record: types::HopRecord {
                hop_index: 0,
                relay_gateway: [0u8; 32],
                transport_vector_root: [0u8; 32],
                ephemeral_public_key: [0u8; 32],
                inclusion_path: [[0u8; 32]; 3],
                encrypted_next_hop: [0u8; 128],
                hop_mac: [0u8; 32],
            },
            next_gateway: [0x05; 32],
            transport: types::TransportVector {
                transport_type: WEBHOOK,
                domain_id: [0u8; 32],
                priority: 100,
                bandwidth_class: 0,
                censorship_score: 0,
            },
            plaintext: vec![],
            is_exit: false,
        }
    }

    #[tokio::test]
    async fn forward_hop_succeeds() {
        let sender = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        let peeled = PeeledLayer {
            next_gateway: [0x05; 32],
            plaintext: vec![0x01, 0x02, 0x03],
            ..peeled_layer()
        };
        let mission_id = [0xAB; 32];
        let result = bridge.forward_hop(&peeled, &mission_id).await;
        assert!(result.is_ok());
        assert_eq!(sender.payloads.lock().unwrap().len(), 1);
    }

    #[test]
    fn transport_supported_false_for_unknown() {
        let bridge = make_bridge(vec![]);
        assert!(!bridge.transport_supported(0x000B));
    }

    #[tokio::test]
    async fn forward_hop_empty_payload() {
        let sender = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        let peeled = PeeledLayer {
            next_gateway: [0x05; 32],
            plaintext: vec![],
            ..peeled_layer()
        };
        let mission_id = [0xAB; 32];
        let result = bridge.forward_hop(&peeled, &mission_id).await;
        assert!(result.is_ok());
        assert_eq!(sender.payloads.lock().unwrap().len(), 1);
    }

    /// F19: the relay forwards its decrypted inner layer **verbatim**. That
    /// layer already begins with the next hop's own outer header, which the
    /// source placed there, so the next hop parses a header addressed to it.
    ///
    /// The relay's own header is consumed and never re-emitted: re-emitting
    /// it is precisely what made every header field hop-invariant before F19,
    /// and therefore what let an entry+exit adversary join two observations
    /// with no timing analysis at all.
    #[tokio::test]
    async fn forward_hop_sends_the_inner_layer_verbatim() {
        let sender = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        let peeled = PeeledLayer {
            plaintext: vec![0xDE, 0xAD, 0xBE, 0xEF],
            ..peeled_layer()
        };
        bridge.forward_hop(&peeled, &[0xAB; 32]).await.unwrap();

        let sent = sender.payloads.lock().unwrap()[0].clone();
        assert_eq!(sent, vec![0xDE, 0xAD, 0xBE, 0xEF]);
        // The relay's own header must not be prepended.
        assert!(!sent.starts_with(&peeled.header.to_bytes()));
    }

    /// The wire form is the same at the exit: the destination's own outer
    /// header followed by the still-sealed destination layer. Both are
    /// already inside the layer the exit decrypted, so the exit adds nothing.
    #[tokio::test]
    async fn forward_hop_at_the_exit_sends_the_destination_layer_verbatim() {
        let sender = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        let peeled = PeeledLayer {
            is_exit: true,
            plaintext: vec![0x01],
            ..peeled_layer()
        };
        bridge.forward_hop(&peeled, &[0xAB; 32]).await.unwrap();

        let sent = sender.payloads.lock().unwrap()[0].clone();
        assert_eq!(sent, vec![0x01]);
        assert!(!sent.starts_with(&peeled.header.to_bytes()));
    }

    /// An envelope the named carrier cannot carry is refused, not sent.
    #[tokio::test]
    async fn forward_hop_refuses_an_envelope_over_the_carrier_ceiling() {
        let sender = Arc::new(MockSender::new("telegram", true, Some(TELEGRAM)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        // Telegram's ceiling is 4096 bytes; the DOT overhead comes off it
        // first, so the onion may be at most 3814 bytes.
        let peeled = PeeledLayer {
            transport: types::TransportVector {
                transport_type: TELEGRAM,
                ..peeled_layer().transport
            },
            plaintext: vec![0u8; 4096],
            ..peeled_layer()
        };
        let result = bridge.forward_hop(&peeled, &[0xAB; 32]).await;
        assert!(matches!(
            result,
            Err(TransportError::PayloadTooLarge { .. })
        ));
        assert!(sender.payloads.lock().unwrap().is_empty());
    }

    /// A next hop that cannot be reached over the named transport is a drop.
    #[tokio::test]
    async fn forward_hop_refuses_a_next_hop_without_the_named_transport() {
        let sender = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![sender.clone() as Arc<dyn NetworkSender>]);
        let peeled = PeeledLayer {
            // A gateway the discovery cache does not know.
            next_gateway: [0x77; 32],
            ..peeled_layer()
        };
        let result = bridge.forward_hop(&peeled, &[0xAB; 32]).await;
        assert!(matches!(result, Err(TransportError::Unsupported(_))));
        assert!(sender.payloads.lock().unwrap().is_empty());
    }

    /// The payload goes over the sender that declares the named transport,
    /// not over whichever sender happens to be first.
    #[tokio::test]
    async fn forward_hop_uses_the_sender_that_declares_the_named_transport() {
        let other = Arc::new(MockSender::new("quic", true, Some(0x0015)));
        let named = Arc::new(MockSender::new("webhook", true, Some(WEBHOOK)));
        let bridge = make_bridge(vec![
            other.clone() as Arc<dyn NetworkSender>,
            named.clone() as Arc<dyn NetworkSender>,
        ]);
        bridge
            .forward_hop(&peeled_layer(), &[0xAB; 32])
            .await
            .unwrap();

        assert!(other.payloads.lock().unwrap().is_empty());
        assert_eq!(named.payloads.lock().unwrap().len(), 1);
    }

    /// When the substrate holds no carrier information at all, the payload
    /// still goes out over the first healthy sender.
    #[tokio::test]
    async fn forward_hop_falls_back_when_no_sender_declares_a_code() {
        let legacy = Arc::new(MockSender::new("legacy", true, None));
        let bridge = make_bridge(vec![legacy.clone() as Arc<dyn NetworkSender>]);
        bridge
            .forward_hop(&peeled_layer(), &[0xAB; 32])
            .await
            .unwrap();
        assert_eq!(legacy.payloads.lock().unwrap().len(), 1);
    }

    /// A healthy sender that declares a **different** code must not carry
    /// the payload.
    #[tokio::test]
    async fn forward_hop_refuses_a_mismatched_declared_code() {
        let other = Arc::new(MockSender::new("quic", true, Some(0x0015)));
        let bridge = make_bridge(vec![other.clone() as Arc<dyn NetworkSender>]);
        let result = bridge.forward_hop(&peeled_layer(), &[0xAB; 32]).await;
        assert!(matches!(result, Err(TransportError::Unsupported(_))));
        assert!(other.payloads.lock().unwrap().is_empty());
    }

    /// No healthy sender at all is an error, not a silent success.
    #[tokio::test]
    async fn forward_hop_with_no_healthy_sender_is_an_error() {
        let dead = Arc::new(MockSender::new("dead", false, Some(WEBHOOK)));
        let bridge = make_bridge(vec![dead.clone() as Arc<dyn NetworkSender>]);
        let result = bridge.forward_hop(&peeled_layer(), &[0xAB; 32]).await;
        assert!(result.is_err());
        assert!(dead.payloads.lock().unwrap().is_empty());
    }
}
