//! `SyncSessionManager` — the orchestrator that ties all sync modules together.
//!
//! Per the E2E test plan (`docs/e2e/2026-06-23-stoolap-data-sync-e2e-test-plan.md`),
//! L3+ tests require a session manager that owns:
//! - [`WalTailStreamer`] — writer-side WAL-tail fan-out
//! - [`SegmentIndexer`] — snapshot segment lookup and regeneration
//! - [`MissionKeyRing`] — per-mission AEAD + HMAC keys
//! - [`ReplayCacheManager`] — per-peer envelope dedup
//! - Per-peer [`Peer`] lifecycle state machines
//!
//! The `SyncSessionManager` is the single entry point for the cipherocto sync
//! engine. It is generic over `DatabaseSyncAdapter` (the trait boundary per
//! RFC-0862).

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::adapter::DatabaseSyncAdapter;
use crate::config::{SyncConfig, SyncRole};
use crate::error::SyncError;
use crate::identity::{SyncNodeId, SyncPeerId};
use crate::keyring::{KeyRing, MissionKeyRing};
use crate::lsn::LsnTracker;
use crate::replay_cache::ReplayCacheManager;
use crate::segment::SegmentIndexer;
use crate::state::{Peer, SyncLifecycle, TransitionTrigger};
use crate::stream::{RateLimiter, WalTailStreamer};
use crate::types::{Lsn, WriterState};

/// Per-peer session state tracked by the manager.
///
/// Combines the lifecycle [`Peer`] state machine with the LSN watermark
/// and replay cache for a single remote peer.
#[derive(Debug)]
pub struct PeerSession {
    /// The lifecycle state machine (Init → Connecting → … → Terminated).
    pub peer: Peer,
    /// LSN watermark tracker for this peer.
    pub lsn_tracker: LsnTracker,
    /// Replay cache for this peer (envelope dedup).
    pub replay_cache: crate::replay_cache::ReplayCache,
    /// PoRelay trust score (0-10,000 range from `relay_score_to_trust_factor()`).
    /// `None` = not yet known (peer hasn't been scored by PoRelay).
    /// Set by the network layer when the peer registers in the TrustRegistry.
    pub relay_score: Option<u64>,
    /// The writer this peer's session is bound to.
    ///
    /// The peer serves that writer's entries, and the reader's statement
    /// about what it holds is a statement about that writer. `None` means
    /// the peer has not delivered an entry yet, so the session is not bound
    /// to a writer.
    ///
    /// See RFC-0978 §The requirements, R17.
    pub writer_epoch: Option<crate::types::WriterEpoch>,
    /// The writers the peer says it holds, and what it holds of each.
    ///
    /// The peer states this for itself; the reader keeps it so that it can
    /// ask that peer for a writer's entries — a peer that holds another
    /// writer's entries serves them under that writer's epoch, and a reader
    /// that does not know the peer holds it would never ask.
    ///
    /// See RFC-0978 §The requirements, R14.
    pub held_writers: Vec<WriterState>,
}

/// The sync session manager.
///
/// Orchestrates the per-peer lifecycle, WAL-tail streaming, snapshot segment
/// handling, and anti-entropy for a single sync session. This is the struct
/// that the cipherocto sync engine instantiates and drives.
///
/// # Concurrency
///
/// All mutable state is behind `parking_lot::Mutex`. The manager is `Send + Sync`
/// (suitable for `Arc<SyncSessionManager>`). The cipherocto async runtime
/// (`tokio`) wraps every method call at the boundary via `tokio::task::spawn_blocking`.
pub struct SyncSessionManager {
    /// The database adapter (trait object, per RFC-0862).
    adapter: Arc<dyn DatabaseSyncAdapter>,
    /// The session configuration.
    config: SyncConfig,
    /// The local node's derived identity.
    node_id: SyncNodeId,
    /// The writer-side WAL-tail streamer.
    streamer: WalTailStreamer,
    /// The snapshot segment indexer.
    segment_indexer: SegmentIndexer,
    /// The per-mission key ring (AEAD + HMAC).
    keyring: Arc<MissionKeyRing>,
    /// Per-peer replay caches.
    replay_caches: Mutex<ReplayCacheManager>,
    /// Per-peer session state (lifecycle + LSN watermark).
    peers: Mutex<HashMap<SyncPeerId, PeerSession>>,
    /// The peer that **established** each writer, by writer epoch.
    ///
    /// An applied entry is bound to the session that established it, and the
    /// binding is to the peer that first delivered that writer's entries. A
    /// peer that delivers the same writer's entries later does not take the
    /// binding over: the state the reader holds of that writer was
    /// established by the peer that first delivered it, and a reader that
    /// let a later peer take it over would be saying that a state it holds
    /// was established by whoever spoke last.
    ///
    /// See RFC-0978 §The requirements, R19.
    writer_owners: Mutex<HashMap<crate::types::WriterEpoch, SyncPeerId>>,
    /// The advertised watermarks this node has recorded, when admissible.
    ///
    /// The gate compares what this node **holds** of a writer against where
    /// the writer **says** it is, and this is the second number. It is recorded
    /// only when admissible (RFC-0978 R29): the writer is real, the sender is
    /// the writer, and the chunk claims the writer's own tip. An inadmissible
    /// one is not recorded at all, because recording a number in the wrong
    /// space can promote a behind node to level.
    ///
    /// See RFC-0977's Rule F7 and mission `0977c`.
    advertisements: Arc<crate::advertisement::AdvertisementStore>,
    /// The observer notified after rows are applied, when one is registered.
    ///
    /// `None` means no composition root registered one. The session does not
    /// require an observer: a session that replicates rows is complete without
    /// one, and an obligation that belongs to a Layer C crate is not this
    /// crate's to demand.
    ///
    /// See [`crate::observer`].
    applied_rows_observer: Mutex<Option<crate::observer::AppliedRowsObserverHandle>>,
}

impl SyncSessionManager {
    /// Create a new `SyncSessionManager` from an adapter and config.
    ///
    /// Derives the local `SyncNodeId` from `config.public_key` and
    /// `config.mission_id`. Constructs the `WalTailStreamer` and
    /// `SegmentIndexer` from the adapter. Derives the `MissionKeyRing`
    /// from a caller-supplied `mission_root_key`.
    pub fn new(
        adapter: Arc<dyn DatabaseSyncAdapter>,
        config: SyncConfig,
        mission_root_key: &[u8; 32],
    ) -> Result<Self, SyncError> {
        // Validate role (per RFC-0862 §4.1, G8).
        match config.role {
            SyncRole::Replicator | SyncRole::Observer => {}
        }

        let node_id = SyncNodeId::derive(&config.public_key, &config.mission_id);
        let keyring = Arc::new(MissionKeyRing::derive(mission_root_key, config.mission_id));
        let streamer = WalTailStreamer::new(adapter.clone());
        let segment_indexer = SegmentIndexer::new(adapter.clone());
        let writer_owners: Mutex<HashMap<crate::types::WriterEpoch, SyncPeerId>> =
            Mutex::new(HashMap::new());
        // The advertisement record, persisted when the configuration names a
        // path. A record that cannot be read is **refused**: a node that cannot
        // read its own record must not start with no memory of it, because that
        // would turn a corrupt file into a fail-open gate.
        let advertisements = match config.advertisement_path.as_ref() {
            Some(path) => Arc::new(
                crate::advertisement::AdvertisementStore::open(path).map_err(|error| {
                    SyncError::BackendNotReady(format!(
                        "the advertisement record at {} could not be read: {error}",
                        path.display()
                    ))
                })?,
            ),
            None => Arc::new(crate::advertisement::AdvertisementStore::new()),
        };

        // The substrate authenticates the entries it serves and the entries
        // it applies, with the transport's session key — this tree's mission
        // `transport_key`. The transport holds the key; the substrate has to
        // hold it too, because a reader that cannot verify an entry must
        // refuse it rather than apply it unverified.
        //
        // See RFC-0978 §The requirements, R15.
        adapter.set_integrity_key(*keyring.transport_key())?;

        Ok(Self {
            adapter,
            config,
            node_id,
            streamer,
            segment_indexer,
            keyring,
            replay_caches: Mutex::new(ReplayCacheManager::new()),
            peers: Mutex::new(HashMap::new()),
            writer_owners,
            advertisements,
            applied_rows_observer: Mutex::new(None),
        })
    }

