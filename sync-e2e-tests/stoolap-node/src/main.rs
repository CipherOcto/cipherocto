use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;
use octo_network::dot::adapters::PlatformAdapter;
use octo_network::dot::gateway::{GatewayClass, GatewayIdentity};
use octo_network::dot::{BroadcastDomainId, PlatformType};
use octo_network::gdp::identity::GdpGatewayIdentity;
use octo_network::gdp::overlay_endpoint::OverlayEndpoint;
use octo_network::gdp::types::GatewayCapability;
use octo_network::sync::{
    GossipDispatcher, SyncDgpHandler, SyncNetworkBridge, SYNC_SNAPSHOT_OBJECT_TYPE,
};
use octo_sync::adapter::DatabaseSyncAdapter;
use octo_sync::config::{SyncConfig, SyncRole};
use octo_sync::identity::SyncPeerId;
use octo_sync::session::SyncSessionManager;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use octo_transport::discovery::TransportDiscovery;

#[derive(Parser)]
#[command(name = "stoolap-node")]
#[command(about = "Minimal Stoolap node for L4 cross-process E2E sync tests")]
struct Args {
    #[arg(short, long)]
    dsn: String,
    #[arg(short, long)]
    listen: u16,
    #[arg(short = 'p', long = "peer")]
    peers: Vec<String>,
    #[arg(
        long,
        default_value = "abcd000000000000000000000000000000000000000000000000000000000000"
    )]
    mission_id: String,
    #[arg(
        long,
        default_value = "0100000000000000000000000000000000000000000000000000000000000000"
    )]
    node_id: String,
    #[arg(long, default_value = "0")]
    commit: usize,
    #[arg(long)]
    status_file: Option<String>,
    /// Artificial delay (ms) when applying each WAL entry (for backpressure testing).
    #[arg(long, default_value = "0")]
    slow_apply_ms: u64,
    /// Platform adapter to load (e.g., "p2p", "webhook", "quic"). Can be repeated.
    #[arg(long = "adapter")]
    adapters: Vec<String>,
    /// Directories to scan for adapter plugin `.so` files.
    #[arg(long = "adapter-dir")]
    adapter_dirs: Vec<String>,
    /// Path to seed list JSON file (RFC-0851p-a).
    /// When provided and no --peer args, runs BootstrapOrchestrator.
    #[arg(long)]
    seed_list: Option<String>,
    /// Seed list authority type: "foundation" or "dao" (default: "foundation").
    #[arg(long, default_value = "foundation")]
    seed_authority: String,
}

fn parse_hex32(s: &str) -> [u8; 32] {
    let bytes = hex::decode(s).expect("invalid hex");
    assert_eq!(bytes.len(), 32);
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    arr
}

fn adapter_name_to_platform_type(name: &str) -> Option<PlatformType> {
    PlatformType::from_name(name)
}

/// Peer ID sentinel for the transport-based outbound subscriber.
const TRANSPORT_PEER_ID: [u8; 32] = [0xFE; 32];

