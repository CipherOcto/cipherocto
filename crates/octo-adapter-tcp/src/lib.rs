//! TCP transport adapter for CipherOcto DOT (RFC-0850 §8.8)
//!
//! Provides `TcpAdapter` implementing `PlatformAdapter` for `PlatformType::Tcp`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use octo_network::dot::adapters::{
    CapabilityReport, DeliveryReceipt, PlatformAdapter, RawPlatformMessage,
};
use octo_network::dot::domain::{BroadcastDomainId, PlatformType};
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, RwLock};

const MAX_FRAME_SIZE: usize = 16 * 1024 * 1024;

pub struct TcpAdapter {
    listen_addr: SocketAddr,
    peers: Arc<RwLock<BTreeMap<[u8; 32], SocketAddr>>>,
    /// Named peers bound to an endpoint by the deployment operator
    /// (RFC-0876 Rule G5.19, RFC-0982 Rule D7c).
    ///
    /// Keyed by the peer's 32-byte **node id**, not by `blake3(address)` like
    /// the fan-out table. A named peer is a node whose endpoint the operator
    /// configured out of band; nothing is published on the wire. An addressed
    /// send looks the node id up here and writes to that one endpoint.
    node_peers: Arc<RwLock<BTreeMap<[u8; 32], SocketAddr>>>,
    inbound_tx: mpsc::Sender<RawPlatformMessage>,
    inbound_rx: Arc<RwLock<mpsc::Receiver<RawPlatformMessage>>>,
    healthy: AtomicBool,
}

impl TcpAdapter {
    pub async fn new(listen_addr: SocketAddr) -> Result<Self, std::io::Error> {
        let (inbound_tx, inbound_rx) = mpsc::channel(256);

        // Bind the listener before spawning to ensure it's ready
        let listener = TcpListener::bind(listen_addr).await?;
        let actual_addr = listener.local_addr()?;

        let adapter = Self {
            listen_addr: actual_addr,
            peers: Arc::new(RwLock::new(BTreeMap::new())),
            node_peers: Arc::new(RwLock::new(BTreeMap::new())),
            inbound_tx,
            inbound_rx: Arc::new(RwLock::new(inbound_rx)),
            healthy: AtomicBool::new(true),
        };

        let peers = adapter.peers.clone();
        let tx = adapter.inbound_tx.clone();
        tokio::spawn(async move {
            Self::accept_loop(listener, peers, tx).await;
        });

        Ok(adapter)
    }

    pub async fn connect(&self, addr: SocketAddr) -> Result<(), std::io::Error> {
        let stream = TcpStream::connect(addr).await?;
        let peer_id = Self::addr_to_peer_id(addr);
        // Spawn a reader for this outbound connection
        let tx = self.inbound_tx.clone();
        let peer_id_for_reader = peer_id;
        tokio::spawn(async move {
            Self::reader_loop(peer_id_for_reader, addr, stream, tx).await;
        });
        self.peers.write().await.insert(peer_id, addr);
        Ok(())
    }

    /// Connect to a peer and bind its **node id** to its endpoint for
    /// addressed sends (RFC-0876 Rule G5.19, RFC-0982 Rule D7c).
    ///
    /// The binding is supplied by the deployment operator (for example the
    /// peer's `node_id:addr` configuration); no address is published on the
    /// wire. `send_message_to_peer` resolves a named peer through this table
    /// and writes to that one endpoint only.
    pub async fn connect_peer(
        &self,
        node_id: [u8; 32],
        addr: SocketAddr,
    ) -> Result<(), std::io::Error> {
        self.node_peers.write().await.insert(node_id, addr);
        self.connect(addr).await
    }

    /// Encode one frame: `[4-byte total_len][envelope wire bytes][payload]`.
    fn frame_bytes(envelope: &DeterministicEnvelope, payload: &[u8]) -> Vec<u8> {
        let envelope_bytes = envelope.to_wire_bytes();
        let total_len = (envelope_bytes.len() + payload.len()) as u32;
        let mut frame = Vec::with_capacity(4 + envelope_bytes.len() + payload.len());
        frame.extend_from_slice(&total_len.to_be_bytes());
        frame.extend_from_slice(&envelope_bytes);
        frame.extend_from_slice(payload);
        frame
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.listen_addr
    }

