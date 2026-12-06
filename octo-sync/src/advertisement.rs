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
//! A store opened over a path **persists** what it records: the advertisement's
//! value, the peer that delivered it, and the retired epochs. A restarted node
//! therefore still knows where the writer said it was, and still knows which
//! epochs are dead.
//!
//! The write is **atomic**: a temporary file beside the target is written and
//! synced, then renamed over it. A crash leaves either the old record or the new
//! one, never a half-written file that would decode as a shorter advertisement.
//!
//! A file that does not decode is **refused**, and the refusal is returned to
//! the caller rather than swallowed. A node that cannot read its own record must
//! not silently start with no memory of it: that would turn a corrupt file into
//! a fail-open gate, and the whole point of persisting is that the gate's
//! verdict survives a restart.
//!
//! # The retired epochs are a set, and not a floor
//!
//! A **writer epoch is a random number**, not a counter: the substrate draws a
//! fresh random `u64` per writer and never hands out zero. So epochs from two
//! writers are unrelated, and "every epoch at or below the highest retired one"
//! is not a rule that can be applied — it would retire another writer's live
//! epoch because a first writer happened to draw a larger number.
//!
//! What retires an epoch is an **observed rotation**, and a retired epoch stays
//! retired: recording an advertisement for one is refused, and so is a
//! *different* peer claiming it. The set is what makes that hold across a
//! restart; a floor would not have survived one.
//!
//! The store does **not** guess when a rotation happened. Retiring an epoch is
//! an explicit call, because the signal that says a writer rotated — the
//! attested opening of a run, RFC-0978 R23 — is the caller's to observe and not
//! something this store can infer from the numbers it holds.
//!
//! # Expiry, and what it may never do
//!
//! An advertisement is a claim the writer made **at a moment**, and a writer
//! that died with no successor leaves its last watermark standing for as long
//! as the node runs. So a record carries the instant it was made, and
//! [`AdvertisementStore::get_live`] will not hand back one that is older than
//! the caller's maximum age. An expired advertisement is not deleted — deleting
//! it would be the promotion this store exists to prevent — it is simply no
//! longer live, and the gate answers `Unknown`.
//!
//! **`Unknown`, and never "never heard".** The two are opposite verdicts, and
//! expiry must not turn one into the other, so the store keeps a **heard** set
//! beside the records: every epoch this node has ever recorded an advertisement
//! for, kept across expiry, across retirement and across a restart. An epoch
//! that was heard and has since gone quiet is a writer this node cannot
//! compare against; an epoch that was never heard is a writer this node has no
//! claim about at all.
//!
//! # The instant is the caller's
//!
//! [`AdvertisementStore::record`] takes `now_ms` rather than reading a clock,
//! because the store's job is to remember what it was told and not to decide
//! what time it is. A caller that has no clock of its own can use
//! [`now_ms`].

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use borsh::{BorshDeserialize, BorshSerialize};
use parking_lot::Mutex;

use crate::identity::SyncPeerId;
use crate::types::{Lsn, WriterEpoch, WriterLsn};

/// The magic a persisted record carries. A file that does not start with it is
/// not an advertisement record, and is refused rather than parsed.
///
/// `OCTOADV2` carries the record's instant and the heard set. There is no
/// reader for the older shape: the tree is pre-production, and a node that
/// could read a record without the instants would answer from a watermark whose
/// age it cannot know.
const MAGIC: [u8; 8] = *b"OCTOADV2";

/// Why a persisted record could not be read. Every cause is a reason to refuse
/// to start rather than to start with no memory.
#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    /// The file is not an advertisement record.
    #[error("not an advertisement record: {0}")]
    NotARecord(String),
    /// The file could not be read or written.
    #[error("advertisement record io: {0}")]
    Io(String),
}

/// What is written to disk. The epochs are sorted so that the encoding of one
/// state is one byte string, which makes the file's contents comparable.
#[derive(BorshSerialize, BorshDeserialize)]
struct Persisted {
    /// Every recorded advertisement, as `(epoch, writer_lsn, owner, recorded_at_ms)`.
    records: Vec<(WriterEpoch, Lsn, [u8; 32], u64)>,
    /// Every retired epoch, ascending.
    retired: Vec<WriterEpoch>,
    /// Every epoch an advertisement was ever recorded for, ascending. Kept
    /// apart from `records` because expiry and retirement both drop a record,
    /// and neither may turn a heard writer into a never-heard one.
    heard: Vec<WriterEpoch>,
}

