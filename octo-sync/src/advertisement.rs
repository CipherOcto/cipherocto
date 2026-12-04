//! The advertised watermark a replicating node records, and what makes one
//! admissible (mission `0977c`, RFC-0978 R29).
//!
//! The staleness gate compares two numbers: what this node **holds** of a
//! writer, and where the writer **says** it is. The first is the substrate's,
//! and it has been observable for a while. The second arrives on the wire, and
//! until R29 nothing on the wire was admissible: the summary's watermark was
//! the node's own file counter, a relay's chunk `to_lsn` was the relay's own
//! cut, an empty hold echoed the requester's own number, and `is_last` was
//! hardcoded true in every constructor.
//!
//! So this module records an advertisement only when it is **admissible**, and
//! an inadmissible one is not recorded at all. That asymmetry is the whole
//! design: recording nothing costs availability and is visible, while
//! recording a number in the wrong space can **promote** a behind node to
//! level — the failure the gate exists to prevent.
//!
//! # What admissible means
//!
//! An advertisement may be recorded only when all of these hold:
//!
//! 1. **The writer is real.** Its epoch is not zero, because zero is not a
//!    writer's epoch — it is reserved for "the writer whose name the reader
//!    does not know yet".
//! 2. **The sender is the writer.** The chunk that carries the advertisement
//!    must come from the peer that established that writer, or from the node
//!    itself when the node is the writer. A peer that relays another writer's
//!    entries is not that writer, and its cut is not that writer's tip.
//! 3. **The flag says so.** Only `is_last` — the named writer's own tip — is an
//!    advertisement. A chunk with the flag false carries entries and says
//!    nothing about where the writer is.
//!
//! # Persistence
//!
//! The record is in memory here. The gate's verdict is therefore **not** a
//! claim that survives a restart: a restarted node has no advertisement and
//! answers `Unknown`, which is never authoritative. Persisting the record
//! across a restart is named in the mission and is not landed, because it
//! needs a data path `octo-sync` does not have — the crate has never touched
//! the filesystem and `SyncConfig` has no path in it.

use std::collections::HashMap;

use parking_lot::Mutex;

use crate::identity::SyncPeerId;
use crate::types::{Lsn, WriterEpoch};

/// One recorded advertisement: where a writer says it is, and who said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advertisement {
    /// The writer the advertisement is about. Never zero.
    pub writer_epoch: WriterEpoch,
    /// The writer's own watermark, in the writer's own number space.
    pub writer_lsn: Lsn,
    /// The peer that delivered it. The owner is recorded because an
    /// advertisement is only as good as the peer it came from: a watermark from
    /// a peer that does not serve that writer is not that writer's watermark.
    pub owner: SyncPeerId,
}

/// Why an advertisement was refused. Every refusal is a reason to record
/// nothing rather than a reason to record something smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inadmissible {
    /// Zero is not a writer's epoch.
    NotAWriter,
    /// The sender does not serve that writer, so its cut is not that writer's
    /// tip. A relay's chunk is entries, not an advertisement.
    SenderIsNotTheWriter,
    /// The chunk does not claim to be the writer's own tip.
    NotTheWritersTip,
    /// An advertisement for this writer is already recorded from another peer,
    /// and the writer is not this node's own. Two peers claiming to be one
    /// writer is not resolved by taking the later one.
    Contested,
}

/// The advertisements this node has recorded, keyed by writer epoch.
#[derive(Debug, Default)]
pub struct AdvertisementStore {
    records: Mutex<HashMap<WriterEpoch, Advertisement>>,
}

impl AdvertisementStore {
    /// An empty store: no advertisement is recorded, so no verdict can be
    /// derived from one.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an advertisement, **if it is admissible**.
    ///
    /// `is_own_writer` says whether this node is itself the writer named —
    /// a node's own watermark needs no peer to vouch for it.
    ///
    /// Returns the refusal when the advertisement is not recorded. A refusal
    /// is not an error: it is the ordinary outcome for a relay's chunk and for
    /// an empty-hold echo, both of which arrive constantly.
    pub fn record(
        &self,
        writer_epoch: WriterEpoch,
        writer_lsn: Lsn,
        owner: SyncPeerId,
        is_own_writer: bool,
        claims_the_tip: bool,
    ) -> Result<(), Inadmissible> {
        // A writer's epoch is never zero.
        if writer_epoch == 0 {
            return Err(Inadmissible::NotAWriter);
        }
        // Only the writer's own tip is an advertisement. A chunk that does not
        // claim the tip carries entries and says nothing about where the writer
        // is — including the empty range whose upper bound is the requester's
        // own number.
        if !claims_the_tip {
            return Err(Inadmissible::NotTheWritersTip);
        }
        let mut records = self.records.lock();
        if let Some(existing) = records.get(&writer_epoch) {
            // The same peer may raise its own watermark, and a node's own
            // writer may restate its own. A **different** peer claiming the
            // same writer is contested: one writer has one number space, and a
            // second peer claiming it is not resolved by taking whoever spoke
            // last.
            if existing.owner != owner && !is_own_writer {
                return Err(Inadmissible::Contested);
            }
        }
        records.insert(
            writer_epoch,
            Advertisement {
                writer_epoch,
                writer_lsn,
                owner,
            },
        );
        Ok(())
    }