    pub async fn peer_count(&self) -> usize {
        self.peers.read().await.len()
    }

    fn addr_to_peer_id(addr: SocketAddr) -> [u8; 32] {
        *blake3::hash(addr.to_string().as_bytes()).as_bytes()
    }

    async fn accept_loop(
        listener: TcpListener,
        peers: Arc<RwLock<BTreeMap<[u8; 32], SocketAddr>>>,
        tx: mpsc::Sender<RawPlatformMessage>,
    ) {
        loop {
            match listener.accept().await {
                Ok((stream, peer_addr)) => {
                    let peer_id = Self::addr_to_peer_id(peer_addr);
                    peers.write().await.insert(peer_id, peer_addr);
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        Self::reader_loop(peer_id, peer_addr, stream, tx).await;
                    });
                }
                Err(e) => {
                    tracing::warn!("TCP accept error: {}", e);
                }
            }
        }
    }

    async fn reader_loop(
        peer_id: [u8; 32],
        _peer_addr: SocketAddr,
        mut stream: TcpStream,
        tx: mpsc::Sender<RawPlatformMessage>,
    ) {
        // Wire format (RFC-0850 §8.8, Raw mode, single-frame):
        //   [4-byte total_len][DeterministicEnvelope wire bytes (282 bytes)][mesh payload bytes]
        //
        // One logical message = one RawPlatformMessage. The receiver splits
        // the frame internally: the first 282 bytes are the DOT envelope
        // (parsed by `canonicalize`); the remaining bytes are the mesh
        // payload fed to the inbound handler. This eliminates the
        // consumer-pairing hazard of the prior 2-frame design.
        loop {
            let mut len_buf = [0u8; 4];
            if stream.read_exact(&mut len_buf).await.is_err() {
                break;
            }

            let frame_len = u32::from_be_bytes(len_buf) as usize;
            if frame_len > MAX_FRAME_SIZE {
                break;
            }

            let mut payload = vec![0u8; frame_len];
            if stream.read_exact(&mut payload).await.is_err() {
                break;
            }

            let msg = RawPlatformMessage {
                platform_id: format!("{:?}", peer_id),
                payload,
                metadata: BTreeMap::new(),
            };

            if tx.send(msg).await.is_err() {
                break;
            }
        }
    }
}

#[async_trait]
impl PlatformAdapter for TcpAdapter {
    async fn send_message(
        &self,
        _domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        // Wire format (RFC-0850 §8.8, Raw mode, single-frame):
        //   [4-byte total_len][envelope wire bytes][payload bytes]
        //
        // One logical message = one contiguous frame. Receiver reads
        // total_len, then total_len bytes; splits internally.
        let frame = Self::frame_bytes(envelope, payload);

        let peers = self.peers.read().await;
        if peers.is_empty() {
            return Err(PlatformAdapterError::Unreachable {
                platform: "tcp".to_string(),
                reason: "no connected peers".to_string(),
            });
        }

        let mut sent = 0;
        for (peer_id, addr) in peers.iter() {
            // Connect fresh for each send (simple but correct)
            match TcpStream::connect(addr).await {
                Ok(mut stream) => {
                    if stream.write_all(&frame).await.is_ok() {
                        sent += 1;
                    }
                }
                Err(e) => {
                    tracing::warn!("TCP connect to {:?} failed: {}", peer_id, e);
                }
            }
        }

        if sent == 0 {
            return Err(PlatformAdapterError::Unreachable {
                platform: "tcp".to_string(),
                reason: "all sends failed".to_string(),
            });
        }

        Ok(DeliveryReceipt {
            platform_message_id: format!("{:?}", envelope.envelope_id),
            delivered_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        })
    }