    /// Register the observer notified after this session applies rows.
    ///
    /// A composition root calls this once, with an observer that discharges
    /// whatever obligations attach to the rows this node holds. Registering a
    /// second observer **replaces** the first: two observers would mean two
    /// roots with two ideas of what the node owes, which is the failure mode
    /// the composition root exists to prevent.
    pub fn set_applied_rows_observer(&self, observer: crate::observer::AppliedRowsObserverHandle) {
        *self.applied_rows_observer.lock() = Some(observer);
    }

    /// Whether an applied-rows observer is registered.
    #[must_use]
    pub fn has_applied_rows_observer(&self) -> bool {
        self.applied_rows_observer.lock().is_some()
    }

    /// Return the local `SyncNodeId`.
    pub fn node_id(&self) -> SyncNodeId {
        self.node_id
    }

    /// Return a reference to the session config.
    pub fn config(&self) -> &SyncConfig {
        &self.config
    }

    /// Return a reference to the key ring.
    pub fn keyring(&self) -> &Arc<MissionKeyRing> {
        &self.keyring
    }

    /// Return a reference to the adapter.
    pub fn adapter(&self) -> &Arc<dyn DatabaseSyncAdapter> {
        &self.adapter
    }

    /// Return a reference to the WAL-tail streamer.
    pub fn streamer(&self) -> &WalTailStreamer {
        &self.streamer
    }

    /// Return a reference to the segment indexer.
    pub fn segment_indexer(&self) -> &SegmentIndexer {
        &self.segment_indexer
    }

    // ── Peer lifecycle management ──────────────────────────────────────

    /// Register a new remote peer and subscribe it to the WAL-tail streamer.
    ///
    /// Transitions the peer through `Init → Connecting` (via
    /// `LocalConfigMatched`). The peer starts in the `Init` state; the
    /// cipherocto sync engine drives further transitions via
    /// [`transition_peer`].
    pub fn subscribe_peer(&self, peer_id: SyncPeerId) -> Result<(), SyncError> {
        let mut peer = Peer::new(peer_id);
        peer.transition(
            SyncLifecycle::Connecting,
            TransitionTrigger::LocalConfigMatched,
        )?;

        let rate_limiter =
            RateLimiter::new(self.config.rate_limit_per_sec, self.config.rate_limit_burst);
        self.streamer.subscribe(peer_id, rate_limiter);

        let session = PeerSession {
            peer,
            lsn_tracker: LsnTracker::new(),
            replay_cache: crate::replay_cache::ReplayCache::default(),
            relay_score: None,
            writer_epoch: None,
            held_writers: Vec::new(),
        };
        self.peers.lock().insert(peer_id, session);
        Ok(())
    }

    /// Unregister a remote peer and unsubscribe it from the WAL-tail streamer.
    pub fn unsubscribe_peer(&self, peer_id: &SyncPeerId) {
        self.streamer.unsubscribe(peer_id);
        self.peers.lock().remove(peer_id);
    }

    /// Transition a peer's lifecycle state.
    ///
    /// The cipherocto sync engine calls this when a peer's connection state
    /// changes (e.g., TLS handshake completed, signature verified, heartbeat
    /// timeout). The transition MUST be valid per the RFC-0862 transition
    /// table (checked by [`Peer::transition`]).
    pub fn transition_peer(
        &self,
        peer_id: SyncPeerId,
        to: SyncLifecycle,
        trigger: TransitionTrigger,
    ) -> Result<SyncLifecycle, SyncError> {
        let mut peers = self.peers.lock();
        let session = peers
            .get_mut(&peer_id)
            .ok_or(SyncError::UnknownPeer(peer_id.0))?;
        session.peer.transition(to, trigger)
    }

    /// Return the current lifecycle state of a peer.
    pub fn peer_state(&self, peer_id: SyncPeerId) -> Option<SyncLifecycle> {
        self.peers.lock().get(&peer_id).map(|s| s.peer.state)
    }

    /// Return the number of currently subscribed peers.
    pub fn peer_count(&self) -> usize {
        self.peers.lock().len()
    }

    // ── Writer-side operations ─────────────────────────────────────────

    /// Called by the writer's `record_commit` hook after a successful commit.
    ///
    /// Advances the streamer's LSN counter and fans out a `WalTailChunk` to
    /// all subscribed peers (rate-limited, backpressure-aware).
    pub fn on_commit(&self, txn_id: u64, from_lsn: Lsn, to_lsn: Lsn) -> Result<(), SyncError> {
        self.streamer.on_commit(txn_id, from_lsn, to_lsn)
    }

    /// Set the pause flag on the streamer (backpressure).
    ///
    /// When `paused = true`, the writer skips fan-out in `on_commit`; the
    /// LSN counter still advances. When `paused = false`, normal fan-out
    /// resumes.
    pub fn set_paused(&self, paused: bool) {
        self.streamer.set_paused(paused);
    }

    /// Return the current writer LSN.
    pub fn current_lsn(&self) -> Lsn {
        self.streamer.current_lsn()
    }

    // ── Reader-side operations ─────────────────────────────────────────