fn make_gdp_identity(node_id: [u8; 32], network_id: u32) -> GdpGatewayIdentity {
    let base = GatewayIdentity::new(node_id, network_id, GatewayClass::Edge, 1);
    GdpGatewayIdentity::new(base)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "stoolap_node=info".parse().unwrap()),
        )
        .init();

    let args = Args::parse();
    let mission_id = parse_hex32(&args.mission_id);
    let node_id = parse_hex32(&args.node_id);

    let sync_config = stoolap::sync_adapter::SyncConfig::new(mission_id, node_id);
    let (db, adapter) = stoolap::Database::open_with_sync(&args.dsn, sync_config)?;

    if args.commit > 0 {
        tracing::info!(count = args.commit, "committing rows on startup");
        db.execute(
            "CREATE TABLE IF NOT EXISTS sync_test (id INTEGER PRIMARY KEY, data TEXT)",
            (),
        )
        .expect("failed to create table");
        for i in 0..args.commit {
            let sql = format!(
                "INSERT INTO sync_test (id, data) VALUES ({}, 'row-{}')",
                i, i
            );
            db.execute(&sql, ()).expect("failed to insert row");
        }
        tracing::info!(lsn = adapter.current_lsn().unwrap_or(0), "committed rows");
    }

    tracing::info!(listen = %args.listen, peers = ?args.peers, "stoolap-node starting");

    let adapter_arc: Arc<dyn DatabaseSyncAdapter> = adapter;

    // Create SyncSessionManager for the transport path
    let session_config = SyncConfig::new(mission_id, SyncRole::Replicator, vec![0x01; 32]);
    // The mission root key: the key every node of the mission shares, and
    // the key the entries are authenticated with. A deployment distributes a
    // real secret; this harness has none to distribute, so it derives the
    // root key from the mission id, which every node of the mission is
    // given. Two nodes of the same mission therefore hold the same key, and
    // two nodes of different missions do not.
    let mut mission_root_key = [0u8; 32];
    mission_root_key.copy_from_slice(
        blake3::Hasher::new()
            .update(b"stoolap-node:mission-root:v1")
            .update(&mission_id)
            .finalize()
            .as_bytes(),
    );
    let session = Arc::new(SyncSessionManager::new(
        adapter_arc.clone(),
        session_config,
        &mission_root_key,
    )?);

    // Shared discovery state for TCP advertisement exchange.
    //
    // The discovery has its own interior mutability — the cache and the
    // sequence number are behind their own locks — so it is shared behind
    // an `Arc` and not behind a mutex of its own. A mutex here would be
    // redundant, and a guard held across an await is a hazard: the
    // bootstrap holds the reference for the whole of its run.
    let gdp_identity = make_gdp_identity(node_id, 1);
    let discovery = Arc::new(TransportDiscovery::new(gdp_identity, mission_id, 256));

    // Load platform adapters and wire transport when --adapter is provided
    let transport_peer = SyncPeerId(TRANSPORT_PEER_ID);
    let mut bg_handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    let transport_opt: Option<Arc<octo_transport::NodeTransport>> = if !args.adapters.is_empty() {
        let plugin_dirs: Vec<std::path::PathBuf> = args
            .adapter_dirs
            .iter()
            .map(std::path::PathBuf::from)
            .collect();
        let mut registry = octo_network::dot::adapters::registry::AdapterRegistry::new(plugin_dirs);
        if let Err(e) = registry.discover_and_load() {
            tracing::warn!(
                errors = ?e,
                "adapter plugin load errors (continuing with built-in adapters)"
            );
        }

        let requested: Vec<PlatformType> = args
            .adapters
            .iter()
            .filter_map(|name| adapter_name_to_platform_type(name))
            .collect();

        let domain = BroadcastDomainId::new(PlatformType::NativeP2P, &args.node_id);

        let adapter_refs: Vec<(Arc<dyn PlatformAdapter>, BroadcastDomainId)> = registry
            .drain()
            .into_iter()
            .filter(|(_, entry)| {
                entry.health != octo_network::dot::adapters::registry::AdapterHealth::Unhealthy
            })
            .filter(|(pt, _)| {
                if let Some(platform_type) = PlatformType::from_u16(*pt) {
                    requested.iter().any(|r| r.name() == platform_type.name())
                } else {
                    false
                }
            })
            .map(|(_pt, entry)| {
                let adapter: Arc<dyn PlatformAdapter> = Arc::from(entry.adapter);
                (adapter, domain)
            })
            .collect();

        if !adapter_refs.is_empty() {
            tracing::info!(adapters = adapter_refs.len(), "transport adapters loaded");

            // Signs every carrier envelope this node's bridges put on the
            // wire. `octo-transport` owns no key and takes an injected
            // `EnvelopeSigner`, so the implementor lives here.
            struct NodeSigner {
                key: ed25519_dalek::SigningKey,
            }

            impl octo_transport::signer::EnvelopeSigner for NodeSigner {
                fn public_key(&self) -> [u8; 32] {
                    self.key.verifying_key().to_bytes()
                }

                fn sign(
                    &self,
                    msg: &[u8],
                ) -> Result<[u8; 64], octo_transport::sender::TransportError> {
                    use ed25519_dalek::Signer;
                    Ok(self.key.sign(msg).to_bytes())
                }
            }

            let signer: Arc<dyn octo_transport::signer::EnvelopeSigner> = Arc::new(NodeSigner {
                key: ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]),
            });

            let senders: Vec<Arc<dyn octo_transport::sender::NetworkSender>> = adapter_refs
                .iter()
                .map(|(adapter, domain)| {
                    Arc::new(octo_transport::adapter_bridge::PlatformAdapterBridge::new(
                        adapter.clone(),
                        *domain,
                        Arc::clone(&signer),
                    )) as Arc<dyn octo_transport::sender::NetworkSender>
                })
                .collect();

            let transport = Arc::new(octo_transport::NodeTransport::new(senders));

            // Build local GDP advertisement from transport capabilities
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let adv = {
                let disc = &*discovery;
                disc.build_advertisement(&transport, 1, now)
            };
            tracing::info!(
                gateway_id = hex::encode(adv.gateway_id),
                endpoints = adv.overlay_endpoints.len(),
                "built GDP advertisement"
            );

            // --- Outbound: subscribe transport peer, spawn drain task ---
            session.subscribe_peer(transport_peer).unwrap();
            let session_clone = session.clone();
            let transport_clone = transport.clone();
            let mission_id_clone = mission_id;
            let drain_handle = tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(50));
                let send_ctx = octo_transport::sender::SendContext {
                    mission_id: mission_id_clone,
                    priority: 0,
                    source_peer: node_id,
                    origin_gateway: node_id,
                };
                loop {
                    interval.tick().await;
                    let chunks = session_clone.streamer().drain_outbox(&transport_peer);
                    for chunk in &chunks {
                        let encoded = chunk.encode();
                        match transport_clone.send_best(&encoded, &send_ctx).await {
                            Ok(()) => {
                                tracing::debug!(
                                    from = chunk.from_lsn,
                                    to = chunk.to_lsn,
                                    entries = chunk.entries.len(),
                                    "transport send_best WAL chunk"
                                );
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "transport send_best failed");
                            }
                        }
                    }
                }
            });

            bg_handles.push(drain_handle);

            // --- Inbound: GossipDispatcher -> SyncNetworkBridge -> session ---
            let handler = Arc::new(SyncDgpHandler::new(session.clone()));
            let sync_bridge = SyncNetworkBridge::new(mission_id, handler.clone());
            let dispatcher = Arc::new(GossipDispatcher::new().with_sync(sync_bridge));

            let adapters_for_receive: Vec<Arc<dyn PlatformAdapter>> =
                adapter_refs.iter().map(|(a, _)| a.clone()).collect();
            let dispatcher_clone = dispatcher;
            let receive_handle = tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(100));
                loop {
                    interval.tick().await;
                    for adapter in &adapters_for_receive {
                        let pt = adapter.platform_type();
                        let domain = BroadcastDomainId::new(pt, &hex::encode(node_id));
                        match adapter.receive_messages(&domain).await {
                            Ok(messages) => {
                                for msg in messages {
                                    match adapter.canonicalize(&msg) {
                                        Ok(_envelope) => {
                                            let peer_id: [u8; 32] = {
                                                let mut id = [0u8; 32];
                                                let src = msg.platform_id.as_bytes();
                                                let len = src.len().min(32);
                                                id[..len].copy_from_slice(&src[..len]);
                                                id
                                            };
                                            match dispatcher_clone.on_gossip_object(
                                                SYNC_SNAPSHOT_OBJECT_TYPE,
                                                0xB1,
                                                peer_id,
                                                msg.payload,
                                            ) {
                                                Ok(()) => {
                                                    tracing::debug!(
                                                        peer = ?peer_id,
                                                        "inbound: dispatched through GossipDispatcher"
                                                    );
                                                }
                                                Err(e) => {
                                                    tracing::debug!(
                                                        peer = ?peer_id,
                                                        error = %e,
                                                        "inbound: dispatch failed"
                                                    );
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            tracing::debug!(
                                                peer = ?msg.platform_id,
                                                error = %e,
                                                "inbound: canonicalize failed"
                                            );
                                        }
                                    }
                                }
                            }
                            Err(_e) => {}
                        }
                    }
                }
            });
            bg_handles.push(receive_handle);

            // --- Periodic tick: heartbeat timeouts, peer state transitions ---
            let session_tick = session.clone();
            let tick_handle = tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
                loop {
                    interval.tick().await;
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    let actions = session_tick.tick(now);
                    for action in actions {
                        tracing::debug!(?action, "tick action");
                    }
                }
            });
            bg_handles.push(tick_handle);

            // --- PoRelay trust score feed: registry → sync peer scoring ---
            use octo_network::porelay::registry::TrustRegistry;
            use octo_network::porelay::score::RelayScore;
            let trust_registry = Arc::new(Mutex::new(TrustRegistry::new(100)));
            {
                // Bootstrap: register any currently-known peers with default scores
                let mut reg = trust_registry.lock().unwrap();
                for (peer_id, _state) in session.peer_states() {
                    reg.update_score(RelayScore {
                        gateway_id: peer_id.0,
                        epoch: 1,
                        forwarding_score: 500,
                        availability_score: 500,
                        bandwidth_score: 500,
                        uptime_score: 500,
                        diversity_bonus: 0,
                        stake_multiplier: 1000,
                        composite: 0,
                    });
                    reg.scores.get_mut(&peer_id.0).unwrap().compute_composite();
                }
            }
            let session_porelay = session.clone();
            let registry_porelay = trust_registry.clone();
            let porelay_handle = tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
                loop {
                    interval.tick().await;
                    let reg = registry_porelay.lock().unwrap();
                    let updated = reg.feed_sync_session(&session_porelay);
                    if updated > 0 {
                        tracing::debug!(updated, "PoRelay trust scores synced to session");
                    }
                }
            });
            bg_handles.push(porelay_handle);

            tracing::info!("transport inbound receive loop + tick + porelay feed started");
            Some(transport)
        } else {
            None
        }
    } else {
        None
    };

    // --- Bootstrap: run BootstrapOrchestrator if --seed-list provided and no --peer ---
    if let Some(seed_list_path) = &args.seed_list {
        if args.peers.is_empty() {
            use octo_network::gdp::discovery::{BootstrapMethod, DiscoveryState};
            use octo_network::mon::bootstrap::SeedListAuthority;
            use octo_transport::bootstrap::{BootstrapConfig, BootstrapOrchestrator};

            // Use existing transport if adapters loaded, otherwise create minimal one
            let bootstrap_transport = transport_opt
                .clone()
                .unwrap_or_else(|| Arc::new(octo_transport::NodeTransport::new(vec![])));

            let authority = match args.seed_authority.as_str() {
                "dao" => SeedListAuthority::Dao,
                _ => SeedListAuthority::Foundation,
            };

            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();

            let seed_json = match std::fs::read_to_string(seed_list_path) {
                Ok(json) => json,
                Err(e) => {
                    tracing::error!(path = %seed_list_path, error = %e, "failed to read seed list");
                    std::process::exit(1);
                }
            };
            let seed_envelope: octo_network::mon::bootstrap::SeedListEnvelope =
                match serde_json::from_str(&seed_json) {
                    Ok(env) => env,
                    Err(e) => {
                        tracing::error!(error = %e, "failed to parse seed list");
                        std::process::exit(1);
                    }
                };

            let bootstrap_config = BootstrapConfig {
                authority,
                current_epoch: now,
                node_id,
                node_pubkey: node_id,
                ..BootstrapConfig::default()
            };

            let mut orch = BootstrapOrchestrator::new(seed_envelope, bootstrap_config);
            let mut disc_state = DiscoveryState::new(BootstrapMethod::Static);

            match orch
                .run(&bootstrap_transport, &discovery, &mut disc_state)
                .await
            {
                Ok(count) => {
                    tracing::info!(peers = count, "bootstrap complete");
                }
                Err(e) => {
                    tracing::error!(error = %e, "bootstrap failed");
                    std::process::exit(1);
                }
            }
        }
    }

    // TCP sync path (default, backward-compatible)
    let listener = TcpListener::bind(format!("0.0.0.0:{}", args.listen)).await?;
    let adapter_for_accept = adapter_arc.clone();
    let discovery_for_accept = discovery.clone();
    let accept_handle = tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, addr)) => {
                    tracing::info!(peer = %addr, "accepted connection");
                    let adapter = adapter_for_accept.clone();
                    let disc = discovery_for_accept.clone();
                    tokio::spawn(async move {
                        if let Err(e) = serve_writer(stream, adapter, disc).await {
                            tracing::error!(peer = %addr, error = %e, "connection error");
                        }
                    });
                }
                Err(e) => tracing::error!(error = %e, "accept error"),
            }
        }
    });

    let mut peer_handles = Vec::new();
    for peer_addr in &args.peers {
        let peer = peer_addr.clone();
        let adapter = adapter_arc.clone();
        let db_ref = db.clone();
        let status_file = args.status_file.clone();
        let slow_apply_ms = args.slow_apply_ms;
        let disc = discovery.clone();
        let sess = session.clone();
        let handle = tokio::spawn(async move {
            // The peer may not be listening yet: two nodes started at the
            // same time race, and the one that loses the race would give up
            // and never sync. So the connection is **retried** until it
            // succeeds — the node's job is to sync, and a peer that is not
            // up yet is a peer that is not up **yet**.
            let mut attempt = 0u32;
            loop {
                match TcpStream::connect(&peer).await {
                    Ok(stream) => {
                        tracing::info!(peer = %peer, attempt, "connected to peer");
                        if let Err(e) = serve_reader(
                            stream,
                            adapter,
                            db_ref,
                            status_file,
                            slow_apply_ms,
                            disc,
                            sess,
                        )
                        .await
                        {
                            tracing::error!(peer = %peer, error = %e, "peer error");
                        }
                        return;
                    }
                    Err(e) => {
                        attempt += 1;
                        tracing::warn!(
                            peer = %peer,
                            attempt,
                            error = %e,
                            "peer is not listening yet; retrying"
                        );
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                }
            }
        });
        peer_handles.push(handle);
    }

    let _ = transport_opt;

    tokio::signal::ctrl_c().await?;
    tracing::info!("shutting down");
    for h in bg_handles {
        h.abort();
    }
    accept_handle.abort();
    for h in peer_handles {
        h.abort();
    }
    Ok(())
}