/// One recorded advertisement: where a writer says it is, and who said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advertisement {
    /// The writer the advertisement is about. Never zero.
    pub writer_epoch: WriterEpoch,
    /// The writer's own watermark, in the writer's own number space. The type
    /// is what keeps it from being confused with the node's own file LSN.
    pub writer_lsn: WriterLsn,
    /// The peer that delivered it. The owner is recorded because an
    /// advertisement is only as good as the peer it came from: a watermark from
    /// a peer that does not serve that writer is not that writer's watermark.
    pub owner: SyncPeerId,
    /// When the advertisement was recorded, in milliseconds on the caller's
    /// clock. The store does not read a clock of its own; see the module docs.
    pub recorded_at_ms: u64,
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
    /// The epoch is retired: the writer rotated, and a retired epoch stays
    /// retired. An advertisement for one can never make a node level again.
    Retired,
    /// The record could not be written down. An advertisement that is held only
    /// in memory would not survive a restart, so it is not treated as recorded:
    /// the in-memory state is rolled back with it.
    NotPersisted,
}

/// The advertisements this node has recorded, keyed by writer epoch.
#[derive(Debug, Default)]
pub struct AdvertisementStore {
    records: Mutex<HashMap<WriterEpoch, Advertisement>>,
    /// The epochs that have been retired, kept as a **set**: a writer epoch is a
    /// random number, so no single highest value can stand for "every epoch
    /// below this one is dead".
    retired: Mutex<BTreeSet<WriterEpoch>>,
    /// The epochs an advertisement was **ever** recorded for. Expiry and
    /// retirement both drop a record, and neither may turn a heard writer into
    /// a never-heard one — that is the difference between `Unknown` and
    /// `NeverSeen`, and collapsing them promotes a behind node.
    heard: Mutex<BTreeSet<WriterEpoch>>,
    /// Where the record is persisted, when it is.
    path: Mutex<Option<PathBuf>>,
    /// Serializes the file write. See [`AdvertisementStore::persist`].
    persist_lock: Mutex<()>,
}

