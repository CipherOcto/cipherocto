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
//! | no writer at all                        | `Authoritative`  | there is no writer it could be behind                                |
//! | something of one or more writers        | `Unknown`        | it cannot tell whether it is behind — see below                      |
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
//! So the first cut lands the **mechanism** — the verdict travels on the answer,
//! and a caller cannot receive a record without it — and refuses to claim a
//! comparison it cannot make. A caller that needs authority asks someone else
//! until the two gaps are closed.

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
        match self.adapter.held_writers() {
            // A node that replicates nothing has no writer to be behind. The
            // verdict is `NeverSeen` rather than `Authoritative` because the
            // distinction is the point of the type: a caller can tell "there is
            // no writer here" from "this node can speak for the writer". Both
            // are authoritative, so no caller's behaviour changes.
            Ok(writers) if writers.is_empty() => Staleness::NeverSeen,
            // A node that holds something of a writer cannot say whether it is
            // behind: the advertisement it would compare against is not in the
            // writer's number space yet. Saying `Authoritative` here would be a
            // claim this node cannot support.
            Ok(_) => Staleness::Unknown,
            // A node that cannot state what it holds may not claim authority.
            Err(_) => Staleness::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::MockAdapter;
    use crate::types::WriterState;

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
        // reports `false`. Reading it as torn would degrade every node.
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        assert_eq!(source(&adapter).staleness(), Staleness::Unknown);
    }
}
