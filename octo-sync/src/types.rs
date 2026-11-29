//! Type aliases used in the [`DatabaseSyncAdapter`](crate::DatabaseSyncAdapter) trait signatures.
//!
//! Per RFC-0862 §DatabaseSyncAdapter Trait §Type aliases. All aliases are
//! newtypes around primitive types; they preserve strong typing at the trait
//! boundary without imposing runtime cost.

/// WAL Logical Sequence Number (monotonic per writer; per RFC-0862 §4.3.2).
///
/// The LSN counter is append-only per the WAL V2 binary format at
/// `stoolap/src/storage/mvcc/wal_manager.rs:69`. Implementations MUST return
/// LSNs in monotonically increasing order from `current_lsn()`.
pub type Lsn = u64;

/// Mission identifier (per RFC-0853 MissionKeyHierarchy).
///
/// Returned by [`DatabaseSyncAdapter::mission_id`](crate::DatabaseSyncAdapter::mission_id).
/// The cipherocto sync engine uses this to derive the per-mission `transport_key`
/// and `execution_key` via `HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)`.
pub type MissionId = [u8; 32];

/// `SyncNodeId = BLAKE3(public_key || mission_id)` (per RFC-0862 §4.3.1).
///
/// Returned by [`DatabaseSyncAdapter::node_id`](crate::DatabaseSyncAdapter::node_id).
/// MUST be stable for the lifetime of a sync session.
pub type NodeId = [u8; 32];

/// Database table identifier.
///
/// Assigned by the underlying engine (e.g., BLAKE3-256 of the table name in the
/// Stoolap fork, or the engine's own numeric table_id). The cipherocto sync engine
/// is agnostic to the assignment scheme; it just round-trips the value.
pub type TableId = u32;

/// Ordinal position of a snapshot segment within a table's snapshot directory.
///
/// `segment_index = 0` is the first (oldest) snapshot file; subsequent files
/// increment by 1. The mapping `segment_index → snapshot-<ts>.bin` is computed
/// on demand by the adapter impl.
pub type SegmentIndex = u32;

/// A hole in a served WAL range: the LSNs the writer cannot serve.
///
/// A reader that loses an entry on the way out is as lossy as one that loses
/// it on the way in, so a hole in the log is reported as a hole and not
/// skipped. The extent is `None` when it is not known: the log stopped being
/// readable, and the reader has to find out where it starts again.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalGap {
    /// The first LSN of the hole.
    pub from_lsn: Lsn,
    /// The last LSN of the hole, when it is known.
    pub to_lsn: Option<Lsn>,
    /// Why the hole is there.
    pub reason: String,
}

/// The entries served for a WAL range, and the holes in it.
///
/// The range's entries and the range's gaps travel together: a peer that
/// receives the entries without the gaps cannot tell a short range from a
/// whole one.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, Default)]
pub struct WalRange {
    /// The entries, in the writer's order.
    pub entries: Vec<Vec<u8>>,
    /// The holes in the range.
    pub gaps: Vec<WalGap>,
}

impl WalRange {
    /// Whether the range has no hole in it.
    pub fn is_contiguous(&self) -> bool {
        self.gaps.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_alias_sizes() {
        assert_eq!(std::mem::size_of::<Lsn>(), 8);
        assert_eq!(std::mem::size_of::<MissionId>(), 32);
        assert_eq!(std::mem::size_of::<NodeId>(), 32);
        assert_eq!(std::mem::size_of::<TableId>(), 4);
        assert_eq!(std::mem::size_of::<SegmentIndex>(), 4);
    }
}