/// Wire protocol handshake: exchange peer identities and transport capabilities.
///
/// Format: `[32-byte gateway_id][2-byte num_transport_types][transport_types...][2-byte num_capabilities][capabilities...]`
/// Length-prefixed with a 4-byte LE u32. Length=0 means no transport configured.
/// This handshake is ALWAYS exchanged (both sides), even when no transport is loaded.
async fn exchange_advertisements(
    stream: &mut TcpStream,
    discovery: &Arc<TransportDiscovery>,
    now: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let local_adv = discovery.build_advertisement_from_identity(now);

    let mut local_buf = Vec::new();
    local_buf.extend_from_slice(&local_adv.gateway_id);
    let transport_types: Vec<u16> = local_adv
        .overlay_endpoints
        .iter()
        .map(|ep| ep.transport_type)
        .collect();
    local_buf.extend_from_slice(&(transport_types.len() as u16).to_le_bytes());
    for tt in &transport_types {
        local_buf.extend_from_slice(&tt.to_le_bytes());
    }
    let capabilities: Vec<u16> = local_adv
        .overlay_endpoints
        .iter()
        .map(|ep| ep.flags as u16)
        .collect();
    local_buf.extend_from_slice(&(capabilities.len() as u16).to_le_bytes());
    for cap in &capabilities {
        local_buf.extend_from_slice(&cap.to_le_bytes());
    }

    let len = local_buf.len() as u32;
    stream.write_all(&len.to_le_bytes()).await?;
    stream.write_all(&local_buf).await?;
    stream.flush().await?;

    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await?;
    let peer_len = u32::from_le_bytes(len_buf) as usize;
    const MAX_ADVERTISEMENT_SIZE: usize = 4096;
    if (34..=MAX_ADVERTISEMENT_SIZE).contains(&peer_len) {
        let mut peer_bytes = vec![0u8; peer_len];
        stream.read_exact(&mut peer_bytes).await?;

        let mut peer_gw_id = [0u8; 32];
        peer_gw_id.copy_from_slice(&peer_bytes[..32]);
        let mut off = 32;

        let num_tt = u16::from_le_bytes(peer_bytes[off..off + 2].try_into().unwrap()) as usize;
        off += 2;
        let mut endpoints = Vec::new();
        for _ in 0..num_tt {
            if off + 2 > peer_len {
                break;
            }
            let tt = u16::from_le_bytes(peer_bytes[off..off + 2].try_into().unwrap());
            off += 2;
            endpoints.push(OverlayEndpoint {
                transport_type: tt,
                endpoint_hash: [0u8; 32],
                priority: 100,
                bandwidth_class: 0,
                flags: 0,
            });
        }

        let num_caps = if off + 2 <= peer_len {
            let n = u16::from_le_bytes(peer_bytes[off..off + 2].try_into().unwrap()) as usize;
            off += 2;
            // Validate: num_caps u16 values require num_caps * 2 bytes
            if off + n * 2 <= peer_len {
                n
            } else {
                0
            }
        } else {
            0
        };

        let caps: Vec<GatewayCapability> =
            (0..num_caps).map(|_| GatewayCapability::Relay).collect();

        let entry = octo_network::gdp::cache::GatewayCacheEntry {
            advertisement_hash: blake3::hash(&peer_bytes).into(),
            first_seen: now,
            last_seen: now,
            trust_score: 500,
            identity: octo_network::dot::gateway::GatewayIdentity {
                gateway_id: peer_gw_id,
                public_key: peer_gw_id,
                network_id: 1,
                gateway_class: GatewayClass::Edge,
                creation_epoch: now,
                supported_platforms: 0,
                capabilities: 0,
            },
            capabilities: caps,
            endpoints,
        };
        discovery.cache_insert(entry, now);
        tracing::info!(
            peer_gateway = hex::encode(peer_gw_id),
            "registered peer via TCP advertisement exchange"
        );
    }
    Ok(())
}

