//! DGP ↔ sync engine integration.
//!
//! Provides [`SyncDgpHandler`] (implements [`SyncHandler`] for the sync engine)
//! and [`SyncNetworkBridge`] (routes inbound DGP objects and packages outbound
//! sync envelopes).
//!
//! # Usage
//!
//! ```text
//! // 1. Create the handler (receives sync events from DGP)
//! let handler = SyncDgpHandler::new(session_manager.clone());
//!
//! // 2. Create the bridge (routes DGP ↔ sync)
//! let bridge = SyncNetworkBridge::new(mission_id, handler);
//!
//! // 3. Inbound: when a DGP SnapshotFragment arrives
//! bridge.on_dgp_object(subtype, peer_id, payload);
//!
//! // 4. Outbound: when the sync engine wants to send
//! let fragment = bridge.prepare_outbound(subtype, peer_id, payload);
//! // ... wrap fragment into GossipObject and broadcast via DGP
//! ```

use std::collections::VecDeque;
use std::sync::Arc;

use octo_sync::dgp_bridge::SyncHandler;
use octo_sync::envelope::WalTailChunk;
use octo_sync::identity::SyncPeerId;
use octo_sync::session::SyncSessionManager;

use crate::dgp::domain::{GossipDomainId, GossipScope};

/// DGP object type for sync snapshots (matches `GossipObjectType::SnapshotFragment = 0x0008`).
pub const SYNC_SNAPSHOT_OBJECT_TYPE: u16 = 0x0008;

/// The sync engine's DGP handler.
///
/// Implements [`SyncHandler`] so that DGP-delivered `SnapshotFragment`
/// envelopes are routed to the sync engine. Each callback receives the
/// raw payload bytes — the sync engine is responsible for decoding.
///
/// # Bounded inbound queues (Round 2 review C12)
///
/// `inbound_summaries` and `inbound_segments` were previously unbounded
/// `Vec`s behind a `parking_lot::Mutex`. A slow consumer (or a misbehaving
/// peer flooding the libp2p mesh) could grow RSS without bound. Both are
/// now `VecDeque` rings of `MAX_INBOUND_QUEUE` entries with explicit
/// FIFO eviction: when the queue is full, the oldest entry is dropped.
/// `inbound_wal_tails` stays as a `Vec` because `on_wal_tail` immediately
/// applies (it does not accumulate). The `MAX_INBOUND_QUEUE` cap protects
/// against OOM without changing consumer semantics — `drain_inbound()`
/// returns what's in the queue at the moment of call (which can be
/// strictly less than the offered rate under sustained overflow).
///
/// # Thread Safety
///
/// All methods are `&&self` (the handler is shared via `Arc`). The underlying
/// `SyncSessionManager` uses `parking_lot::Mutex` internally.
const MAX_INBOUND_QUEUE: usize = 4096;

pub struct SyncDgpHandler {
    session: Arc<SyncSessionManager>,
    /// Inbound summary responses received from peers (bounded FIFO ring).
    inbound_summaries: parking_lot::Mutex<VecDeque<([u8; 32], Vec<u8>)>>,
    /// Inbound segment responses received from peers (bounded FIFO ring).
    inbound_segments: parking_lot::Mutex<VecDeque<([u8; 32], Vec<u8>)>>,
    /// Inbound WAL tail responses received from peers
    /// (not accumulated — `on_wal_tail` applies immediately).
    inbound_wal_tails: parking_lot::Mutex<Vec<([u8; 32], Vec<u8>)>>,
}

impl SyncDgpHandler {
    /// Create a new handler wrapping the given session manager.
    pub fn new(session: Arc<SyncSessionManager>) -> Self {
        Self {
            session,
            inbound_summaries: parking_lot::Mutex::new(VecDeque::new()),
            inbound_segments: parking_lot::Mutex::new(VecDeque::new()),
            inbound_wal_tails: parking_lot::Mutex::new(Vec::new()),
        }
    }

