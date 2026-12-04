//! The freshness verdict a replicating node attaches to a registry answer
//! (mission `0977c`).
//!
//! A registry that replicates its rows can be **behind the writer**, and an
//! answer from a behind node can serve a capability the writer has since revoked
//! as active. RFC-0977's Rule F7 says such a node MUST NOT answer as
//! authoritative. This module is the node's own statement of where it stands,
//! behind the [`FreshnessSource`] seam that `StoolapHolderRegistry` consults.
//!
//! # What this first cut can say, and what it cannot
//!
//! The verdict is a **pure function of what this node holds**. There is no state
//! machine and no transition to get stuck in.
//!
//! | This node holds                        | Verdict          | Why                                                                 |
//! | --------------------------------------- | ---------------- | ------------------------------------------------------------------- |
//! | no writer at all                        | `NeverSeen`      | there is no writer it could be behind                                |
//! | a hold of some writer that is **torn**  | `Torn`           | a cut below a hole plus a fragment above it — a bounded, known defect |
//! | an unbroken hold of some writer         | `Unknown`        | it cannot tell whether it is behind — see below                      |
//! | the substrate cannot answer             | `Unknown`        | a node that cannot state what it holds may not claim authority       |
//!
//! **`Unknown` is the honest answer for a replicating node today, and it is not
//! a bug.** Two things are missing, and both are outside this mission:
//!
//! - The advertisement is not in the writer's number space. The summary's
//!   watermark is this node's own file-LSN counter and a relay's chunk `to_lsn`
//!   is the relay's own cut, so comparing them can make a behind node look level.
//!   Until the writer advertises its own writer-LSN, there is nothing to compare
//!   against.
//! - Contiguity is not observable. `held_writer_state` answers
//!   `is_contiguous && opening_is_attested`, and nothing in the tree ever attests
//!   an opening, so a caught-up reader reports `holds_state == false` forever.
//!   Reading it as a torn-state signal would refuse every ordinary node.
//!
//! So the first cut lands the **mechanism and the seam** — the verdict travels on
//! the answer, and a caller cannot receive a record without it — and refuses to
//! claim a comparison it cannot make.
//!
//! # Do not wire this before the advertisement lands
//!
//! **A replicating node answers `Unknown` for an unbroken hold, and `Unknown` is
//! never authoritative.** The only production caller of `lookup_active` — the
//! wallet's capability verification — reads through `authoritative_record()` and
//! treats any non-authoritative verdict as `HolderNotActive`. Composed, wiring
//! this source into a replicating registry today would deny **every** capability
//! verification on that node: a total authorization outage, not a degradation.
//!
//! That is why nothing constructs this type in production yet. The gate fails
//! **open** — a registry built without a freshness source answers `Authoritative`
//! — and it must keep failing open until the writer's advertisement is in the
//! writer's own number space, at which point a level node can be told from a
//! behind one and only the behind ones are denied. Wiring it earlier would trade
//! a fail-open default for a fail-closed outage on every ordinary node.

use std::sync::Arc;

use octo_protocol::staleness::{FreshnessSource, Staleness};

use crate::adapter::DatabaseSyncAdapter;

/// A freshness source backed by what this node holds of its writers.
pub struct HeldStateFreshness {
    adapter: Arc<dyn DatabaseSyncAdapter>,
}

impl HeldStateFreshness {
    /// Build a source over the adapter this node applies through.
    #[must_use]
    pub fn new(adapter: Arc<dyn DatabaseSyncAdapter>) -> Self {
        Self { adapter }
    }
}