    /// Apply a `WalTailChunk` received from the writer.
    ///
    /// For each WAL entry in the chunk:
    /// 1. Check the replay cache (skip if already applied).
    /// 2. Call `adapter.apply_wal_entry(entry)`.
    /// 3. Insert the envelope_id into the replay cache.
    ///
    /// The entry's integrity check is verified by the substrate, which is
    /// where the entry's format is known. An entry that does not verify is
    /// **refused**, and the refusal stops the batch: the applied prefix ends
    /// exactly at the failure and the reader's watermark sits at that
    /// boundary. The transport does not parse the entry's bytes, so it cannot
    /// check the entry itself, and a CRC it computed would say less about a
    /// changed header than the substrate's keyed check does.
    ///
    /// Returns the number of entries successfully applied.
    ///
    /// See RFC-0978 §The requirements, R11 and R15.
    pub fn apply_wal_tail(
        &self,
        peer_id: SyncPeerId,
        chunk: &crate::envelope::WalTailChunk,
    ) -> Result<u32, SyncError> {
        let mut applied = 0u32;
        let mut caches = self.replay_caches.lock();
        let cache = caches.cache_for(peer_id);
        for entry in &chunk.entries {
            // Derive an envelope_id from the entry bytes (BLAKE3 for determinism).
            let envelope_id = blake3_hash(entry);
            if cache.contains(&envelope_id) {
                continue;
            }
            // The transport does not parse the entry's bytes. The entry's
            // integrity check lives with the entry and is verified by the
            // substrate, which is where the entry's format is known — and
            // the check is cryptographic, so it says more than a CRC ever
            // could about an entry whose header was changed on the way.
            //
            // A failure here is the substrate's refusal, and it stops the
            // batch: the applied prefix ends exactly at the failure, and the
            // reader's watermark sits at that boundary.
            //
            // See RFC-0978 §The requirements, R11 and R15.
            // The peer is part of the apply: the reader's window is keyed by
            // the writer's epoch **and** the peer that established it, and
            // the substrate is where that window is.
            //
            // See RFC-0978 §The requirements, R19 and R24.
            match self.adapter.apply_wal_entry_from(&peer_id, entry) {
                Ok(()) => {}
                // An entry the reader can **never** apply is not a failure of
                // the batch: the substrate records the position as permanently
                // inapplicable and consumes it, so the writer's run is not held
                // open over it (R27, and R30 for a node-local table). Stopping
                // the batch here would be the opposite of what those rules
                // require — a writer whose registry carries its own node-local
                // tracker rows could never deliver anything behind them.
                //
                // The entry is remembered as consumed, so a re-sent chunk does
                // not ask the substrate to answer the same question again.
                //
                // See RFC-0978 §The requirements, R27 and R30.
                Err(SyncError::EntryInapplicable { .. }) => {
                    cache.insert(envelope_id, 0);
                    continue;
                }
                Err(error) => return Err(error),
            }
            cache.insert(envelope_id, 0); // timestamp not critical for dedup
            applied += 1;
            // The peer that **establishes** a writer is the one that first
            // delivers its entries. The record is made after the apply
            // succeeded: an entry that was refused is not one the reader
            // holds, and a peer that named an epoch it never delivered
            // must not be able to fill the map with epochs it does not
            // serve.
            //
            // See RFC-0978 §The requirements, R19.
            self.writer_owners
                .lock()
                .entry(chunk.writer_epoch)
                .or_insert(peer_id);
        }

        // The advertisement, if this chunk carries one. `is_last` is the named
        // writer's own tip, and only the writer may set it — so a relay's chunk
        // and an empty-hold echo carry entries and no advertisement, and the
        // refusal is the ordinary outcome rather than an error.
        //
        // The sender must be the peer that established the writer: a watermark
        // from a peer that does not serve that writer is not that writer's
        // watermark.
        //
        // See RFC-0978 §The requirements, R29.
        let is_own_writer = self
            .adapter
            .own_writer()?
            .is_some_and(|own| own.writer_epoch == chunk.writer_epoch);
        let owner_is_the_writer =
            is_own_writer || self.writer_owner(chunk.writer_epoch) == Some(peer_id);
        let _ = self.advertisements.record(
            chunk.writer_epoch,
            crate::types::WriterLsn::from_writers_own_watermark(chunk.to_lsn),
            peer_id,
            is_own_writer,
            chunk.is_last && owner_is_the_writer,
            crate::advertisement::now_ms(),
        );

        // The chunk names the writer the entries belong to, and the session
        // binds the peer to that writer: the peer is the one that serves it,
        // and the reader's statement about what it holds is a statement
        // about **that** writer.
        //
        // The binding is what makes the statement per peer. A reader that
        // replicates two writers holds two cuts, and a statement that named
        // neither of them — or named the wrong one for the peer it was made
        // to — would tell a peer "you are behind" when it is not, or "you
        // are caught up" when it is not.
        //
        // See RFC-0978 §The requirements, R17 and R19.
        if let Some(session) = self.peers.lock().get_mut(&peer_id) {
            session.writer_epoch = Some(chunk.writer_epoch);
        }

        // The rows are applied; an obligation that attaches to what this node
        // **holds** is discharged here, and only when something was applied —
        // a chunk that changed nothing gives an observer nothing to look at.
        //
        // The observer's failure is surfaced as an error on this call, and the
        // rows stay applied: refusing the apply would misstate what this node
        // holds. The observer handle is cloned out from under the lock so an
        // observer that calls back into the session cannot deadlock it.
        if applied > 0 {
            let observer = self.applied_rows_observer.lock().clone();
            if let Some(observer) = observer {
                observer
                    .on_rows_applied()
                    .map_err(|reason| SyncError::ReaderStateUnavailable { reason })?;
            }
        }

        Ok(applied)
    }

    /// The peer that established a writer: the peer whose session first
    /// delivered that writer's entries.
    ///
    /// An applied entry is bound to the session that established it, and the
    /// chain runs from the entry — which carries the writer's epoch — to the
    /// peer that established the writer, and from there to the authenticated
    /// session that peer holds. A reader that holds a writer's state can
    /// therefore say which peer's session established it.
    ///
    /// `None` means the reader holds nothing of that writer: no peer has
    /// delivered its entries.
    ///
    /// See RFC-0978 §The requirements, R19.
    pub fn writer_owner(&self, writer_epoch: crate::types::WriterEpoch) -> Option<SyncPeerId> {
        self.writer_owners.lock().get(&writer_epoch).copied()
    }

    /// The advertisement recorded for a writer, if one was admissible.
    ///
    /// `None` means this node has no admissible statement of where that writer
    /// is — which is not the same as the writer being at zero. A node that
    /// cannot compare answers `Unknown`, and `Unknown` is never authoritative.
    ///
    /// See RFC-0978 §The requirements, R29, and RFC-0977's Rule F7.
    #[must_use]
    pub fn advertisement(
        &self,
        writer_epoch: crate::types::WriterEpoch,
    ) -> Option<crate::advertisement::Advertisement> {
        self.advertisements.get(writer_epoch)
    }

    /// The advertisement record this session records into.
    ///
    /// A freshness source is built over this: `HeldStateFreshness::with_advertisements`
    /// compares what the substrate says this node holds against what this record
    /// says the writer advertised, and the two numbers are in the writer's own
    /// number space on both sides.
    ///
    /// See RFC-0977's Rule F7 and mission `0977c`.
    #[must_use]
    pub fn advertisements(&self) -> Arc<crate::advertisement::AdvertisementStore> {
        Arc::clone(&self.advertisements)
    }

    /// How long a recorded advertisement may be trusted, when the
    /// configuration says.
    ///
    /// `None` means an advertisement never expires. A freshness source built
    /// with [`crate::freshness::for_session`] honours this, so a caller cannot
    /// compose the gate correctly and the expiry incorrectly.
    ///
    /// See mission `0977c`.
    #[must_use]
    pub fn advertisement_max_age_ms(&self) -> Option<u64> {
        self.config.advertisement_max_age_ms
    }