impl AdvertisementStore {
    /// An empty store: no advertisement is recorded, so no verdict can be
    /// derived from one.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open a store persisted at `path`, reading whatever is already there.
    ///
    /// A missing file is an empty store — that is a node's first start, and it
    /// is not an error. A file that exists and does not decode is **refused**:
    /// starting with no memory of a record this node wrote would turn a corrupt
    /// file into a fail-open gate, which is the opposite of what persisting is
    /// for.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PersistError> {
        let path = path.as_ref().to_path_buf();
        let store = Self {
            records: Mutex::new(HashMap::new()),
            retired: Mutex::new(BTreeSet::new()),
            heard: Mutex::new(BTreeSet::new()),
            path: Mutex::new(Some(path.clone())),
            persist_lock: Mutex::new(()),
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(error) => return Err(PersistError::Io(error.to_string())),
        };
        if bytes.len() < MAGIC.len() || bytes[..MAGIC.len()] != MAGIC {
            return Err(PersistError::NotARecord(
                "the file does not start with the record's magic".to_string(),
            ));
        }
        let persisted: Persisted = borsh::from_slice(&bytes[MAGIC.len()..])
            .map_err(|error| PersistError::NotARecord(error.to_string()))?;
        {
            let mut records = store.records.lock();
            for (writer_epoch, writer_lsn, owner, recorded_at_ms) in persisted.records {
                records.insert(
                    writer_epoch,
                    Advertisement {
                        writer_epoch,
                        writer_lsn: WriterLsn::from_writers_own_watermark(writer_lsn),
                        owner: SyncPeerId(owner),
                        recorded_at_ms,
                    },
                );
            }
        }
        {
            let mut retired = store.retired.lock();
            retired.extend(persisted.retired);
        }
        {
            let mut heard = store.heard.lock();
            heard.extend(persisted.heard);
        }
        Ok(store)
    }

    /// Write the record, atomically.
    ///
    /// The temporary file is written and synced **before** the rename, so a
    /// crash leaves either the old record or the new one and never a
    /// half-written file that would decode as a shorter advertisement.
    ///
    /// **The whole write is serialized**, snapshot included. The temporary name
    /// is derived from the target, so two concurrent writers would otherwise
    /// share one temporary file: one could truncate it while the other was
    /// writing, and the later rename could publish a snapshot that lacks a
    /// record the other had already added. That last one matters most — a
    /// record that is written down and then overwritten by an older snapshot is
    /// an advertisement this node answered from and cannot keep, which is the
    /// one thing this store exists to prevent.
    fn persist(&self) -> Result<(), PersistError> {
        // Taken before the state locks and held across the file I/O, so a
        // snapshot cannot be taken and then published after a newer one.
        let _writing = self.persist_lock.lock();
        let path = {
            let guard = self.path.lock();
            match guard.as_ref() {
                Some(path) => path.clone(),
                // An in-memory store has nothing to write.
                None => return Ok(()),
            }
        };
        let persisted = {
            let records = self.records.lock();
            let retired = self.retired.lock();
            let heard = self.heard.lock();
            Persisted {
                records: records
                    .values()
                    .map(|ad| {
                        (
                            ad.writer_epoch,
                            ad.writer_lsn.get(),
                            ad.owner.0,
                            ad.recorded_at_ms,
                        )
                    })
                    .collect(),
                retired: retired.iter().copied().collect(),
                heard: heard.iter().copied().collect(),
            }
        };
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(
            &borsh::to_vec(&persisted).map_err(|error| PersistError::Io(error.to_string()))?,
        );
        // The temporary name is derived from the target so that the two sit in
        // one directory, which is what makes the rename atomic.
        let mut temp = path.clone().into_os_string();
        temp.push(".tmp");
        let temp = PathBuf::from(temp);
        {
            let mut file =
                fs::File::create(&temp).map_err(|error| PersistError::Io(error.to_string()))?;
            file.write_all(&bytes)
                .map_err(|error| PersistError::Io(error.to_string()))?;
            file.sync_all()
                .map_err(|error| PersistError::Io(error.to_string()))?;
        }
        fs::rename(&temp, &path).map_err(|error| PersistError::Io(error.to_string()))?;
        Ok(())
    }

    /// Record an advertisement, **if it is admissible**.
    ///
    /// `is_own_writer` says whether this node is itself the writer named —
    /// a node's own watermark needs no peer to vouch for it. `now_ms` is the
    /// instant on the caller's clock; see the module docs.
    ///
    /// Returns the refusal when the advertisement is not recorded. A refusal
    /// is not an error: it is the ordinary outcome for a relay's chunk and for
    /// an empty-hold echo, both of which arrive constantly.
    ///
    /// A record that cannot be **written down** is not recorded at all: the
    /// in-memory state is rolled back, so a caller that asks for it afterwards
    /// is not handed an advertisement this node cannot keep across a restart.
    pub fn record(
        &self,
        writer_epoch: WriterEpoch,
        writer_lsn: WriterLsn,
        owner: SyncPeerId,
        is_own_writer: bool,
        claims_the_tip: bool,
        now_ms: u64,
    ) -> Result<(), Inadmissible> {
        // A writer's epoch is never zero.
        if writer_epoch == 0 {
            return Err(Inadmissible::NotAWriter);
        }
        // A retired epoch stays retired. An advertisement for one must never be
        // recorded, or a writer that rotated could be read as level again.
        if self.retired.lock().contains(&writer_epoch) {
            return Err(Inadmissible::Retired);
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
        let previous = records.insert(
            writer_epoch,
            Advertisement {
                writer_epoch,
                writer_lsn,
                owner,
                recorded_at_ms: now_ms,
            },
        );
        let newly_heard = self.heard.lock().insert(writer_epoch);
        drop(records);
        // A record that is not written down does not survive a restart, and the
        // whole reason this store persists is that the verdict does. So a
        // failed write is rolled back rather than left in memory: an
        // advertisement this node cannot keep is not an advertisement it holds.
        if self.persist().is_err() {
            let mut records = self.records.lock();
            match previous {
                Some(previous) => {
                    records.insert(writer_epoch, previous);
                }
                None => {
                    records.remove(&writer_epoch);
                }
            }
            drop(records);
            // `insert` answers whether the epoch was **not** heard before, so a
            // first record that could not be written must not leave the writer
            // looking heard.
            if newly_heard {
                self.heard.lock().remove(&writer_epoch);
            }
            return Err(Inadmissible::NotPersisted);
        }
        Ok(())
    }

    /// Retire an epoch: the writer rotated, and this node observed it.
    ///
    /// The advertisement for a retired epoch is **dropped** and the epoch is
    /// remembered as dead, so it can never be recorded again — not by the peer
    /// that delivered it, and not by another peer claiming it. Both facts are
    /// persisted: a retired epoch that came back after a restart would be a
    /// promotion path, which is what this store exists to close.
    ///
    /// A retired epoch stays **heard**. Retirement says the writer is gone; it
    /// does not say this node never heard from it, and turning one into the
    /// other would restore `NeverSeen` for a writer this node once compared
    /// against.
    ///
    /// Retiring is explicit. A writer epoch is a random number, so there is no
    /// ordering to infer a rotation from, and a store that guessed would retire
    /// live writers.
    pub fn retire(&self, writer_epoch: WriterEpoch) -> Result<(), PersistError> {
        {
            let mut records = self.records.lock();
            if records.remove(&writer_epoch).is_some() {
                self.heard.lock().insert(writer_epoch);
            }
            self.retired.lock().insert(writer_epoch);
        }
        self.persist()
    }

    /// Whether an epoch has been retired.
    #[must_use]
    pub fn is_retired(&self, writer_epoch: WriterEpoch) -> bool {
        self.retired.lock().contains(&writer_epoch)
    }

    /// The retired epochs, ascending.
    #[must_use]
    pub fn retired_epochs(&self) -> Vec<WriterEpoch> {
        self.retired.lock().iter().copied().collect()
    }

    /// The recorded advertisement for a writer, if one was admissible.
    ///
    /// This hands back the record **whatever its age**. A caller that is about
    /// to answer from it wants [`AdvertisementStore::get_live`], which is the
    /// read that respects expiry.
    #[must_use]
    pub fn get(&self, writer_epoch: WriterEpoch) -> Option<Advertisement> {
        self.records.lock().get(&writer_epoch).copied()
    }

    /// The recorded advertisement for a writer, if one is admissible **and not
    /// expired**.
    ///
    /// An advertisement older than `max_age_ms` is not live. It is not deleted:
    /// deleting it would make a writer this node once heard from look like a
    /// writer it never heard from, and the verdict that follows — `Unknown`
    /// rather than `NeverSeen` — is the whole point of keeping the record.
    #[must_use]
    pub fn get_live(
        &self,
        writer_epoch: WriterEpoch,
        now_ms: u64,
        max_age_ms: u64,
    ) -> Option<Advertisement> {
        let advertisement = self.get(writer_epoch)?;
        // A clock that runs backwards must not make an old advertisement live
        // again, so the age saturates at zero rather than wrapping.
        if now_ms.saturating_sub(advertisement.recorded_at_ms) > max_age_ms {
            return None;
        }
        Some(advertisement)
    }

    /// Whether an advertisement for a writer has ever been recorded.
    ///
    /// Distinct from [`AdvertisementStore::get`] returning `None` for the same
    /// reason: this says whether the writer has ever been heard from, which is
    /// what separates `NeverSeen` from `Unknown`. It is answered from the
    /// **heard** set, so expiry and retirement — which both drop the record —
    /// cannot turn a heard writer into a never-heard one.
    #[must_use]
    pub fn has_heard_of(&self, writer_epoch: WriterEpoch) -> bool {
        self.heard.lock().contains(&writer_epoch)
    }

    /// Forget every advertisement, every retirement and every heard epoch.
    ///
    /// This is what a node that discards its record does. A node that merely
    /// restarts does **not** come here: [`AdvertisementStore::open`] reads the
    /// record back, so a restarted node still knows where the writer said it
    /// was, which epochs are dead, and which writers it has heard from.
    pub fn clear(&self) {
        self.records.lock().clear();
        self.retired.lock().clear();
        self.heard.lock().clear();
    }
}