impl FreshnessSource for HeldStateFreshness {
    fn staleness(&self) -> Staleness {
        // A node that cannot state what it holds may not claim authority.
        let Ok(writers) = self.adapter.held_writers() else {
            return Staleness::Unknown;
        };
        // A node that replicates nothing has no writer to be behind. The verdict
        // is `NeverSeen` rather than `Authoritative` because the distinction is
        // the point of the type: a caller can tell "there is no writer here" from
        // "this node can speak for the writer". Both are authoritative, so no
        // caller's behaviour changes.
        if writers.is_empty() {
            return Staleness::NeverSeen;
        }

        // Over the writers this node holds, the worst verdict wins: an answer
        // that depends on rows from two writers is only as good as the worse
        // hold.
        let mut verdict = Staleness::Authoritative;
        for writer in &writers {
            let for_writer = match self.adapter.held_writer_is_contiguous(writer.writer_epoch) {
                // A **torn** hold is the one thing this node can say for itself
                // without an advertisement: a cut below a hole plus a fragment
                // above it. It is a statement about this node's own state, and no
                // peer can put it there by lying — though a peer can induce it by
                // withholding the hole, which is why it degrades and does not
                // refuse.
                Ok(Some(false)) => Staleness::Torn,
                // An unbroken hold, a writer the adapter cannot describe, and an
                // adapter that refuses the question are all the same here: this
                // node cannot say whether it is behind, because there is no
                // admissible advertisement to compare against. Saying
                // `Authoritative` would be a claim it cannot support.
                Ok(Some(true)) | Ok(None) | Err(_) => Staleness::Unknown,
            };
            verdict = verdict.worst(for_writer);
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::SnapshotSegment;
    use crate::error::SyncError;
    use crate::test_util::MockAdapter;
    use crate::types::{
        BatchApplyFailure, BatchApplyOutcome, Lsn, MissionId, NodeId, SegmentIndex, ServedRange,
        TableId, WalRange, WriterEpoch, WriterState,
    };

    fn adapter() -> Arc<MockAdapter> {
        Arc::new(MockAdapter::new([0x11; 32], [0x22; 32]))
    }

    fn source(adapter: &Arc<MockAdapter>) -> HeldStateFreshness {
        HeldStateFreshness::new(adapter.clone())
    }

    #[test]
    fn a_node_that_holds_no_writer_answers_as_it_always_has() {
        let adapter = adapter();
        assert_eq!(source(&adapter).staleness(), Staleness::NeverSeen);
        assert!(
            source(&adapter).staleness().is_authoritative(),
            "a node with no writer is not behind anything"
        );
    }

    #[test]
    fn a_node_that_holds_a_writer_cannot_claim_authority() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
    }

    #[test]
    fn the_verdict_is_a_function_of_the_hold_and_not_of_a_transition() {
        let adapter = adapter();
        let freshness = source(&adapter);
        assert_eq!(freshness.staleness(), Staleness::NeverSeen);
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        // The same source answers again, and the answer follows the hold. There
        // is no state to get stuck in.
        assert_eq!(freshness.staleness(), Staleness::Unknown);
        assert_eq!(freshness.staleness(), Staleness::Unknown);
    }

    #[test]
    fn a_hold_that_reports_no_state_is_not_read_as_torn() {
        // `holds_state` is `is_contiguous && opening_is_attested`, and nothing
        // in the tree attests an opening — so an ordinary caught-up reader
        // reports `false`. Reading it as torn would degrade every node. The
        // contiguity is asked separately, and it is unbroken.
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
    }

    #[test]
    fn an_unbroken_hold_is_not_torn() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(7, true);
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
    }