async fn serve_writer(
    mut stream: TcpStream,
    adapter: Arc<dyn DatabaseSyncAdapter>,
    discovery: Arc<TransportDiscovery>,
) -> Result<(), Box<dyn std::error::Error>> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Handshake: always exchange advertisements (mandatory, prevents protocol desync)
    exchange_advertisements(&mut stream, &discovery, now).await?;

    // The request names the **writer** and the point in that writer's
    // number space the reader wants from: the epoch (8 bytes) and the LSN
    // (8 bytes).
    //
    // The writer is named because the serving side is not always the
    // writer. A relay holds another writer's entries and serves them under
    // that writer's epoch, in that writer's number space — and the local
    // LSN space of the relay is the relay's own. So a reader that wants
    // those entries has to ask for the **writer**, and a range in the
    // relay's own space would answer a question nobody asked.
    //
    // An epoch of zero means "the writer you are", and it is how a reader
    // that does not know the writer's epoch yet asks: the answer to that
    // request is the list of the writers this node holds, and the reader
    // asks again by name.
    let mut req_buf = [0u8; 16];
    stream.read_exact(&mut req_buf).await?;
    let mut writer_epoch = u64::from_le_bytes(req_buf[0..8].try_into().unwrap());
    let mut from_lsn = u64::from_le_bytes(req_buf[8..16].try_into().unwrap());
    tracing::info!(writer_epoch, from_lsn, "peer requested WAL from");

    loop {
        if writer_epoch == 0 {
            // Say which writers this node holds, and the cut it holds of
            // each. The reader cannot ask for a writer it has not been
            // told about.
            let held = adapter.held_writers()?;
            let mut frame = Vec::new();
            frame.push(0x04);
            frame.extend_from_slice(&(held.len() as u32).to_be_bytes());
            for writer in &held {
                frame.extend_from_slice(&writer.writer_epoch.to_le_bytes());
                frame.extend_from_slice(&writer.held_lsn.to_le_bytes());
            }
            write_frame(&mut stream, &frame).await?;
            tracing::info!(writers = held.len(), "sent the writers this node holds");
        } else {
            // The cut this node holds of the named writer, in that writer's
            // number space.
            let cut = adapter
                .held_writer_state(writer_epoch)?
                .map(|state| state.held_lsn)
                .unwrap_or(0);
            if cut >= from_lsn {
                let served = adapter.read_wal_range(writer_epoch, from_lsn, cut)?;
                tracing::info!(
                    writer_epoch,
                    from = from_lsn,
                    to = cut,
                    count = served.entries.len(),
                    "sending WAL batch"
                );
                for entry in &served.entries {
                    let mut frame = Vec::with_capacity(1 + entry.len());
                    frame.push(0x01);
                    frame.extend_from_slice(entry);
                    write_frame(&mut stream, &frame).await?;
                }
            }
        }
        write_frame(&mut stream, &[0x03]).await?;

        // The reader asks again when it wants more: either the same
        // writer's next entries, or another writer this node holds.
        let mut next = [0u8; 16];
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        if stream.read_exact(&mut next).await.is_err() {
            break;
        }
        writer_epoch = u64::from_le_bytes(next[0..8].try_into().unwrap());
        from_lsn = u64::from_le_bytes(next[8..16].try_into().unwrap());
    }
    Ok(())
}