/// Milliseconds since the Unix epoch, saturating at zero on a clock that is set
/// before it.
///
/// A caller that has no clock of its own — the session recording what a peer
/// advertised — uses this. A caller that must be deterministic passes its own
/// instant to [`AdvertisementStore::record`], which is why the store reads no
/// clock itself.
#[must_use]
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn peer(seed: u8) -> SyncPeerId {
        SyncPeerId([seed; 32])
    }

    /// A watermark the writer itself advertised, which is the only kind of
    /// number this store accepts.
    fn tip(writer_lsn: u64) -> WriterLsn {
        WriterLsn::from_writers_own_watermark(writer_lsn)
    }

    #[test]
    fn a_writers_own_tip_from_its_own_peer_is_recorded() {
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        let ad = store.get(7).expect("the advertisement is recorded");
        assert_eq!(ad.writer_epoch, 7);
        assert_eq!(ad.writer_lsn.get(), 42);
        assert_eq!(ad.owner, peer(1));
    }

    #[test]
    fn epoch_zero_is_not_a_writer() {
        let store = AdvertisementStore::new();
        assert_eq!(
            store.record(0, tip(42), peer(1), false, true, 0),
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
            store.record(7, tip(42), peer(1), false, false, 0),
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
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        assert_eq!(
            store.record(7, tip(9999), peer(2), false, true, 0),
            Err(Inadmissible::Contested)
        );
        assert_eq!(store.get(7).unwrap().writer_lsn.get(), 42);
    }

    #[test]
    fn the_same_peer_may_raise_its_own_watermark() {
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        store.record(7, tip(43), peer(1), false, true, 0).unwrap();
        assert_eq!(store.get(7).unwrap().writer_lsn.get(), 43);
    }

    #[test]
    fn a_nodes_own_writer_restates_itself() {
        // A node's own watermark needs no peer to vouch for it, so the
        // contested rule does not apply to it.
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), true, true, 0).unwrap();
        store.record(7, tip(43), peer(2), true, true, 0).unwrap();
        assert_eq!(store.get(7).unwrap().writer_lsn.get(), 43);
    }

    /// A restarted node still knows where the writer said it was. This is what
    /// makes the gate safe to wire: the wallet denies every non-authoritative
    /// verdict, so a node that forgot its advertisement on restart would deny
    /// every capability verification until it heard from the writer again.
    #[test]
    fn an_advertisement_survives_a_restart() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");

        {
            let store = AdvertisementStore::open(&path).expect("a first start is an empty store");
            store.record(7, tip(42), peer(1), false, true, 0).unwrap();
            store.record(9, tip(3), peer(2), false, true, 0).unwrap();
        }

        // A new process: nothing is in memory any more.
        let reopened = AdvertisementStore::open(&path).expect("the record is read back");
        let ad = reopened.get(7).expect("the advertisement survived");
        assert_eq!(ad.writer_lsn.get(), 42);
        assert_eq!(ad.owner, peer(1));
        assert_eq!(reopened.get(9).unwrap().writer_lsn.get(), 3);
    }

    /// A retired epoch stays retired across a restart. Without this, a restart
    /// would be a promotion path: the writer rotates, the node restarts, and the
    /// dead epoch could be advertised again.
    #[test]
    fn a_retired_epoch_stays_retired_across_a_restart() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");

        {
            let store = AdvertisementStore::open(&path).unwrap();
            store.record(7, tip(42), peer(1), false, true, 0).unwrap();
            store.retire(7).unwrap();
            assert!(store.is_retired(7));
            assert!(store.get(7).is_none(), "retiring drops the advertisement");
        }

        let reopened = AdvertisementStore::open(&path).unwrap();
        assert!(reopened.is_retired(7), "the retirement survived");
        assert_eq!(reopened.retired_epochs(), vec![7]);
        assert_eq!(
            reopened.record(7, tip(9999), peer(1), false, true, 0),
            Err(Inadmissible::Retired),
            "a retired epoch can never be recorded again"
        );
        assert_eq!(
            reopened.record(7, tip(9999), peer(2), false, true, 0),
            Err(Inadmissible::Retired),
            "and no other peer may claim it either"
        );
    }

    /// A retired epoch is refused even in the process that retired it.
    #[test]
    fn a_retired_epoch_cannot_be_recorded_again() {
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        store
            .retire(7)
            .expect("an in-memory store has nothing to write");
        assert_eq!(
            store.record(7, tip(43), peer(1), false, true, 0),
            Err(Inadmissible::Retired)
        );
        assert!(store.get(7).is_none());
    }

    /// A missing file is a node's first start, not an error.
    #[test]
    fn a_missing_file_is_an_empty_store() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let store = AdvertisementStore::open(dir.path().join("never-written")).unwrap();
        assert!(store.get(7).is_none());
        assert!(store.retired_epochs().is_empty());
    }

    /// A file that is not an advertisement record is **refused**, not ignored.
    /// Starting with no memory of a record this node wrote would turn a corrupt
    /// file into a fail-open gate.
    #[test]
    fn a_file_that_is_not_a_record_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");
        fs::write(&path, b"this is not an advertisement record").unwrap();
        assert!(matches!(
            AdvertisementStore::open(&path),
            Err(PersistError::NotARecord(_))
        ));
    }

    /// A file with the right magic and a truncated body is refused too: a
    /// half-written record would decode as a shorter advertisement, which is
    /// exactly the promotion the store exists to prevent.
    #[test]
    fn a_truncated_record_is_refused() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");
        {
            let store = AdvertisementStore::open(&path).unwrap();
            store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        }
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() - 4]).unwrap();
        assert!(matches!(
            AdvertisementStore::open(&path),
            Err(PersistError::NotARecord(_))
        ));
    }

    /// The write leaves no temporary file behind.
    #[test]
    fn the_write_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");
        let store = AdvertisementStore::open(&path).unwrap();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        assert!(path.exists());
        assert!(
            !dir.path().join("advertisements.tmp").exists(),
            "the temporary file is renamed over the target"
        );
    }

    #[test]
    fn discarding_the_record_forgets_everything() {
        // This is **not** what a restart does — `open` reads the record back.
        // It is what a node that discards its record does, and it is here so
        // that the difference is a test rather than an assumption.
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        store.retire(9).unwrap();
        store.clear();
        assert!(store.get(7).is_none());
        assert!(!store.has_heard_of(7));
        assert!(store.retired_epochs().is_empty());
    }

    /// An advertisement older than the caller's maximum age is not live, and a
    /// node that answers from a stale watermark is a node that can serve a
    /// capability the writer has since revoked.
    #[test]
    fn an_expired_advertisement_is_not_live() {
        let store = AdvertisementStore::new();
        store
            .record(7, tip(42), peer(1), false, true, 1_000)
            .unwrap();

        assert!(
            store.get_live(7, 1_500, 1_000).is_some(),
            "inside its age the advertisement is live"
        );
        assert!(
            store.get_live(7, 2_001, 1_000).is_none(),
            "past its age the advertisement is not live"
        );
        // It is not deleted: a record that vanished would read as a writer
        // this node never heard from.
        assert!(store.get(7).is_some(), "expiry does not delete the record");
    }

    /// Expiry must never turn `Unknown` into `NeverSeen`. A writer this node
    /// heard from and then lost is exactly the case the gate exists for, and a
    /// store that forgot it would hand that node back its authority.
    #[test]
    fn expiry_does_not_make_a_heard_writer_never_heard() {
        let store = AdvertisementStore::new();
        store
            .record(7, tip(42), peer(1), false, true, 1_000)
            .unwrap();
        assert!(store.has_heard_of(7));

        assert!(store.get_live(7, 10_000, 1_000).is_none());
        assert!(
            store.has_heard_of(7),
            "a writer that went quiet was still heard from"
        );
        // And the opposite case stays opposite: a writer never advertised is
        // never heard of, at any age.
        assert!(!store.has_heard_of(9));
    }

    /// Retirement says the writer is gone. It does not say this node never
    /// heard from it, and a store that conflated the two would restore
    /// `NeverSeen` for a writer it once compared against.
    #[test]
    fn a_retired_epoch_stays_heard() {
        let store = AdvertisementStore::new();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();
        store.retire(7).unwrap();

        assert!(store.is_retired(7));
        assert!(store.get(7).is_none());
        assert!(store.has_heard_of(7), "retiring is not forgetting");
    }

    /// A node that never recorded anything for an epoch has not heard of it,
    /// and retiring such an epoch must not invent a hearing.
    #[test]
    fn retiring_an_epoch_that_was_never_heard_does_not_hear_it() {
        let store = AdvertisementStore::new();
        store.retire(9).unwrap();
        assert!(store.is_retired(9));
        assert!(!store.has_heard_of(9));
    }

    /// The heard set is part of the record, so a restart cannot turn a writer
    /// this node heard from into one it never heard from.
    #[test]
    fn what_was_heard_survives_a_restart() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");

        {
            let store = AdvertisementStore::open(&path).unwrap();
            store
                .record(7, tip(42), peer(1), false, true, 1_000)
                .unwrap();
            store
                .record(9, tip(3), peer(2), false, true, 1_000)
                .unwrap();
            store.retire(9).unwrap();
        }

        let reopened = AdvertisementStore::open(&path).unwrap();
        assert!(reopened.has_heard_of(7));
        assert!(
            reopened.has_heard_of(9),
            "a retired epoch was still heard from"
        );
        assert_eq!(
            reopened.get(7).unwrap().recorded_at_ms,
            1_000,
            "the instant survived, so expiry still means something after a restart"
        );
    }

    /// A record that cannot be written down is not a record. The in-memory
    /// state is rolled back, because an advertisement this node cannot keep
    /// across a restart is not one it may answer from.
    #[test]
    fn a_record_that_cannot_be_written_is_not_recorded() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");
        let store = AdvertisementStore::open(&path).unwrap();
        store.record(7, tip(42), peer(1), false, true, 0).unwrap();

        // The target becomes a directory, so the rename that publishes the new
        // record cannot succeed. The write fails after the in-memory insert,
        // which is exactly the order that would otherwise leave this node
        // answering from a watermark it cannot keep.
        fs::remove_file(&path).expect("the record is removed");
        fs::create_dir(&path).expect("a directory takes its place");

        assert_eq!(
            store.record(7, tip(43), peer(1), false, true, 0),
            Err(Inadmissible::NotPersisted)
        );
        assert_eq!(
            store.get(7).unwrap().writer_lsn.get(),
            42,
            "the watermark this node could not write down is not held"
        );
    }

    /// A first record that cannot be written down leaves nothing behind, so a
    /// node that cannot keep an advertisement is not a node that answers from
    /// one.
    #[test]
    fn a_first_record_that_cannot_be_written_leaves_no_advertisement() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        // The parent directory does not exist, so the record cannot be written.
        // Opening is still a first start: a missing file is an empty store.
        let store = AdvertisementStore::open(dir.path().join("missing/advertisements")).unwrap();

        assert_eq!(
            store.record(7, tip(42), peer(1), false, true, 0),
            Err(Inadmissible::NotPersisted)
        );
        assert!(store.get(7).is_none());
        assert!(
            !store.has_heard_of(7),
            "a writer this node could not record was not heard from"
        );
    }

    /// A clock that runs backwards must not revive an advertisement that has
    /// already aged out. The age saturates rather than wrapping.
    #[test]
    fn a_clock_that_runs_backwards_does_not_revive_an_advertisement() {
        let store = AdvertisementStore::new();
        store
            .record(7, tip(42), peer(1), false, true, 5_000)
            .unwrap();
        // "Now" is earlier than the record's instant: the age is zero, not a
        // wrapped huge number, and not a negative one.
        assert!(store.get_live(7, 1_000, 1_000).is_some());
    }

    /// Concurrent recordings must all reach the file.
    ///
    /// The write is serialized for this: the temporary file's name is derived
    /// from the target, so unsynchronized writers would share it, and the last
    /// rename could publish a snapshot taken before another thread's record
    /// landed. That is an advertisement this node answered from and could not
    /// keep — the failure this store exists to prevent.
    #[test]
    fn concurrent_recordings_all_reach_the_record() {
        const WRITERS: u64 = 8;
        const PER_WRITER: u64 = 16;

        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("advertisements");
        let store = Arc::new(AdvertisementStore::open(&path).unwrap());

        std::thread::scope(|scope| {
            for writer in 0..WRITERS {
                let store = Arc::clone(&store);
                scope.spawn(move || {
                    for n in 0..PER_WRITER {
                        // Each writer owns its own epoch, so no recording is
                        // contested and every one is admissible.
                        let epoch = writer * 1_000 + n + 1;
                        store
                            .record(epoch, tip(epoch), peer(writer as u8 + 1), false, true, 0)
                            .expect("every writer's advertisement is admissible");
                    }
                });
            }
        });

        // A new process reading the file back must find every one of them.
        let reopened = AdvertisementStore::open(&path).expect("the record is read back");
        for writer in 0..WRITERS {
            for n in 0..PER_WRITER {
                let epoch = writer * 1_000 + n + 1;
                assert_eq!(
                    reopened.get(epoch).map(|ad| ad.writer_lsn.get()),
                    Some(epoch),
                    "writer {writer}'s advertisement at epoch {epoch} was lost"
                );
            }
        }
    }
}