    #[test]
    fn a_torn_hold_is_torn() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, false);
        assert_eq!(source(&adapter).staleness(), Staleness::Torn);
        assert!(!source(&adapter).staleness().is_authoritative());
    }

    #[test]
    fn an_adapter_that_cannot_answer_contiguity_does_not_claim_a_clean_hold() {
        // The mock answers `None` for a writer whose contiguity was never set:
        // it holds nothing it can describe. That is not a clean hold, and it is
        // not torn either.
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
    }

    #[test]
    fn the_worst_verdict_wins_over_two_writers() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(7, true);
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 9,
            held_lsn: 3,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(9, false);
        // Level with one writer and torn on another. The answer is `Unknown`,
        // not `Torn`: a torn hold is a **bounded, known** defect — fill the hole
        // and it is gone — while a node that cannot compare may be behind on
        // either writer, and `Unknown` is the verdict that says so. Taking the
        // best would let a node speak for a writer it is behind; reporting
        // `Torn` alone would hide the fact that the comparison was never made.
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
        assert!(!source(&adapter).staleness().is_authoritative());
    }

    /// An adapter that answers what it can and **refuses** the rest, without
    /// overriding [`DatabaseSyncAdapter::held_writer_is_contiguous`].
    ///
    /// `MockAdapter` overrides that method and can never return `Err`, so
    /// without this the trait's refusing default — and the two `Err` arms of
    /// [`HeldStateFreshness::staleness`] — would be untested. The default is
    /// the whole reason an adapter that has not caught up still compiles, so
    /// "it refuses" has to be a test and not an inspection.
    struct RefusingAdapter {
        writers: Result<Vec<WriterState>, &'static str>,
    }

    impl RefusingAdapter {
        fn unable_to_state_what_it_holds() -> Self {
            Self {
                writers: Err("this adapter cannot state what it holds"),
            }
        }
    }

    fn refusing(writers: Result<Vec<WriterState>, &'static str>) -> HeldStateFreshness {
        HeldStateFreshness::new(Arc::new(RefusingAdapter { writers }))
    }

    impl DatabaseSyncAdapter for RefusingAdapter {
        fn read_wal_range(
            &self,
            _writer_epoch: WriterEpoch,
            _from_lsn: Lsn,
            _to_lsn: Lsn,
        ) -> Result<ServedRange, SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn read_wal_range_with_gaps(
            &self,
            _writer_epoch: WriterEpoch,
            _from_lsn: Lsn,
            _to_lsn: Lsn,
        ) -> Result<WalRange, SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn current_lsn(&self) -> Result<Lsn, SyncError> {
            Ok(0)
        }

        fn apply_wal_entry(&self, _entry: &[u8]) -> Result<(), SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn apply_wal_entries(
            &self,
            _entries: &[Vec<u8>],
        ) -> Result<BatchApplyOutcome, BatchApplyFailure> {
            Err(BatchApplyFailure {
                applied: 0,
                failed_at: 0,
                error: SyncError::BackendNotReady("not this test".into()),
            })
        }

        fn set_integrity_key(&self, _key: [u8; 32]) -> Result<(), SyncError> {
            Ok(())
        }

        fn read_snapshot_segment(
            &self,
            _table_id: TableId,
            _segment_index: SegmentIndex,
        ) -> Result<Option<SnapshotSegment>, SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn write_snapshot_segment(
            &self,
            _table_id: TableId,
            _segment_index: SegmentIndex,
            _payload: &[u8],
        ) -> Result<(), SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn regenerate_snapshot(&self, _table_id: TableId) -> Result<u32, SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn held_writer_state(
            &self,
            _writer_epoch: WriterEpoch,
        ) -> Result<Option<WriterState>, SyncError> {
            Err(SyncError::BackendNotReady("not this test".into()))
        }

        fn held_writers(&self) -> Result<Vec<WriterState>, SyncError> {
            self.writers
                .clone()
                .map_err(|reason| SyncError::BackendNotReady(reason.to_string()))
        }

        fn mission_id(&self) -> Result<MissionId, SyncError> {
            Ok([0x33; 32])
        }

        fn node_id(&self) -> Result<NodeId, SyncError> {
            Ok([0x44; 32])
        }
    }

    #[test]
    fn an_adapter_that_refuses_contiguity_does_not_claim_a_clean_hold() {
        // The trait's **default** body, reached because this adapter does not
        // override the method: it refuses, and a refusal is never read as an
        // unbroken hold.
        let freshness = refusing(Ok(vec![WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        }]));
        assert_eq!(freshness.staleness(), Staleness::Unknown);
        assert!(!freshness.staleness().is_authoritative());
    }

    #[test]
    fn an_adapter_that_cannot_state_what_it_holds_may_not_claim_authority() {
        let freshness = refusing(Err("this adapter cannot state what it holds"));
        assert_eq!(freshness.staleness(), Staleness::Unknown);
        assert!(!freshness.staleness().is_authoritative());
    }

    #[test]
    fn the_refusing_adapter_still_compiles_against_the_trait() {
        // The point of the refusing default: adding the method did not break an
        // adapter that has not caught up. Asserted by construction — this test
        // only exists if the impl above compiles without the method.
        let adapter = RefusingAdapter::unable_to_state_what_it_holds();
        let _: &dyn DatabaseSyncAdapter = &adapter;
    }
}