    /// Retire a writer epoch: the writer rotated, and this node observed it.
    ///
    /// The epoch can never be recorded again, and that survives a restart.
    ///
    /// See RFC-0978 §The requirements, R23 and R29.
    pub fn retire_writer_epoch(
        &self,
        writer_epoch: crate::types::WriterEpoch,
    ) -> Result<(), SyncError> {
        self.advertisements.retire(writer_epoch).map_err(|error| {
            SyncError::BackendNotReady(format!(
                "the advertisement record could not be written: {error}"
            ))
        })
    }

    /// The reader's statement of what it holds **of the writer this peer
    /// serves**.
    ///
    /// The statement is the substrate's own claim — the writer LSN the
    /// reader holds, and whether it holds the writer's state or only a cut
    /// of it — read for the writer this peer's session is bound to.
    ///
    /// `None` means the reader holds nothing to state for this peer: the
    /// peer has not delivered an entry yet, so the session is not bound to a
    /// writer and there is no writer to state a cut of.
    ///
    /// The statement is made **in the peer's session**, for the peer that
    /// established it: a statement about one peer is not a statement about
    /// another, and it is not a claim about the reader's local log either.
    ///
    /// See RFC-0978 §The requirements, R17.
    pub fn peer_held_state(&self, peer_id: SyncPeerId) -> Result<Option<WriterState>, SyncError> {
        let epoch = {
            let peers = self.peers.lock();
            match peers.get(&peer_id) {
                Some(session) => session.writer_epoch,
                None => return Ok(None),
            }
        };
        let Some(writer_epoch) = epoch else {
            return Ok(None);
        };
        self.adapter.held_writer_state(writer_epoch)
    }

    /// The reader's statement to a peer: what it holds of the writer that
    /// peer serves.
    ///
    /// The statement is **per peer**, and it is made in that peer's session:
    /// the peer the statement is made to is the peer whose session bound the
    /// reader to that writer, and the statement is the substrate's own claim
    /// about that writer — the writer LSN the reader holds, and whether it
    /// holds the writer's state there or only a cut of it.
    ///
    /// The two claims travel together. A reader that reported only the cut
    /// would let a peer read it as completeness, when a hole above the cut
    /// means the reader's state is torn.
    ///
    /// `None` means there is nothing to state: the peer has delivered
    /// nothing yet, so the session is not bound to a writer and there is no
    /// writer to state a cut of.
    ///
    /// See RFC-0978 §The requirements, R10 and R17.
    pub fn build_lsn_ack(
        &self,
        peer_id: SyncPeerId,
        applied_lsn: Lsn,
    ) -> Result<Option<crate::envelope::LsnAck>, SyncError> {
        let Some(state) = self.peer_held_state(peer_id)? else {
            return Ok(None);
        };
        Ok(Some(crate::envelope::LsnAck {
            applied_lsn,
            writer_epoch: state.writer_epoch,
            held_writer_lsn: state.held_lsn,
            holds_state: state.holds_state,
        }))
    }

    /// Handle an LSN acknowledgment from a reader.
    ///
    /// Advances the per-peer LSN watermark in the streamer. Validates
    /// monotonicity (rejects LSN regression).
    pub fn on_lsn_ack(&self, peer_id: SyncPeerId, applied_lsn: Lsn) -> Result<(), SyncError> {
        self.streamer.on_lsn_ack(peer_id, applied_lsn)
    }

    // ── The statement of which writers this node holds (RFC-0978 R14) ──