    /// Push to a bounded FIFO ring. When the queue is at `MAX_INBOUND_QUEUE`,
    /// the oldest entry is evicted (`pop_front`) before pushing the new one.
    /// Returns `true` if an eviction occurred (for ops-telemetry hooks; the
    /// current impls don't surface this; reserved for future Prometheus
    /// counter).
    fn push_bounded(queue: &mut VecDeque<([u8; 32], Vec<u8>)>, item: ([u8; 32], Vec<u8>)) -> bool {
        let evicted = if queue.len() >= MAX_INBOUND_QUEUE {
            queue.pop_front();
            true
        } else {
            false
        };
        queue.push_back(item);
        evicted
    }

    /// Return a reference to the underlying session manager.
    pub fn session(&self) -> &Arc<SyncSessionManager> {
        &self.session
    }

    /// Drain all inbound events (for testing/metrics).
    #[allow(clippy::type_complexity)]
    pub fn drain_inbound(
        &self,
    ) -> (
        Vec<([u8; 32], Vec<u8>)>,
        Vec<([u8; 32], Vec<u8>)>,
        Vec<([u8; 32], Vec<u8>)>,
    ) {
        let summaries: Vec<_> = self.inbound_summaries.lock().drain(..).collect();
        let segments: Vec<_> = self.inbound_segments.lock().drain(..).collect();
        let wal_tails: Vec<_> = self.inbound_wal_tails.lock().drain(..).collect();
        (summaries, segments, wal_tails)
    }
}

impl SyncHandler for SyncDgpHandler {
    fn on_summary(&self, peer_id: [u8; 32], payload: Vec<u8>) {
        // Decode the SummaryResponse and store for the sync engine to compare.
        // The sync engine uses summaries for anti-entropy: comparing remote
        // summaries against local state to determine which segments to request.
        match octo_sync::envelope::SummaryResponse::decode(&payload) {
            Ok(response) => {
                // Log for diagnostics; store raw bytes for drain_inbound.
                tracing::debug!(
                    peer = ?peer_id,
                    writer_lsn = response.writer_lsn,
                    summary_count = response.summaries.len(),
                    "decoded SummaryResponse"
                );
                Self::push_bounded(&mut self.inbound_summaries.lock(), (peer_id, payload));
            }
            Err(e) => {
                // Decode failure — store raw bytes anyway for diagnostics.
                tracing::warn!(
                    peer = ?peer_id,
                    error = %e,
                    "failed to decode SummaryResponse, storing raw bytes"
                );
                Self::push_bounded(&mut self.inbound_summaries.lock(), (peer_id, payload));
            }
        }
    }

    fn on_segment(&self, peer_id: [u8; 32], payload: Vec<u8>) {
        // Store the raw segment payload for the sync engine to process.
        // The sync engine's SegmentIndexer handles segment validation
        // (BLAKE3 root check, CRC32, LZ4 decompression) and database writes.
        tracing::debug!(
            peer = ?peer_id,
            payload_len = payload.len(),
            "received segment response"
        );
        Self::push_bounded(&mut self.inbound_segments.lock(), (peer_id, payload));
    }

    fn on_wal_tail(&self, peer_id: [u8; 32], payload: Vec<u8>) {
        // Decode the WalTailChunk and apply entries to the local database.
        // This is the core sync path: remote WAL entries → local database.
        match WalTailChunk::decode(&payload) {
            Ok(chunk) => {
                let sync_peer = SyncPeerId(peer_id);
                match self.session.apply_wal_tail(sync_peer, &chunk) {
                    Ok(applied) => {
                        tracing::debug!(
                            peer = ?peer_id,
                            from_lsn = chunk.from_lsn,
                            to_lsn = chunk.to_lsn,
                            entries = chunk.entries.len(),
                            applied,
                            "applied WAL tail chunk"
                        );
                    }
                    Err(e) => {
                        tracing::warn!(
                            peer = ?peer_id,
                            error = %e,
                            "failed to apply WAL tail chunk"
                        );
                        // Store raw bytes as fallback for drain_inbound.
                        self.inbound_wal_tails.lock().push((peer_id, payload));
                    }
                }
            }
            Err(e) => {
                tracing::warn!(
                    peer = ?peer_id,
                    error = %e,
                    "failed to decode WalTailChunk"
                );
                // Store raw bytes for diagnostics.
                self.inbound_wal_tails.lock().push((peer_id, payload));
            }
        }
    }

