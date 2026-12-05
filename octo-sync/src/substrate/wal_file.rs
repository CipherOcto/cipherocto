//! Disk-backed WAL (per RFC-0862 §WAL Replay Algorithm).
//!
//! `InMemoryWal` exists to exercise the trait surface in the cross-instance
//! harness. It cannot carry a node across a restart, and the freshness source
//! the staleness gate reads must survive one: a node that comes back with an
//! empty WAL would report itself behind **itself**, which the persistence
//! decision forbids. This module is the implementation that does not lose the
//! log on process exit.
//!
//! # Format
//!
//! A file is a sequence of frames, each a little-endian `u32` length followed
//! by that many bytes of Borsh-encoded [`WalEntry`]. Nothing else: no header,
//! no index, no footer. The entry's own v1.3 prefix and blake3 checksum carry
//! the integrity, so the framing layer stays trivial and the format has exactly
//! one definition of correctness.
//!
//! # Fail-closed, including the tail
//!
//! Opening a file that does not decode completely is refused — including a torn
//! final frame left by a crash mid-append. Truncating the tail would look
//! recoverable and would silently drop the writer's own tip, which is precisely
//! the "behind itself" state the substrate must not enter. A WAL that cannot be
//! read in full is reported, not repaired.
//!
//! # Nonce records are real entries
//!
//! `InMemoryWal` keeps nonce records in a side list that never reaches the log,
//! so its nonce state does not survive a restart either. Here a nonce record is
//! appended as the spec's `ENTRY_TYPE_NONCE_RECORD` (0x10) entry, so replaying
//! the file restores it. Nonces therefore occupy LSNs in this implementation
//! and do not in the in-memory one; a caller that hard-codes the in-memory LSN
//! assignment is relying on a harness detail.
//!
//! # Limitations
//!
//! The whole log is held in memory and re-read on open. Segmented storage and
//! compaction are follow-on work; this module's job is durability and refusal,
//! not throughput.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use async_trait::async_trait;
use borsh::BorshDeserialize;
use parking_lot::Mutex;

use super::governance;
use super::records::{NonceRecord, WriterElectionError};
use super::wal::{WalEntry, ENTRY_TYPE_NONCE_RECORD, WAL_MAGIC_V12, WAL_MAGIC_V13};
use super::wal_traits::{WalNonceScanner, WalReader, WalWriter};

/// Frame length prefix, in bytes.
const FRAME_PREFIX_LEN: usize = 4;

/// Refuse an entry whose stored fields do not agree with its own prefix or
/// checksum, or that this reader cannot interpret.
fn verify_entry(entry: &WalEntry, expected_lsn: u64) -> Result<(), WriterElectionError> {
    match entry.magic {
        WAL_MAGIC_V13 => {}
        // An older entry in a v1.3 log is not something this reader can trust,
        // and a v1.3 reader is not a migration tool.
        WAL_MAGIC_V12 => return Err(WriterElectionError::WalCorruption),
        // Anything else is a format from the future.
        _ => return Err(WriterElectionError::WalVersionTooNew),
    }
    if entry.lsn != expected_lsn {
        return Err(WriterElectionError::WalCorruption);
    }
    if entry.payload_length as usize != entry.payload.len() {
        return Err(WriterElectionError::WalCorruption);
    }
    if entry.prefix_bytes != entry.canonical_prefix() {
        return Err(WriterElectionError::WalCorruption);
    }
    let mut input = Vec::with_capacity(60 + entry.payload.len());
    input.extend_from_slice(&entry.prefix_bytes);
    input.extend_from_slice(&entry.payload);
    if entry.checksum != *blake3::hash(&input).as_bytes() {
        return Err(WriterElectionError::WalCorruption);
    }
    Ok(())
}

/// Decode every frame in `bytes`, verifying each entry as it goes.
fn decode_frames(bytes: &[u8]) -> Result<Vec<WalEntry>, WriterElectionError> {
    let mut entries = Vec::new();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        let frame_end = cursor
            .checked_add(FRAME_PREFIX_LEN)
            .ok_or(WriterElectionError::WalCorruption)?;
        if frame_end > bytes.len() {
            // A length prefix that is itself torn.
            return Err(WriterElectionError::WalCorruption);
        }
        let mut len_bytes = [0u8; FRAME_PREFIX_LEN];
        len_bytes.copy_from_slice(&bytes[cursor..frame_end]);
        let len = u32::from_le_bytes(len_bytes) as usize;
        let body_end = frame_end
            .checked_add(len)
            .ok_or(WriterElectionError::WalCorruption)?;
        if body_end > bytes.len() {
            // The declared frame runs past the file: a torn append.
            return Err(WriterElectionError::WalCorruption);
        }
        let entry = WalEntry::try_from_slice(&bytes[frame_end..body_end])
            .map_err(|_| WriterElectionError::WalCorruption)?;
        verify_entry(&entry, entries.len() as u64 + 1)?;
        entries.push(entry);
        cursor = body_end;
    }
    Ok(entries)
}