async fn serve_reader(
    mut stream: TcpStream,
    adapter: Arc<dyn DatabaseSyncAdapter>,
    db: stoolap::Database,
    status_file: Option<String>,
    slow_apply_ms: u64,
    discovery: Arc<TransportDiscovery>,
    session: Arc<SyncSessionManager>,
) -> Result<(), Box<dyn std::error::Error>> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Handshake: always exchange advertisements (mandatory, prevents protocol desync)
    exchange_advertisements(&mut stream, &discovery, now).await?;

    // Ask the peer which writers it holds. A writer epoch of zero means
    // "the writer you are", and the answer to it is the list of the writers
    // this peer holds: the reader cannot ask for a writer it has not been
    // told about, and a relay holds writers that are not its own.
    write_request(&mut stream, 0, 0).await?;
    tracing::info!("asked the peer which writers it holds");

    let writers = read_held_writers(&mut stream).await?;
    let writer_epochs: Vec<u64> = writers.iter().map(|(epoch, _)| *epoch).collect();
    tracing::info!(?writer_epochs, "the peer holds these writers");

    // Auto-subscribe the writer peer for WAL tail streaming
    {
        let disc = &*discovery;
        for (gw_id, entry) in disc.cache_entries() {
            let _ = session.subscribe_peer(SyncPeerId(gw_id));
            tracing::debug!(
                peer = hex::encode(gw_id),
                endpoints = entry.endpoints.len(),
                "auto-subscribed discovered peer"
            );
        }
    }

    loop {
        // Ask each writer for the entries this reader does not hold yet. The
        // request is in the **writer's** number space, so the reader's own
        // LSN is not the number to ask from: the cut it holds of that
        // writer is.
        for writer_epoch in &writer_epochs {
            let from = match adapter.held_writer_state(*writer_epoch)? {
                Some(state) => state.held_lsn + 1,
                None => 1,
            };
            write_request(&mut stream, *writer_epoch, from).await?;
            let mut batch_done = false;
            while !batch_done {
                let len = match read_u32(&mut stream).await {
                    Some(l) => l as usize,
                    None => {
                        tracing::info!("writer closed connection");
                        return Ok(());
                    }
                };
                if len == 0 || len > 16 * 1024 * 1024 {
                    return Ok(());
                }

                let mut payload = vec![0u8; len];
                stream.read_exact(&mut payload).await?;

                match payload[0] {
                    0x01 => {
                        if slow_apply_ms > 0 {
                            tokio::time::sleep(std::time::Duration::from_millis(slow_apply_ms))
                                .await;
                        }
                        match adapter.apply_wal_entry(&payload[1..]) {
                            Ok(()) => tracing::debug!("applied WAL entry"),
                            Err(e) => tracing::warn!(error = %e, "failed to apply WAL entry"),
                        }
                    }
                    0x03 => {
                        batch_done = true;
                        tracing::debug!("batch complete");
                    }
                    other => {
                        tracing::warn!(msg_type = other, "unknown message type");
                    }
                }
            }
        }

        if let Some(ref path) = status_file {
            let count: i64 = db
                .query_one("SELECT COUNT(*) FROM sync_test", ())
                .unwrap_or(-1);
            let _ = std::fs::write(path, count.to_string());
            tracing::info!(count, "wrote status file");
        }

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// Write a request: the writer's epoch and the point in that writer's
/// number space the reader wants from.
async fn write_request(
    stream: &mut TcpStream,
    writer_epoch: u64,
    from_lsn: u64,
) -> Result<(), std::io::Error> {
    stream.write_all(&writer_epoch.to_le_bytes()).await?;
    stream.write_all(&from_lsn.to_le_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

/// Read the writers a peer holds, and the cut it holds of each.
///
/// The peer answers with a `0x04` frame: the count, and then the epoch and
/// the cut for each writer.
async fn read_held_writers(stream: &mut TcpStream) -> Result<Vec<(u64, u64)>, std::io::Error> {
    let len = match read_u32(stream).await {
        Some(l) => l as usize,
        None => return Ok(Vec::new()),
    };
    if len == 0 || len > 16 * 1024 * 1024 {
        return Ok(Vec::new());
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).await?;
    if payload[0] != 0x04 {
        return Ok(Vec::new());
    }
    let mut off = 1;
    if payload.len() < off + 4 {
        return Ok(Vec::new());
    }
    let count = u32::from_be_bytes(payload[off..off + 4].try_into().unwrap()) as usize;
    off += 4;
    let mut writers = Vec::with_capacity(count);
    for _ in 0..count {
        if payload.len() < off + 16 {
            break;
        }
        let epoch = u64::from_le_bytes(payload[off..off + 8].try_into().unwrap());
        let cut = u64::from_le_bytes(payload[off + 8..off + 16].try_into().unwrap());
        off += 16;
        writers.push((epoch, cut));
    }
    // The answer to a "which writers do you hold" request ends with the
    // end-of-batch frame, and that frame is not the reader's to leave in
    // the stream: it would be read as the end of the batch that follows.
    if let Some(len) = read_u32(stream).await {
        if len > 0 && len <= 16 * 1024 * 1024 {
            let mut end = vec![0u8; len as usize];
            stream.read_exact(&mut end).await?;
        }
    }
    Ok(writers)
}

async fn read_u32(stream: &mut TcpStream) -> Option<u32> {
    let mut buf = [0u8; 4];
    match stream.read_exact(&mut buf).await {
        Ok(_) => Some(u32::from_be_bytes(buf)),
        Err(_) => None,
    }
}

async fn write_frame(stream: &mut TcpStream, data: &[u8]) -> Result<(), std::io::Error> {
    let len = data.len() as u32;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(data).await?;
    stream.flush().await?;
    Ok(())
}