    fn on_held_writers(&self, peer_id: [u8; 32], payload: Vec<u8>) {
        // The peer states which writers it holds. The statement goes into
        // that peer's session, so that the reader knows which peer can serve
        // a writer's entries — a node that holds another writer's entries
        // serves them under that writer's epoch, and a reader that did not
        // know would never ask it.
        //
        // See RFC-0978 §The requirements, R14.
        match octo_sync::envelope::HeldWriters::decode(&payload) {
            Ok(statement) => {
                let sync_peer = SyncPeerId(peer_id);
                match self
                    .session
                    .on_held_writers(sync_peer, statement.writers.clone())
                {
                    Ok(()) => {
                        tracing::debug!(
                            peer = ?peer_id,
                            writers = statement.writers.len(),
                            "recorded the peer's held writers"
                        );
                    }
                    Err(e) => {
                        tracing::warn!(
                            peer = ?peer_id,
                            error = %e,
                            "failed to record the peer's held writers"
                        );
                    }
                }
            }
            Err(e) => {
                tracing::warn!(
                    peer = ?peer_id,
                    error = %e,
                    "failed to decode HeldWriters"
                );
            }
        }
    }
}

/// The sync ↔ DGP network bridge.
///
/// Provides the integration point between the DGP transport layer and the
/// sync engine. Manages:
/// - Inbound routing: DGP objects → sync engine
/// - Outbound packaging: sync engine → DGP `GossipObject`
/// - Domain ID computation for sync-specific gossip domains
pub struct SyncNetworkBridge {
    /// The DGP handler that receives inbound events.
    handler: Arc<SyncDgpHandler>,
    /// The mission ID for domain routing.
    mission_id: [u8; 32],
    /// Logical timestamp counter for outbound objects.
    timestamp: parking_lot::Mutex<u64>,
}

impl SyncNetworkBridge {
    /// Create a new bridge.
    pub fn new(mission_id: [u8; 32], handler: Arc<SyncDgpHandler>) -> Self {
        Self {
            handler,
            mission_id,
            timestamp: parking_lot::Mutex::new(0),
        }
    }

    /// Handle an inbound DGP SnapshotFragment object.
    ///
    /// Routes to the sync engine's handler based on the envelope subtype.
    /// Subtypes 0xA0-0xC2 are in the Sync envelope range per RFC-0862.
    pub fn on_dgp_object(
        &self,
        subtype: u8,
        peer_id: [u8; 32],
        payload: Vec<u8>,
    ) -> Result<(), octo_sync::error::SyncError> {
        let fragment = octo_sync::dgp_bridge::GossipSnapshotFragment::new(
            subtype,
            peer_id,
            self.mission_id,
            payload,
        );
        self.handler.session().adapter().current_lsn()?; // validate adapter is alive

        let bridge = octo_sync::dgp_bridge::DgpSyncBridge::new(
            self.mission_id,
            self.handler.clone() as Arc<dyn SyncHandler>,
        );
        bridge.dispatch(&fragment)
    }

    /// Prepare an outbound sync envelope for DGP broadcast.
    ///
    /// Returns the fragment metadata needed to construct a `GossipObject`:
    /// - `object_type`: Always `0x0008` (SnapshotFragment)
    /// - `domain_id`: Computed from mission_id
    /// - `payload`: The raw sync envelope bytes
    /// - `logical_timestamp`: Monotonically increasing
    pub fn prepare_outbound(
        &self,
        subtype: u8,
        peer_id: [u8; 32],
        payload: Vec<u8>,
    ) -> SyncOutboundEnvelope {
        let ts = {
            let mut t = self.timestamp.lock();
            *t += 1;
            *t
        };

        SyncOutboundEnvelope {
            object_type: SYNC_SNAPSHOT_OBJECT_TYPE,
            subtype,
            domain_id: GossipDomainId::new(1, self.mission_id, GossipScope::MISSION),
            logical_timestamp: ts,
            peer_id,
            payload,
        }
    }