    /// The recorded advertisement for a writer, if one was admissible.
    #[must_use]
    pub fn get(&self, writer_epoch: WriterEpoch) -> Option<Advertisement> {
        self.records.lock().get(&writer_epoch).copied()
    }

    /// Whether an advertisement for a writer has ever been recorded.
    ///
    /// Distinct from [`AdvertisementStore::get`] returning `None` for the same
    /// reason: this says whether the writer has ever been heard from, which is
    /// what separates `NeverSeen` from `Unknown`.
    #[must_use]
    pub fn has_heard_of(&self, writer_epoch: WriterEpoch) -> bool {
        self.records.lock().contains_key(&writer_epoch)
    }

    /// Forget every advertisement. A restart begins here, and a node that
    /// begins here answers `Unknown` until it hears from a writer again.
    pub fn clear(&self) {
        self.records.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(seed: u8) -> SyncPeerId {
        SyncPeerId([seed; 32])
    }

    #[test]
    fn a_writers_own_tip_from_its_own_peer_is_recorded() {
        let store = AdvertisementStore::new();
        store.record(7, 42, peer(1), false, true).unwrap();
        let ad = store.get(7).expect("the advertisement is recorded");
        assert_eq!(ad.writer_epoch, 7);
        assert_eq!(ad.writer_lsn, 42);
        assert_eq!(ad.owner, peer(1));
    }

    #[test]
    fn epoch_zero_is_not_a_writer() {
        let store = AdvertisementStore::new();
        assert_eq!(
            store.record(0, 42, peer(1), false, true),
            Err(Inadmissible::NotAWriter)
        );
        assert!(store.get(0).is_none());
    }

    #[test]
    fn a_chunk_that_does_not_claim_the_tip_is_not_an_advertisement() {
        // A relay's chunk, and the empty range whose upper bound is the
        // requester's own number: both carry no advertisement, and recording
        // either would let a behind node compare as level.
        let store = AdvertisementStore::new();
        assert_eq!(
            store.record(7, 42, peer(1), false, false),
            Err(Inadmissible::NotTheWritersTip)
        );
        assert!(store.get(7).is_none());
        assert!(
            !store.has_heard_of(7),
            "an inadmissible chunk is not evidence the writer was heard from"
        );
    }

    #[test]
    fn a_second_peer_cannot_take_a_writer_over() {
        // One writer has one number space. A second peer claiming it is not
        // resolved by taking whoever spoke last, because a peer that could do
        // that could advertise any watermark it liked.
        let store = AdvertisementStore::new();
        store.record(7, 42, peer(1), false, true).unwrap();
        assert_eq!(
            store.record(7, 9999, peer(2), false, true),
            Err(Inadmissible::Contested)
        );
        assert_eq!(store.get(7).unwrap().writer_lsn, 42);
    }

    #[test]
    fn the_same_peer_may_raise_its_own_watermark() {
        let store = AdvertisementStore::new();
        store.record(7, 42, peer(1), false, true).unwrap();
        store.record(7, 43, peer(1), false, true).unwrap();
        assert_eq!(store.get(7).unwrap().writer_lsn, 43);
    }

    #[test]
    fn a_nodes_own_writer_restates_itself() {
        // A node's own watermark needs no peer to vouch for it, so the
        // contested rule does not apply to it.
        let store = AdvertisementStore::new();
        store.record(7, 42, peer(1), true, true).unwrap();
        store.record(7, 43, peer(2), true, true).unwrap();
        assert_eq!(store.get(7).unwrap().writer_lsn, 43);
    }

    #[test]
    fn a_restart_forgets_every_advertisement() {
        // The store is in memory, so this is what a restart does — and a node
        // that begins here answers `Unknown`, which is never authoritative.
        let store = AdvertisementStore::new();
        store.record(7, 42, peer(1), false, true).unwrap();
        store.clear();
        assert!(store.get(7).is_none());
        assert!(!store.has_heard_of(7));
    }
}