    /// Deliver one frame to exactly the named peer (RFC-0876 Rule G5.19,
    /// RFC-0982 Rule D7c).
    ///
    /// The peer is resolved through the operator-configured node-id table and
    /// exactly one connection is opened to that endpoint. A peer id with no
    /// binding is refused `Unimplemented` — the adapter never falls back to
    /// the fan-out.
    async fn send_message_to_peer(
        &self,
        peer: [u8; 32],
        _domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        let addr = self
            .node_peers
            .read()
            .await
            .get(&peer)
            .copied()
            .ok_or_else(|| PlatformAdapterError::Unimplemented {
                platform: "tcp".to_string(),
                action: format!("no endpoint is bound to peer {peer:?}"),
            })?;
        let frame = Self::frame_bytes(envelope, payload);
        let mut stream =
            TcpStream::connect(addr)
                .await
                .map_err(|e| PlatformAdapterError::Unreachable {
                    platform: "tcp".to_string(),
                    reason: format!("connect to peer {peer:?} failed: {e}"),
                })?;
        stream
            .write_all(&frame)
            .await
            .map_err(|e| PlatformAdapterError::Unreachable {
                platform: "tcp".to_string(),
                reason: format!("write to peer {peer:?} failed: {e}"),
            })?;
        Ok(DeliveryReceipt {
            platform_message_id: format!("{:?}", envelope.envelope_id),
            delivered_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        })
    }