    /// Return a reference to the handler.
    pub fn handler(&self) -> &Arc<SyncDgpHandler> {
        &self.handler
    }
}

/// An outbound sync envelope ready for DGP broadcast.
///
/// The caller wraps this into a `GossipObject` and sends it via the DGP layer.
#[derive(Debug, Clone)]
pub struct SyncOutboundEnvelope {
    /// The DGP object type (always `0x0008`).
    pub object_type: u16,
    /// The sync envelope subtype.
    pub subtype: u8,
    /// The DGP domain for this sync object.
    pub domain_id: GossipDomainId,
    /// Monotonically increasing logical timestamp.
    pub logical_timestamp: u64,
    /// The target peer (for directed mode) or broadcast origin.
    pub peer_id: [u8; 32],
    /// The raw payload bytes.
    pub payload: Vec<u8>,
}

/// Compute the DGP domain ID for a sync mission.
///
/// Sync objects use `GossipScope::MISSION` so they are scoped to the
/// mission's gossip domain. The network_id is hardcoded to 1 (CipherOcto
/// mainnet); testnet/devnet override this.
pub fn compute_sync_domain_id(mission_id: &[u8; 32], network_id: u32) -> GossipDomainId {
    GossipDomainId::new(network_id, *mission_id, GossipScope::MISSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_sync::config::{SyncConfig, SyncRole};
    use octo_sync::test_util::MockAdapter;

    fn make_handler_and_bridge() -> (Arc<SyncDgpHandler>, SyncNetworkBridge) {
        let mut mission_id = [0u8; 32];
        mission_id[0] = 0xCD;
        let config = SyncConfig::new(mission_id, SyncRole::Replicator, vec![0x10; 32]);
        let adapter = Arc::new(MockAdapter::new(mission_id, [0x11; 32]));
        let session = SyncSessionManager::new(
            adapter as Arc<dyn octo_sync::adapter::DatabaseSyncAdapter>,
            config,
            &[0x42u8; 32],
        )
        .unwrap();
        let handler = Arc::new(SyncDgpHandler::new(Arc::new(session)));
        let bridge = SyncNetworkBridge::new(mission_id, handler.clone());
        (handler, bridge)
    }

    #[test]
    fn bridge_routes_summary_response() {
        let (handler, bridge) = make_handler_and_bridge();
        bridge.on_dgp_object(0xA1, [2u8; 32], vec![0xAA]).unwrap();
        let (summaries, segments, wal_tails) = handler.drain_inbound();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].0, [2u8; 32]);
        assert_eq!(summaries[0].1, vec![0xAA]);
        assert!(segments.is_empty());
        assert!(wal_tails.is_empty());
    }

    #[test]
    fn bridge_routes_segment_response() {
        let (handler, bridge) = make_handler_and_bridge();
        bridge
            .on_dgp_object(0xA3, [3u8; 32], vec![0xBB, 0xCC])
            .unwrap();
        let (summaries, segments, wal_tails) = handler.drain_inbound();
        assert!(summaries.is_empty());
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].1, vec![0xBB, 0xCC]);
        assert!(wal_tails.is_empty());
    }

    #[test]
    fn bridge_routes_wal_tail_response() {
        let (handler, bridge) = make_handler_and_bridge();
        bridge.on_dgp_object(0xB1, [4u8; 32], vec![0xDD]).unwrap();
        let (summaries, segments, wal_tails) = handler.drain_inbound();
        assert!(summaries.is_empty());
        assert!(segments.is_empty());
        assert_eq!(wal_tails.len(), 1);
    }

    #[test]
    fn on_wal_tail_decodes_and_applies() {
        use octo_sync::envelope::WalTailChunk;

        let (handler, bridge) = make_handler_and_bridge();

        // Encode a valid WalTailChunk with one entry
        let chunk = WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"test-wal-entry".to_vec()],
            is_last: true,
        };
        let encoded = chunk.encode();

        // Send through the bridge — should decode and apply via session
        bridge.on_dgp_object(0xB1, [5u8; 32], encoded).unwrap();

        // The handler should NOT store raw bytes (decode succeeded, apply succeeded)
        let (summaries, segments, wal_tails) = handler.drain_inbound();
        assert!(summaries.is_empty());
        assert!(segments.is_empty());
        assert!(
            wal_tails.is_empty(),
            "wal_tails should be empty after successful decode+apply"
        );

        // Verify the adapter received the entry (MockAdapter tracks applied entries)
        // The MockAdapter stores entries; verify by checking the session accepted the
        // apply call without error (the LSN only advances on the writer side).
        // The key assertion is that drain_inbound is EMPTY — meaning the handler
        // decoded, applied, and did NOT fall back to storing raw bytes.
    }

    #[test]
    fn on_wal_tail_decode_failure_stores_raw() {
        let (handler, bridge) = make_handler_and_bridge();

        // Send garbage bytes — decode fails, raw bytes stored for diagnostics
        bridge
            .on_dgp_object(0xB1, [6u8; 32], vec![0xFF, 0xFE])
            .unwrap();

        let (_summaries, _segments, wal_tails) = handler.drain_inbound();
        assert_eq!(wal_tails.len(), 1, "raw bytes stored on decode failure");
        assert_eq!(wal_tails[0].1, vec![0xFF, 0xFE]);
    }

    #[test]
    fn on_summary_decodes_and_stores() {
        use octo_sync::envelope::SummaryResponse;

        let (handler, bridge) = make_handler_and_bridge();

        // Encode a valid SummaryResponse
        let response = SummaryResponse {
            writer_lsn: 42,
            summaries: vec![octo_sync::summary::SyncSummary {
                table_id: 1,
                segment_count: 3,
                segment_root: [0xAAu8; 32],
                lsn_watermark: 40,
                hmac: [0xBBu8; 32],
            }],
        };
        let encoded = response.encode();

        bridge.on_dgp_object(0xA1, [7u8; 32], encoded).unwrap();

        let (summaries, segments, wal_tails) = handler.drain_inbound();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].0, [7u8; 32]);
        assert!(segments.is_empty());
        assert!(wal_tails.is_empty());
    }

    #[test]
    fn bridge_rejects_unknown_subtype() {
        let (_, bridge) = make_handler_and_bridge();
        let err = bridge.on_dgp_object(0x99, [2u8; 32], vec![]).unwrap_err();
        assert!(matches!(
            err,
            octo_sync::error::SyncError::UnknownEnvelopeSubtype(0x99)
        ));
    }

    #[test]
    fn prepare_outbound_increments_timestamp() {
        let (_, bridge) = make_handler_and_bridge();
        let e1 = bridge.prepare_outbound(0xA1, [1u8; 32], vec![]);
        let e2 = bridge.prepare_outbound(0xA1, [1u8; 32], vec![]);
        assert_eq!(e1.object_type, SYNC_SNAPSHOT_OBJECT_TYPE);
        assert_eq!(e1.logical_timestamp, 1);
        assert_eq!(e2.logical_timestamp, 2);
    }

    #[test]
    fn compute_sync_domain_id_deterministic() {
        let mission = [0xAB; 32];
        let d1 = compute_sync_domain_id(&mission, 1);
        let d2 = compute_sync_domain_id(&mission, 1);
        assert_eq!(d1, d2);
        assert_eq!(d1.scope, GossipScope::MISSION);
    }

    #[test]
    fn compute_sync_domain_id_different_networks() {
        let mission = [0xAB; 32];
        let d1 = compute_sync_domain_id(&mission, 1);
        let d2 = compute_sync_domain_id(&mission, 2);
        assert_ne!(d1, d2);
    }
}