    /// This node's statement of which writers it holds.
    ///
    /// The statement is the substrate's own claim, one per writer: the
    /// writer's epoch, the cut this node holds of it, and whether that hold
    /// is the writer's **state** or only a **cut** of it.
    ///
    /// A node that relays another writer's entries holds that writer as well
    /// as its own, and a peer that has to ask this node for the other
    /// writer's entries needs to know that it is there.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    pub fn build_held_writers(&self) -> Result<crate::envelope::HeldWriters, SyncError> {
        Ok(crate::envelope::HeldWriters {
            writers: self.adapter.held_writers()?,
        })
    }

    /// Record the statement a peer made about the writers it holds.
    ///
    /// The peer states this for itself, and the reader keeps it in that
    /// peer's session: the statement is **per peer**, and a reader that
    /// mixed two peers' statements would be asking the wrong peer for a
    /// writer's entries.
    ///
    /// See RFC-0978 §The requirements, R14.
    pub fn on_held_writers(
        &self,
        peer_id: SyncPeerId,
        writers: Vec<WriterState>,
    ) -> Result<(), SyncError> {
        let mut peers = self.peers.lock();
        let session = peers
            .get_mut(&peer_id)
            .ok_or(SyncError::UnknownPeer(peer_id.0))?;
        session.held_writers = writers;
        Ok(())
    }

    /// The writers a peer says it holds, and what it holds of each.
    pub fn peer_held_writers(&self, peer_id: SyncPeerId) -> Vec<WriterState> {
        self.peers
            .lock()
            .get(&peer_id)
            .map(|session| session.held_writers.clone())
            .unwrap_or_default()
    }

    /// The peer that holds a writer, if this node knows of one.
    ///
    /// A peer that states that it holds a writer is a peer that can serve
    /// that writer's entries.
    pub fn peer_holding_writer(
        &self,
        writer_epoch: crate::types::WriterEpoch,
    ) -> Option<SyncPeerId> {
        let peers = self.peers.lock();
        peers
            .iter()
            .find(|(_, session)| {
                session
                    .held_writers
                    .iter()
                    .any(|writer| writer.writer_epoch == writer_epoch)
            })
            .map(|(peer_id, _)| *peer_id)
    }

    // ── Snapshot segment operations ────────────────────────────────────

    /// Handle a `SegmentRequest` from a reader.
    ///
    /// Delegates to the [`SegmentIndexer`], which reads the segment via the
    /// adapter and packages it as a [`SyncSegment`](crate::segment::SyncSegment).
    pub async fn handle_segment_request(
        &self,
        table_id: crate::types::TableId,
        segment_index: crate::types::SegmentIndex,
        expected_root: [u8; 32],
    ) -> Result<crate::segment::SegmentLookupResult, SyncError> {
        self.segment_indexer
            .handle_segment_request(table_id, segment_index, expected_root)
            .await
    }

    /// Request a snapshot regeneration for a table.
    pub async fn regenerate_snapshot(
        &self,
        table_id: crate::types::TableId,
    ) -> Result<crate::segment::SegmentLookupResult, SyncError> {
        self.segment_indexer.regenerate_snapshot(table_id).await
    }

    // ── Anti-entropy summary ───────────────────────────────────────────

    /// Build a `SyncSummary` for a table (writer-side).
    ///
    /// Takes pre-computed `SegmentMetadata` and produces the signed summary
    /// with HMAC binding to the local node.
    pub fn build_summary(
        &self,
        table_id: crate::types::TableId,
        segments: Vec<crate::summary::SegmentMetadata>,
    ) -> Result<crate::summary::SyncSummary, SyncError> {
        use crate::summary::MerkleSegmentTree;

        let tree = MerkleSegmentTree::from_segments(&segments);
        let root = tree.root();
        let segment_count = segments.len() as u32;
        // The watermark the summary carries is the node's **own writer's**
        // watermark, in the writer's own number space — the space a reader's
        // hold is stated in. It used to be the adapter's file LSN, which is a
        // different counter: a node that relays another writer's entries takes
        // slots in it, so the two could not be compared and a behind node
        // could read as level.
        //
        // A node that is not a writer has no watermark to advertise, and says
        // so with zero. Zero is never a writer's position, so a summary that
        // carries it is a summary that carries no advertisement.
        //
        // See RFC-0978 §The requirements, R29.
        let lsn_watermark = match self.adapter.own_writer()? {
            Some(own) => own.writer_lsn,
            None => 0,
        };

        // Build the summary body for HMAC binding.
        let mut body = Vec::with_capacity(4 + 4 + 32 + 8);
        body.extend_from_slice(&table_id.to_le_bytes());
        body.extend_from_slice(&segment_count.to_le_bytes());
        body.extend_from_slice(&root);
        body.extend_from_slice(&lsn_watermark.to_le_bytes());

        let node_id = self.node_id();
        let hmac = self.keyring.summary_hmac(&body, node_id.as_bytes());

        Ok(crate::summary::SyncSummary {
            table_id,
            segment_count,
            segment_root: root,
            lsn_watermark,
            hmac,
        })
    }

    // ── Heartbeat / error queue ────────────────────────────────────────

    /// Drain the streamer's per-txn error queue and return affected peers.
    ///
    /// The cipherocto sync engine calls this periodically (every 100ms) to
    /// demote peers that have experienced commit errors.
    pub fn drain_error_queue(&self) -> Vec<(SyncPeerId, SyncError)> {
        self.streamer.drain_error_queue()
    }

    /// Check whether any peer has exceeded the heartbeat timeout.
    ///
    /// Returns the list of peers that should be transitioned to `Suspect`.
    /// The cipherocto sync engine drives the actual transition via
    /// [`transition_peer`].
    pub fn check_heartbeat_timeouts(&self, now_unix_secs: u64) -> Vec<SyncPeerId> {
        let suspect_threshold =
            self.config.heartbeat_interval_secs * self.config.suspect_multiplier;
        let peers = self.peers.lock();
        peers
            .iter()
            .filter(|(_, session)| {
                session.peer.state == SyncLifecycle::Streaming
                    && session.peer.last_heartbeat_unix > 0
                    && now_unix_secs.saturating_sub(session.peer.last_heartbeat_unix)
                        > suspect_threshold
            })
            .map(|(peer_id, _)| *peer_id)
            .collect()
    }

    /// Record a heartbeat from a peer (updates `last_heartbeat_unix`).
    pub fn record_heartbeat(&self, peer_id: SyncPeerId, now_unix_secs: u64) {
        if let Some(session) = self.peers.lock().get_mut(&peer_id) {
            session.peer.last_heartbeat_unix = now_unix_secs;
        }
    }

    // ── Convenience: reader-side apply from peer ───────────────────────

    /// Convenience method: build a `WalTailRequest` for catch-up from a given LSN.
    ///
    /// The cipherocto sync engine sends this to the writer after a reconnect.
    /// The writer responds with a `WalTailChunk` via [`handle_wal_tail_request`].
    ///
    /// The request names the **writer** whose entries are asked for, and the
    /// range is in that writer's number space. A writer epoch of **zero**
    /// means "the writer you are": the reader asks for the serving side's own
    /// writer, and the chunk that comes back names it.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    pub fn request_wal_tail_from(
        &self,
        writer_epoch: crate::types::WriterEpoch,
        from_lsn: Lsn,
    ) -> Result<crate::envelope::WalTailRequest, SyncError> {
        if from_lsn == 0 {
            return Err(SyncError::InvalidLsnRange { from: 0, to: 0 });
        }
        Ok(crate::envelope::WalTailRequest {
            from_lsn,
            writer_epoch,
        })
    }

    // ── Periodic orchestration (tick) ──────────────────────────────────

    /// Periodic tick: check peer health, detect timeouts, return actions.
    ///
    /// The cipherocto sync engine calls this every N seconds (configurable).
    /// Returns a list of [`TickAction`]s that the engine should execute
    /// (e.g., transition a peer to Suspect, send a SummaryRequest).
    pub fn tick(&self, now_unix_secs: u64) -> Vec<TickAction> {
        let mut actions = Vec::new();
        let peers = self.peers.lock();

        for (peer_id, session) in peers.iter() {
            match session.peer.state {
                SyncLifecycle::Streaming => {
                    // Check heartbeat timeout
                    let suspect_threshold =
                        self.config.heartbeat_interval_secs * self.config.suspect_multiplier;
                    if session.peer.last_heartbeat_unix > 0
                        && now_unix_secs.saturating_sub(session.peer.last_heartbeat_unix)
                            > suspect_threshold
                    {
                        actions.push(TickAction::TransitionToSuspect(*peer_id));
                    }
                }
                SyncLifecycle::Suspect => {
                    // Transition to Reconnecting after a brief delay
                    // (the caller handles the actual reconnection attempt)
                    actions.push(TickAction::TransitionToReconnecting(*peer_id));
                }
                SyncLifecycle::Reconnecting => {
                    // Attempt reconnection
                    actions.push(TickAction::AttemptReconnect(*peer_id));
                }
                _ => {}
            }
        }

        actions
    }

    /// Select peers for anti-entropy gossip using DRS-adapted scoring.
    ///
    /// Returns the best N peers based on composite score (per RFC-0856 §6.1):
    /// 1. **Freshness** (LSN delta): peers with lower LSN are better catch-up targets
    /// 2. **Liveness** (peer state): Streaming > Connecting > Suspect
    /// 3. **Reliability** (heartbeat recency): recent heartbeat = more reliable
    /// 4. **Diversity** (node_id prefix): prefer diverse peers to avoid correlated failures
    ///
    /// Weights are governance-controlled (default: freshness=400k, liveness=300k,
    /// reliability=200k, diversity=100k). All arithmetic is u64 saturating.
    pub fn select_gossip_peers(&self, max_peers: usize) -> Vec<SyncPeerId> {
        use crate::scoring::{self, ScoringWeights};

        let peers = self.peers.lock();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Compute local LSN for freshness normalization
        let local_lsn = self.streamer.current_lsn();

        let weights = ScoringWeights::balanced();

        let mut candidates: Vec<(SyncPeerId, u64, [u8; 4])> = peers
            .iter()
            .filter(|(_, session)| {
                // Only select peers that are active or recently connected
                matches!(
                    session.peer.state,
                    SyncLifecycle::Streaming
                        | SyncLifecycle::Connecting
                        | SyncLifecycle::Authenticating
                )
            })
            .map(|(peer_id, session)| {
                let score = scoring::compute_score(
                    session.lsn_tracker.watermark(),
                    local_lsn,
                    session.peer.state,
                    session.peer.last_heartbeat_unix,
                    now,
                    session.relay_score,
                    &weights,
                );
                let prefix: [u8; 4] = peer_id.0[0..4].try_into().unwrap_or([0; 4]);
                (*peer_id, score, prefix)
            })
            .collect();

        // Sort by score descending (higher = better), tie-break by node_id ascending
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0 .0.cmp(&b.0 .0)));

        // Deduplicate by node_id prefix (diversity enforcement)
        let mut selected = Vec::new();
        let mut seen_prefixes = std::collections::HashSet::new();
        for (peer_id, _score, prefix) in &candidates {
            if seen_prefixes.insert(*prefix) {
                selected.push(*peer_id);
                if selected.len() >= max_peers {
                    break;
                }
            }
        }

        selected
    }

    /// Return the current LSN watermark for a peer.
    pub fn peer_lsn_watermark(&self, peer_id: SyncPeerId) -> Option<Lsn> {
        self.peers
            .lock()
            .get(&peer_id)
            .map(|s| s.lsn_tracker.watermark())
    }

    /// Update the PoRelay trust score for a peer.
    ///
    /// The network layer calls this when a peer's trust score changes
    /// (e.g., after a PoRelay scoring round). The score is the output of
    /// `relay_score_to_trust_factor()` from `octo-network/src/porelay/score.rs`
    /// (0-10,000 range).
    ///
    /// `None` means the peer hasn't been scored yet (default).
    pub fn update_relay_score(&self, peer_id: SyncPeerId, score: u64) {
        if let Some(session) = self.peers.lock().get_mut(&peer_id) {
            session.relay_score = Some(score);
        }
    }

    /// Return the PoRelay trust score for a peer.
    ///
    /// Returns `None` if the peer hasn't been scored yet.
    pub fn peer_relay_score(&self, peer_id: SyncPeerId) -> Option<u64> {
        self.peers.lock().get(&peer_id).and_then(|s| s.relay_score)
    }

    /// Return the list of all subscribed peers and their states.
    pub fn peer_states(&self) -> Vec<(SyncPeerId, SyncLifecycle)> {
        self.peers
            .lock()
            .iter()
            .map(|(id, session)| (*id, session.peer.state))
            .collect()
    }
}