    async fn receive_messages(
        &self,
        _domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
        let mut rx = self.inbound_rx.write().await;
        let mut messages = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            messages.push(msg);
        }
        Ok(messages)
    }

    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
        // M-15: `from_wire_bytes` validates STRUCTURE only — a well-formed
        // frame with a forged signature or a mismatched `envelope_id` parses
        // fine. Decoding is factored into a closure bound to a name first,
        // because calling an inline `(|| { .. })()` trips
        // `clippy::redundant_closure_call`.
        let decode = || -> Result<DeterministicEnvelope, PlatformAdapterError> {
            // Wire format is `[envelope_bytes][payload_bytes]`, which is
            // RFC-0850 §8.6's `envelope_wire || payload`. `from_wire_prefix` is
            // that split, stated once in the crate that owns the wire format:
            // it parses the leading envelope and returns the mesh payload that
            // follows, which consumers recover separately.
            DeterministicEnvelope::from_wire_prefix(&raw.payload)
                .map(|(envelope, _payload)| envelope)
                .map_err(|e| PlatformAdapterError::ApiError {
                    code: 400,
                    message: format!("envelope parse error: {e}"),
                })
        };
        let env = decode()?;
        // Ed25519 named explicitly so this reads as an assumption rather than an
        // accident. CD-6's peer registry binds the key AND names the algorithm
        // it speaks, so this constant goes away when that registry lands.
        env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)
            .map_err(|e| PlatformAdapterError::Unreachable {
                platform: "tcp".into(),
                reason: format!("envelope verify failed: {e}"),
            })?;
        Ok(env)
    }

    fn capabilities(&self) -> CapabilityReport {
        CapabilityReport {
            max_payload_bytes: MAX_FRAME_SIZE,
            // A frame ceiling is a byte count.
            max_payload_unit: octo_network::dot::adapters::CeilingUnit::Bytes,
            supports_fragmentation: false,
            // TCP is a byte stream, but this adapter frames it itself and
            // enforces `MAX_FRAME_SIZE`; the transport does not split or
            // reassemble oversized payloads for it, and there is no reassembly
            // buffer here, so the narrow R-Frag-4 flag is false.
            supports_native_fragmentation: false,
            supports_encryption: false,
            supports_raw_binary: true,
            rate_limit_per_second: 10000,
            media_capabilities: None,
            supports_receive_fragments: false,
            supports_edited_messages: false,
            max_fragment_size: None,
        }
    }

    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
        BroadcastDomainId::new(PlatformType::Tcp, platform_id)
    }

    fn platform_type(&self) -> PlatformType {
        PlatformType::Tcp
    }

    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        if self.healthy.load(Ordering::Relaxed) {
            Ok(())
        } else {
            Err(PlatformAdapterError::Unreachable {
                platform: "tcp".to_string(),
                reason: "adapter marked unhealthy".to_string(),
            })
        }
    }

    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        self.healthy.store(false, Ordering::Relaxed);
        self.peers.write().await.clear();
        self.node_peers.write().await.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tcp_adapter_create_and_connect() {
        let adapter1 = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr1 = adapter1.local_addr();

        // Wait for accept loop to start
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let adapter2 = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();

        adapter2.connect(addr1).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert!(adapter1.peer_count().await >= 1);
    }

    #[test]
    fn tcp_platform_type() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let adapter = rt
            .block_on(TcpAdapter::new("127.0.0.1:0".parse().unwrap()))
            .unwrap();
        assert_eq!(adapter.platform_type(), PlatformType::Tcp);
    }

    #[test]
    fn tcp_capabilities() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let adapter = rt
            .block_on(TcpAdapter::new("127.0.0.1:0".parse().unwrap()))
            .unwrap();
        let caps = adapter.capabilities();
        assert!(caps.supports_raw_binary);
        assert_eq!(caps.max_payload_bytes, MAX_FRAME_SIZE);
    }

    #[test]
    fn tcp_domain_id() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let adapter = rt
            .block_on(TcpAdapter::new("127.0.0.1:0".parse().unwrap()))
            .unwrap();
        let domain = adapter.domain_id("127.0.0.1:4001");
        assert_eq!(domain.platform_type, PlatformType::Tcp as u16);
    }

    #[tokio::test]
    async fn tcp_health_check_ok() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        assert!(adapter.health_check().await.is_ok());
    }

    #[tokio::test]
    async fn tcp_shutdown_sets_unhealthy() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        assert!(adapter.health_check().await.is_ok());
        adapter.shutdown().await.unwrap();
        assert!(adapter.health_check().await.is_err());
    }

    /// A genuinely signed envelope for canonicalization tests.
    ///
    /// M-15 makes `canonicalize` verify the envelope, so a `default()` fixture (all
    /// zeros, no signature) is now correctly rejected. These tests exercise the
    /// accept path, not the rejection path, so they must hand it a real signature.
    fn signed_test_envelope() -> DeterministicEnvelope {
        use ed25519_dalek::Signer as _;
        let sk = ed25519_dalek::SigningKey::from_bytes(&[3u8; 32]);
        let mut env = DeterministicEnvelope {
            source_peer: sk.verifying_key().to_bytes(),
            ..Default::default()
        };
        // `verify` checks envelope_id against its own derivation before the
        // signature, so the fixture has to set it.
        env.envelope_id = env.derive_envelope_id();
        env.signature = sk.sign(&env.to_signing_bytes()).to_bytes();
        env
    }

    #[tokio::test]
    async fn tcp_canonicalize_valid() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let envelope = signed_test_envelope();
        let wire = envelope.to_wire_bytes();
        let raw = RawPlatformMessage {
            platform_id: "test".into(),
            payload: wire,
            metadata: BTreeMap::new(),
        };
        let parsed = adapter.canonicalize(&raw).unwrap();
        assert_eq!(parsed.envelope_id, envelope.envelope_id);
    }

    #[tokio::test]
    async fn tcp_canonicalize_short_frame() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let raw = RawPlatformMessage {
            platform_id: "test".into(),
            payload: vec![0u8; 10],
            metadata: BTreeMap::new(),
        };
        assert!(adapter.canonicalize(&raw).is_err());
    }

    #[tokio::test]
    async fn tcp_send_no_peers_fails() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let domain = BroadcastDomainId::new(PlatformType::Tcp, "test");
        let envelope = DeterministicEnvelope::default();
        let result = adapter.send_message(&domain, &envelope, b"test").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn tcp_receive_messages_empty() {
        let adapter = TcpAdapter::new("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let domain = BroadcastDomainId::new(PlatformType::Tcp, "test");
        let msgs = adapter.receive_messages(&domain).await.unwrap();
        assert!(msgs.is_empty());
    }
}