/// The nonce records carried by a decoded log, in LSN order.
fn nonce_records(entries: &[WalEntry]) -> Result<Vec<NonceRecord>, WriterElectionError> {
    entries
        .iter()
        .filter(|e| e.entry_type == ENTRY_TYPE_NONCE_RECORD)
        .map(|e| {
            NonceRecord::try_from_slice(&e.payload).map_err(|_| WriterElectionError::WalCorruption)
        })
        .collect()
}

struct FileWalState {
    file: File,
    entries: Vec<WalEntry>,
    nonces: Vec<NonceRecord>,
}

/// Append-only WAL backed by one file.
pub struct FileWal {
    state: Mutex<FileWalState>,
}

impl FileWal {
    /// Open (or create) the WAL at `path`, reading and verifying everything
    /// already in it.
    ///
    /// # Errors
    /// [`WriterElectionError::WalCorruption`] when the file cannot be read, or
    /// when any frame does not decode, verify, or continue the LSN chain —
    /// including a torn final frame. [`WriterElectionError::WalVersionTooNew`]
    /// when an entry carries a magic this reader does not know.
    pub fn open(path: &Path) -> Result<Self, WriterElectionError> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)
            .map_err(|_| WriterElectionError::WalCorruption)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|_| WriterElectionError::WalCorruption)?;
        let entries = decode_frames(&bytes)?;
        let nonces = nonce_records(&entries)?;
        Ok(Self {
            state: Mutex::new(FileWalState {
                file,
                entries,
                nonces,
            }),
        })
    }

    /// The highest LSN in the log, or `0` when it is empty.
    #[must_use]
    pub fn tip_lsn(&self) -> u64 {
        let state = self.state.lock();
        state.entries.last().map(|e| e.lsn).unwrap_or(0)
    }

    /// Append one entry, assigning the next LSN, and make it durable before
    /// returning.
    fn append_locked(
        state: &mut FileWalState,
        mut entry: WalEntry,
    ) -> Result<u64, WriterElectionError> {
        let lsn = state.entries.len() as u64 + 1;
        let previous_lsn = state.entries.last().map(|e| e.lsn).unwrap_or(0);
        entry.finalize_with_lsns(lsn, previous_lsn);
        let body = borsh::to_vec(&entry).map_err(|_| WriterElectionError::WalCorruption)?;
        let len = u32::try_from(body.len()).map_err(|_| WriterElectionError::WalCorruption)?;
        state
            .file
            .write_all(&len.to_le_bytes())
            .map_err(|_| WriterElectionError::WalCorruption)?;
        state
            .file
            .write_all(&body)
            .map_err(|_| WriterElectionError::WalCorruption)?;
        // Durable before the LSN is handed back: a caller that is told the
        // entry is at `lsn` must be able to find it after a crash.
        state
            .file
            .sync_data()
            .map_err(|_| WriterElectionError::WalCorruption)?;
        state.entries.push(entry);
        Ok(lsn)
    }
}

#[async_trait]
impl WalWriter for FileWal {
    async fn append_entry(&self, entry: &WalEntry) -> Result<u64, WriterElectionError> {
        let mut state = self.state.lock();
        Self::append_locked(&mut state, entry.clone())
    }

    async fn append_nonce_record(&self, record: &NonceRecord) -> Result<(), WriterElectionError> {
        let payload = borsh::to_vec(record).map_err(|_| WriterElectionError::WalCorruption)?;
        let entry = WalEntry::build_v13(ENTRY_TYPE_NONCE_RECORD, record.shard_key, payload);
        let mut state = self.state.lock();
        Self::append_locked(&mut state, entry)?;
        state.nonces.push(record.clone());
        Ok(())
    }
}

#[async_trait]
impl WalReader for FileWal {
    async fn read_range(
        &self,
        from_lsn: u64,
        to_lsn: Option<u64>,
    ) -> Result<Vec<WalEntry>, WriterElectionError> {
        let state = self.state.lock();
        let to = to_lsn.unwrap_or_else(|| state.entries.len() as u64 + 1);
        Ok(state
            .entries
            .iter()
            .filter(|e| e.lsn >= from_lsn && e.lsn < to)
            .cloned()
            .collect())
    }
}

impl WalNonceScanner for FileWal {
    fn scan_nonce_records(&self) -> Box<dyn Iterator<Item = NonceRecord> + '_> {
        let state = self.state.lock();
        let records = state.nonces.clone();
        Box::new(records.into_iter())
    }
}

/// The local `governance::WalAppender` surface `NonceTracker` consumes.
impl governance::WalAppender for FileWal {
    fn append_nonce_record(&self, record: &NonceRecord) -> Result<(), WriterElectionError> {
        let payload = borsh::to_vec(record).map_err(|_| WriterElectionError::WalCorruption)?;
        let entry = WalEntry::build_v13(ENTRY_TYPE_NONCE_RECORD, record.shard_key, payload);
        let mut state = self.state.lock();
        Self::append_locked(&mut state, entry)?;
        state.nonces.push(record.clone());
        Ok(())
    }

    fn scan_nonce_records(&self) -> Box<dyn Iterator<Item = NonceRecord> + '_> {
        WalNonceScanner::scan_nonce_records(self)
    }
}

#[cfg(test)]
mod tests;