/// Actions returned by [`SyncSessionManager::tick`].
///
/// The cipherocto sync engine executes these actions (e.g., transition
/// peers, send requests) based on the periodic health check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickAction {
    /// Transition a peer to Suspect (heartbeat timeout).
    TransitionToSuspect(SyncPeerId),
    /// Transition a peer from Suspect to Reconnecting.
    TransitionToReconnecting(SyncPeerId),
    /// Attempt to reconnect to a peer in Reconnecting state.
    AttemptReconnect(SyncPeerId),
}

/// BLAKE3-256 hash helper for deriving envelope IDs.
fn blake3_hash(data: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(data);
    *hasher.finalize().as_bytes()
}

/// Validate the CRC32 checksum of a WAL V2 entry.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::MockAdapter;

    fn sample_mission_root_key() -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = i as u8;
        }
        k
    }

    fn sample_config(role: SyncRole) -> SyncConfig {
        let mut mission_id = [0u8; 32];
        mission_id[0] = 0xAB;
        SyncConfig::new(mission_id, role, vec![0x01; 32])
    }

    fn make_manager(role: SyncRole) -> (SyncSessionManager, Arc<MockAdapter>) {
        let config = sample_config(role);
        let mission_id = config.mission_id;
        let node_id = SyncNodeId::derive(&config.public_key, &mission_id);
        let adapter = Arc::new(MockAdapter::new(mission_id, *node_id.as_bytes()));
        let mgr =
            SyncSessionManager::new(adapter.clone(), config, &sample_mission_root_key()).unwrap();
        (mgr, adapter)
    }

    /// An observer is notified after a chunk that applied something, and a
    /// chunk that applied nothing gives it nothing to look at.
    #[test]
    fn an_applied_rows_observer_is_notified_only_when_rows_were_applied() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct Counting(AtomicUsize);
        impl crate::observer::AppliedRowsObserver for Counting {
            fn on_rows_applied(&self) -> Result<(), String> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }

        let (mgr, _adapter) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([0x11u8; 32]);
        mgr.subscribe_peer(peer).unwrap();

        let observer = Arc::new(Counting(AtomicUsize::new(0)));
        mgr.set_applied_rows_observer(observer.clone());
        assert!(mgr.has_applied_rows_observer());

        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(peer, &chunk).unwrap();
        assert_eq!(
            observer.0.load(Ordering::SeqCst),
            1,
            "an apply that changed what this node holds must notify the observer"
        );

        // The same chunk again: every entry is in the replay cache, so nothing
        // was applied and there is nothing new for the observer to look at.
        mgr.apply_wal_tail(peer, &chunk).unwrap();
        assert_eq!(
            observer.0.load(Ordering::SeqCst),
            1,
            "a chunk that applied nothing must not notify the observer"
        );
    }

    /// An observer that fails makes the apply call fail, and the rows stay
    /// applied. A node that cannot discharge an obligation about the rows it
    /// holds must not look as though it did.
    #[test]
    fn an_observer_that_fails_surfaces_on_the_apply() {
        struct Failing;
        impl crate::observer::AppliedRowsObserver for Failing {
            fn on_rows_applied(&self) -> Result<(), String> {
                Err("the rows could not be classified".to_owned())
            }
        }

        let (mgr, _adapter) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([0x12u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.set_applied_rows_observer(Arc::new(Failing));

        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        let error = mgr
            .apply_wal_tail(peer, &chunk)
            .expect_err("a failing observer must surface on the apply");
        assert!(
            matches!(error, SyncError::ReaderStateUnavailable { .. }),
            "the refusal must name the reader's state, got {error:?}"
        );
    }

    #[test]
    fn new_manager_succeeds_for_valid_roles() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        assert_eq!(mgr.config().role, SyncRole::Replicator);
    }

    /// The chunk names the writer, and the session binds the peer to it.
    ///
    /// The reader's statement of what it holds is a statement about a
    /// **writer**, and the peer that serves that writer is the one the
    /// statement is made to. Without the binding, a reader that replicates
    /// two writers would have no way to say which of its two cuts belongs
    /// to the peer it is talking to.
    ///
    /// See RFC-0978 §The requirements, R17 and R19.
    #[test]
    fn the_session_binds_the_peer_to_the_writer_the_chunk_names() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([0x11u8; 32]);
        mgr.subscribe_peer(peer).unwrap();

        // Before the peer has delivered anything, there is no writer to
        // state a cut of.
        assert_eq!(mgr.peer_held_state(peer).unwrap(), None);

        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(peer, &chunk).unwrap();

        // The peer is bound to the writer the chunk named, and the statement
        // is the substrate's own claim about that writer.
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        let statement = mgr.peer_held_state(peer).unwrap().expect("a statement");
        assert_eq!(statement.writer_epoch, 7);
        assert_eq!(statement.held_lsn, 42);
        assert!(statement.holds_state);
    }

    /// The statement is per peer: two peers are two sessions, and the
    /// statement made in one is not the statement made in the other.
    ///
    /// See RFC-0978 §The requirements, R17.
    #[test]
    fn the_statement_is_made_for_the_peer_whose_session_established_it() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        let peer_a = SyncPeerId([0x11u8; 32]);
        let peer_b = SyncPeerId([0x22u8; 32]);
        mgr.subscribe_peer(peer_a).unwrap();
        mgr.subscribe_peer(peer_b).unwrap();

        // Peer A's session delivered writer 7's entries.
        let chunk_a = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(peer_a, &chunk_a).unwrap();

        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });

        // Peer A has a statement; peer B's session has delivered nothing,
        // so it has no writer to state a cut of.
        assert!(mgr.peer_held_state(peer_a).unwrap().is_some());
        assert_eq!(mgr.peer_held_state(peer_b).unwrap(), None);
    }

    /// The peer that first delivered a writer's entries is the peer the
    /// reader's state of that writer is bound to.
    ///
    /// An applied entry is bound to the session that established it, and the
    /// chain runs from the entry — which carries the writer's epoch — to the
    /// peer that established the writer, and from there to the authenticated
    /// session that peer holds.
    ///
    /// A peer that delivers the same writer's entries later does **not**
    /// take the binding over: the state the reader holds of that writer was
    /// established by the peer that first delivered it, and a reader that
    /// let a later peer take it over would be saying that a state it holds
    /// was established by whoever spoke last.
    ///
    /// See RFC-0978 §The requirements, R19.
    #[test]
    fn the_state_of_a_writer_is_bound_to_the_peer_that_established_it() {
        let (mgr, _adapter) = make_manager(SyncRole::Replicator);
        let first_peer = SyncPeerId([0x11u8; 32]);
        let second_peer = SyncPeerId([0x22u8; 32]);
        mgr.subscribe_peer(first_peer).unwrap();
        mgr.subscribe_peer(second_peer).unwrap();

        // Nothing has been delivered: the reader holds nothing of any
        // writer.
        assert_eq!(mgr.writer_owner(7), None);

        // The first peer to deliver a writer's entries establishes it.
        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(first_peer, &chunk).unwrap();
        assert_eq!(mgr.writer_owner(7), Some(first_peer));

        // A peer that delivers the same writer's entries later does not take
        // the binding over.
        let again = crate::envelope::WalTailChunk {
            from_lsn: 2,
            to_lsn: 2,
            writer_epoch: 7,
            entries: vec![b"entry2".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(second_peer, &again).unwrap();
        assert_eq!(
            mgr.writer_owner(7),
            Some(first_peer),
            "the state was established by the peer that first delivered it"
        );

        // And a different writer is a different binding.
        let other = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 9,
            entries: vec![b"entry3".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(second_peer, &other).unwrap();
        assert_eq!(mgr.writer_owner(9), Some(second_peer));
    }

    /// The reader's statement names the writer's cut, not the reader's own
    /// LSN.
    ///
    /// The reader holds rows from several writers, and only the reader knows
    /// which of the writer's LSNs it has applied as a contiguous run. A
    /// writer that believed it had caught a reader up, when the reader holds
    /// a cut below a hole, would stop serving entries the reader still needs.
    ///
    /// See RFC-0978 §The requirements, R10 and R17.
    #[test]
    fn the_statement_names_the_writers_cut_and_says_whether_it_is_a_state() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([0x11u8; 32]);
        mgr.subscribe_peer(peer).unwrap();

        // Nothing has been delivered: there is no writer to state a cut of.
        assert_eq!(mgr.build_lsn_ack(peer, 5).unwrap(), None);

        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        mgr.apply_wal_tail(peer, &chunk).unwrap();

        // The reader holds the writer's state: the cut is the writer LSN and
        // the hold is unbroken.
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        let ack = mgr
            .build_lsn_ack(peer, 5)
            .unwrap()
            .expect("the statement must be made");
        assert_eq!(ack.applied_lsn, 5, "the reader's own LSN travels too");
        assert_eq!(ack.writer_epoch, 7);
        assert_eq!(ack.held_writer_lsn, 42);
        assert!(ack.holds_state);

        // And a reader with a hole says so: it holds a cut, not the state.
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 40,
            holds_state: false,
        });
        let ack = mgr
            .build_lsn_ack(peer, 5)
            .unwrap()
            .expect("the statement must be made");
        assert_eq!(ack.held_writer_lsn, 40);
        assert!(
            !ack.holds_state,
            "a reader that holds a cut must not read as completeness"
        );
    }

    /// The session hands the substrate the key the entries are authenticated
    /// with.
    ///
    /// The transport holds the key and the substrate has to hold it too: the
    /// check that travels with an entry is verified by whoever applies it,
    /// and a reader that cannot verify must refuse the entry rather than
    /// apply it unverified.
    ///
    /// See RFC-0978 §The requirements, R15.
    #[test]
    fn the_session_hands_the_substrate_the_session_key() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        assert_eq!(
            adapter.integrity_key(),
            Some(*mgr.keyring().transport_key()),
            "the substrate must hold the transport's session key"
        );
    }

    #[test]
    fn subscribe_and_unsubscribe_peer() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        assert_eq!(mgr.peer_count(), 1);
        assert_eq!(mgr.peer_state(peer), Some(SyncLifecycle::Connecting));
        mgr.unsubscribe_peer(&peer);
        assert_eq!(mgr.peer_count(), 0);
    }

    #[test]
    fn transition_peer_streaming() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Authenticating,
            TransitionTrigger::TlsHandshakeComplete,
        )
        .unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Streaming,
            TransitionTrigger::SignatureValid,
        )
        .unwrap();
        assert_eq!(mgr.peer_state(peer), Some(SyncLifecycle::Streaming));
    }

    #[test]
    fn transition_unknown_peer_errors() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([99u8; 32]);
        let err = mgr
            .transition_peer(
                peer,
                SyncLifecycle::Streaming,
                TransitionTrigger::SignatureValid,
            )
            .unwrap_err();
        assert!(matches!(err, SyncError::UnknownPeer(_)));
    }

    #[test]
    fn on_commit_advances_lsn() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        assert_eq!(mgr.current_lsn(), 0);
        mgr.on_commit(1, 1, 10).unwrap();
        assert_eq!(mgr.current_lsn(), 10);
    }

    #[test]
    fn apply_wal_tail_deduplicates() {
        let (mgr, _adapter) = make_manager(SyncRole::Observer);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();

        let chunk = crate::envelope::WalTailChunk {
            from_lsn: 1,
            to_lsn: 1,
            writer_epoch: 7,
            entries: vec![b"entry1".to_vec()],
            is_last: true,
        };
        let applied = mgr.apply_wal_tail(peer, &chunk).unwrap();
        assert_eq!(applied, 1);
        // Apply same chunk again — dedup should skip.
        let applied2 = mgr.apply_wal_tail(peer, &chunk).unwrap();
        assert_eq!(applied2, 0);
    }

    #[test]
    fn build_summary_produces_hmac() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let segments = vec![crate::summary::SegmentMetadata {
            segment_index: 0,
            payload_hash: [1u8; 32],
            lsn_watermark: 10,
            byte_size: 1024,
        }];
        let summary = mgr.build_summary(42, segments).unwrap();
        assert_eq!(summary.table_id, 42);
        assert_eq!(summary.segment_count, 1);
        assert_ne!(summary.hmac, [0u8; 32]);
    }

    #[test]
    fn on_lsn_ack_advances_tracker() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.on_lsn_ack(peer, 100).unwrap();
    }

    #[test]
    fn check_heartbeat_timeouts_empty_when_no_peers() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let timeouts = mgr.check_heartbeat_timeouts(1000);
        assert!(timeouts.is_empty());
    }

    #[test]
    fn check_heartbeat_timeouts_detects_stale_peer() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        // Transition to Streaming.
        mgr.transition_peer(
            peer,
            SyncLifecycle::Authenticating,
            TransitionTrigger::TlsHandshakeComplete,
        )
        .unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Streaming,
            TransitionTrigger::SignatureValid,
        )
        .unwrap();
        // Record heartbeat at t=100.
        mgr.record_heartbeat(peer, 100);
        // At t=120 (> 10s threshold), the peer should be detected as stale.
        let timeouts = mgr.check_heartbeat_timeouts(120);
        assert!(timeouts.contains(&peer));
    }

    /// The request names the writer it asks for.
    ///
    /// The entries the reader wants live in the **writer's** number space,
    /// and the serving side may not be the writer — so the request names the
    /// writer and not only a range. Zero means "the writer you are": the
    /// reader that does not know the writer's epoch yet asks for the serving
    /// side's own writer, and the chunk that comes back names it.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    #[test]
    fn the_request_names_the_writer_it_asks_for() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let request = mgr.request_wal_tail_from(42, 7).unwrap();
        assert_eq!(request.from_lsn, 7);
        assert_eq!(request.writer_epoch, 42);
        // And the request for the writer you are names no writer in
        // particular.
        let own = mgr.request_wal_tail_from(0, 1).unwrap();
        assert_eq!(own.writer_epoch, 0);
    }

    /// The session remembers the writers a peer says it holds.
    ///
    /// A node that holds another writer's entries serves them under that
    /// writer's epoch, and a reader that does not know the peer holds it
    /// would never ask. The statement is **per peer**: it belongs to that
    /// peer's session, and a reader that mixed two peers' statements would
    /// be asking the wrong peer.
    ///
    /// See RFC-0978 §The requirements, R14.
    #[test]
    fn the_session_remembers_the_writers_a_peer_says_it_holds() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([0x11u8; 32]);
        let other = SyncPeerId([0x22u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.subscribe_peer(other).unwrap();

        mgr.on_held_writers(
            peer,
            vec![WriterState {
                writer_epoch: 42,
                held_lsn: 100,
                holds_state: true,
            }],
        )
        .unwrap();

        let held = mgr.peer_held_writers(peer);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].writer_epoch, 42);
        assert_eq!(held[0].held_lsn, 100);
        assert!(held[0].holds_state);
        // The other peer said nothing, so it holds nothing that is known.
        assert!(mgr.peer_held_writers(other).is_empty());
        // And the peer that holds the writer is the one that said it does.
        assert_eq!(mgr.peer_holding_writer(42), Some(peer));
    }

    /// The node states the writers it holds.
    ///
    /// The statement is the substrate's own claim, and it is made to the
    /// peers that may have to ask this node for a writer's entries.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    #[test]
    fn the_node_states_the_writers_it_holds() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 50,
            holds_state: true,
        });
        let statement = mgr.build_held_writers().unwrap();
        assert_eq!(statement.writers.len(), 1);
        assert_eq!(statement.writers[0].writer_epoch, 7);
        assert_eq!(statement.writers[0].held_lsn, 50);
        // And it travels on the wire.
        let decoded = crate::envelope::HeldWriters::decode(&statement.encode()).unwrap();
        assert_eq!(decoded, statement);
    }

    #[test]
    fn request_wal_tail_from_rejects_zero() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let err = mgr.request_wal_tail_from(0, 0).unwrap_err();
        assert!(matches!(err, SyncError::InvalidLsnRange { .. }));
    }

    #[test]
    fn drain_error_queue_returns_empty_initially() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let errors = mgr.drain_error_queue();
        assert!(errors.is_empty());
    }

    #[test]
    fn node_id_matches_derivation() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let config = mgr.config();
        let expected = SyncNodeId::derive(&config.public_key, &config.mission_id);
        assert_eq!(mgr.node_id(), expected);
    }

    #[test]
    fn set_paused_propagates_to_adapter() {
        let (mgr, adapter) = make_manager(SyncRole::Replicator);
        assert!(!adapter.is_paused());
        mgr.set_paused(true);
        assert!(adapter.is_paused());
        mgr.set_paused(false);
        assert!(!adapter.is_paused());
    }

    #[test]
    fn tick_returns_suspect_for_stale_peer() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Authenticating,
            TransitionTrigger::TlsHandshakeComplete,
        )
        .unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Streaming,
            TransitionTrigger::SignatureValid,
        )
        .unwrap();
        // Record heartbeat at t=100
        mgr.record_heartbeat(peer, 100);
        // Tick at t=120 (> 10s suspect threshold)
        let actions = mgr.tick(120);
        assert!(actions.contains(&TickAction::TransitionToSuspect(peer)));
    }

    #[test]
    fn tick_returns_empty_for_healthy_peers() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer = SyncPeerId([3u8; 32]);
        mgr.subscribe_peer(peer).unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Authenticating,
            TransitionTrigger::TlsHandshakeComplete,
        )
        .unwrap();
        mgr.transition_peer(
            peer,
            SyncLifecycle::Streaming,
            TransitionTrigger::SignatureValid,
        )
        .unwrap();
        // Record heartbeat at t=100
        mgr.record_heartbeat(peer, 100);
        // Tick at t=105 (< 10s suspect threshold)
        let actions = mgr.tick(105);
        assert!(actions.is_empty());
    }

    #[test]
    fn select_gossip_peers_returns_streaming_peers() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer1 = SyncPeerId([3u8; 32]);
        let peer2 = SyncPeerId([4u8; 32]);
        mgr.subscribe_peer(peer1).unwrap();
        mgr.subscribe_peer(peer2).unwrap();
        // Transition both to Streaming
        for peer in &[peer1, peer2] {
            mgr.transition_peer(
                *peer,
                SyncLifecycle::Authenticating,
                TransitionTrigger::TlsHandshakeComplete,
            )
            .unwrap();
            mgr.transition_peer(
                *peer,
                SyncLifecycle::Streaming,
                TransitionTrigger::SignatureValid,
            )
            .unwrap();
        }
        let selected = mgr.select_gossip_peers(5);
        assert!(selected.contains(&peer1));
        assert!(selected.contains(&peer2));
    }

    #[test]
    fn peer_states_returns_all_peers() {
        let (mgr, _) = make_manager(SyncRole::Replicator);
        let peer1 = SyncPeerId([3u8; 32]);
        let peer2 = SyncPeerId([4u8; 32]);
        mgr.subscribe_peer(peer1).unwrap();
        mgr.subscribe_peer(peer2).unwrap();
        let states = mgr.peer_states();
        assert_eq!(states.len(), 2);
    }
}
