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
//! **`Unknown` is the honest answer for a replicating node that holds no
//! advertisement, and it is not a bug.** Both halves of the comparison have
//! landed, and this paragraph is the record of what they changed:
//!
//! - **The advertisement is in the writer's number space (landed).** R29 made
//!   the advertisement the **named writer's own** position in that writer's own
//!   space: a relay serves with the tip flag false, the empty-hold echo says
//!   false, and a node that is not a writer advertises nothing. The summary's
//!   watermark is no longer this node's file-LSN counter and a relay's chunk
//!   `to_lsn` is no longer the relay's own cut. What remains true is narrower:
//!   a node holding **no** admissible advertisement for a writer still cannot
//!   compare, and answers `Unknown` rather than claiming authority.
//! - **Contiguity is observable (landed).** `held_writer_is_contiguous` answers
//!   the reader's hold alone — `None` for a writer it holds nothing of,
//!   `Some(false)` for a torn hold — so a torn hold is no longer read off
//!   `holds_state`, which is `is_contiguous && opening_is_attested` and is false
//!   at every ordinary node until an opening is attested. Reading `holds_state`
//!   as a torn signal would still refuse every ordinary node.
//!
//! So the first cut's **mechanism and the seam** now carry a comparison that
//! discriminates: an unbroken hold at or above the advertised watermark answers
//! `Authoritative`, one below it answers `Stale`, and an expired advertisement
//! answers `Unknown` rather than `NeverSeen`.
//!
//! # What the comparison can say, and what it still cannot
//!
//! With an advertisement recorded for a writer, an unbroken hold **at or above**
//! the writer's advertised tip answers `Authoritative` and one **below** it
//! answers `Stale`. That is the discrimination the gate exists for: only a node
//! that is actually behind is denied.
//!
//! The advertisement is only recorded when it is admissible (RFC-0978 R29) — the
//! writer is real, the sender is the writer, and the chunk claims the writer's
//! own tip — so a relay's chunk and an empty-hold echo record nothing and cannot
//! promote a behind node.
//!
//! **The record is persisted when the session names a path.** `SyncConfig`'s
//! `advertisement_path` opens the [`AdvertisementStore`] from disk, and a record
//! that cannot be read is **refused** rather than started empty, so a corrupt
//! file cannot become a fail-open gate. A session that names no path keeps the
//! record in memory, and such a node restarts with no advertisement and answers
//! `Unknown` until it hears from a writer again — which is never authoritative,
//! so a caller that requires authority denies. A node that wires this gate
//! therefore has to name a path, or a restart denies every capability
//! verification on it.
//!
//! **The composition root exists, and a node composed through it fails
//! closed.** `octo_network::sync::composition::open_replicating_registry`
//! builds a `SyncSessionManager` and a registry together and attaches
//! `for_session`, so a caller cannot obtain a replicating registry without the
//! source. The only caller of `lookup_active` outside tests — the wallet's
//! capability verification — reads through `authoritative_record()`, so a node
//! that wires this source changes its behaviour from "always authoritative" to
//! "deny unless this node can stand behind the answer", which is the intended
//! direction: a behind node must not vouch for a capability the writer has
//! since revoked.
//!
//! **A registry built without a source still answers
//! [`Staleness::Authoritative`]**, because a registry that replicates nothing
//! has no writer to be behind. That is right for a node that replicates
//! nothing and wrong for a node that should be replicating and cannot, and the
//! composition root is the only place that knows which kind of node it is
//! building — which is why it exposes two constructors and no third, the second
//! being one that answers `Unknown` and never yields an authoritative record.

use std::sync::Arc;

use octo_protocol::staleness::{FreshnessSource, Staleness};

use crate::adapter::DatabaseSyncAdapter;
use crate::types::{WriterLsn, WriterState};

/// How long a recorded advertisement may be trusted, and what time it is.
///
/// An advertisement is a claim the writer made at a moment, and a writer that
/// dies with no successor leaves its last watermark standing for as long as the
/// node runs. A source built with an expiry stops comparing against a watermark
/// older than `max_age_ms` and answers [`Staleness::Unknown`] instead — which is
/// never authoritative, so a caller that needs authority asks someone else.
///
/// The clock is **injected**. A gate that read the wall clock itself could not
/// be tested at all, and an expiry that cannot be tested is an expiry nobody
/// can trust; [`AdvertisementExpiry::wall_clock`] is the ordinary choice.
#[derive(Clone)]
pub struct AdvertisementExpiry {
    max_age_ms: u64,
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl AdvertisementExpiry {
    /// An expiry of `max_age_ms` milliseconds, read from `now`.
    #[must_use]
    pub fn new(max_age_ms: u64, now: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        Self {
            max_age_ms,
            now: Arc::new(now),
        }
    }

    /// An expiry read from the wall clock, in milliseconds since the Unix
    /// epoch. This is what a node running for real uses.
    #[must_use]
    pub fn wall_clock(max_age_ms: u64) -> Self {
        Self::new(max_age_ms, crate::advertisement::now_ms)
    }

    /// The maximum age, in milliseconds.
    #[must_use]
    pub fn max_age_ms(&self) -> u64 {
        self.max_age_ms
    }

    fn now_ms(&self) -> u64 {
        (self.now)()
    }
}

impl std::fmt::Debug for AdvertisementExpiry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdvertisementExpiry")
            .field("max_age_ms", &self.max_age_ms)
            .finish_non_exhaustive()
    }
}

/// A freshness source backed by what this node holds of its writers, and by
/// the advertisements it has recorded for them.
pub struct HeldStateFreshness {
    adapter: Arc<dyn DatabaseSyncAdapter>,
    /// The recorded advertisements, when this node has a session to record
    /// them from. `None` means no advertisement can ever be available, so every
    /// hold answers `Unknown`.
    advertisements: Option<Arc<crate::advertisement::AdvertisementStore>>,
    /// How long a recorded advertisement may be trusted. `None` means an
    /// advertisement never expires, which is the behaviour before expiry
    /// existed and is kept for a caller that has no clock to inject.
    expiry: Option<AdvertisementExpiry>,
}

impl HeldStateFreshness {
    /// Build a source over the adapter this node applies through, with no
    /// advertisement available.
    ///
    /// Every unbroken hold then answers `Unknown`, because there is nothing to
    /// compare against. This is the constructor to use while the advertisement
    /// path is not wired, and it is deliberately **not** the one that claims
    /// authority.
    #[must_use]
    pub fn new(adapter: Arc<dyn DatabaseSyncAdapter>) -> Self {
        Self {
            adapter,
            advertisements: None,
            expiry: None,
        }
    }

    /// Build a source that compares against recorded advertisements.
    ///
    /// With an advertisement recorded for a writer, the comparison can be made
    /// and an unbroken hold that is **level** with the writer answers
    /// `Authoritative` — which is the whole point of the gate: only a node that
    /// is actually behind is denied.
    ///
    /// An advertisement recorded through this constructor **never expires**. A
    /// caller that wants a watermark to age out uses
    /// [`HeldStateFreshness::with_advertisements_expiring`].
    #[must_use]
    pub fn with_advertisements(
        adapter: Arc<dyn DatabaseSyncAdapter>,
        advertisements: Arc<crate::advertisement::AdvertisementStore>,
    ) -> Self {
        Self {
            adapter,
            advertisements: Some(advertisements),
            expiry: None,
        }
    }

    /// Build a source that compares against recorded advertisements, and stops
    /// trusting one older than `expiry`.
    ///
    /// An expired advertisement answers `Unknown`, never `NeverSeen`: the node
    /// heard from the writer and can no longer compare, which is exactly the
    /// case the gate exists for.
    #[must_use]
    pub fn with_advertisements_expiring(
        adapter: Arc<dyn DatabaseSyncAdapter>,
        advertisements: Arc<crate::advertisement::AdvertisementStore>,
        expiry: AdvertisementExpiry,
    ) -> Self {
        Self {
            adapter,
            advertisements: Some(advertisements),
            expiry: Some(expiry),
        }
    }
}

/// The freshness source for a session: the adapter it applies through, and the
/// advertisement record it records into.
///
/// This is the whole of the wiring, in one call. A caller that owns both a
/// session and a registry uses this and cannot get the composition subtly wrong
/// — in particular it cannot forget the advertisement record and silently get
/// `Unknown` for every hold, which is the failure mode a hand-built source has.
///
/// The session's record is the one that is **persisted**, so a source built here
/// keeps its verdict across a restart when the session was configured with an
/// advertisement path. The session's configured maximum age is honoured too, so
/// a caller cannot get the composition right and the expiry wrong.
///
/// See RFC-0977's Rule F7 and mission `0977c`.
#[must_use]
pub fn for_session(session: &crate::session::SyncSessionManager) -> HeldStateFreshness {
    let adapter = Arc::clone(session.adapter());
    let advertisements = session.advertisements();
    match session.advertisement_max_age_ms() {
        Some(max_age_ms) => HeldStateFreshness::with_advertisements_expiring(
            adapter,
            advertisements,
            AdvertisementExpiry::wall_clock(max_age_ms),
        ),
        None => HeldStateFreshness::with_advertisements(adapter, advertisements),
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

        // The node's own writer, when it can say which writer it is. A node
        // **cannot be behind itself**: it holds its own writer's entries by
        // writing them, so its own run needs no advertisement to be level, and
        // demanding one would make every writer's own answers `Unknown` — a
        // node that holds one replicated writer and writes as itself would
        // never be able to answer as authoritative.
        //
        // An adapter that cannot state its own writer leaves this `None`, and
        // then no hold can be recognised as the node's own, so every hold needs
        // an advertisement. That is the safe direction: it can only make the
        // verdict worse, never better.
        let own_epoch = self
            .adapter
            .own_writer()
            .ok()
            .flatten()
            .map(|own| own.writer_epoch);

        // Over the writers this node holds, the worst verdict wins: an answer
        // that depends on rows from two writers is only as good as the worse
        // hold.
        let mut verdict = Staleness::Authoritative;
        for writer in &writers {
            // The node's own run: level by construction, and torn only if the
            // substrate says so.
            if Some(writer.writer_epoch) == own_epoch {
                let for_writer = match self.adapter.held_writer_is_contiguous(writer.writer_epoch) {
                    Ok(Some(false)) => Staleness::Torn,
                    Ok(Some(true)) => Staleness::Authoritative,
                    Ok(None) | Err(_) => Staleness::Unknown,
                };
                verdict = verdict.worst(for_writer);
                continue;
            }
            let for_writer = match self.adapter.held_writer_is_contiguous(writer.writer_epoch) {
                // A **torn** hold is the one thing this node can say for itself
                // without an advertisement: a cut below a hole plus a fragment
                // above it. It is a statement about this node's own state, and no
                // peer can put it there by lying — though a peer can induce it by
                // withholding the hole, which is why it degrades and does not
                // refuse.
                Ok(Some(false)) => Staleness::Torn,
                // An unbroken hold: the comparison decides, and it can only be
                // made when an admissible advertisement was recorded for this
                // writer. Without one there is nothing to compare against, and
                // saying `Authoritative` would be a claim this node cannot
                // support.
                Ok(Some(true)) => self.compare(writer),
                // A writer the adapter cannot describe, and an adapter that
                // refuses the question, are both ignorance.
                Ok(None) | Err(_) => Staleness::Unknown,
            };
            verdict = verdict.worst(for_writer);
        }
        verdict
    }
}

impl HeldStateFreshness {
    /// Compare an unbroken hold against the writer's advertised watermark.
    ///
    /// Both numbers are in the writer's own number space: `held_lsn` is what
    /// this node holds, and the advertisement is where the writer says it is.
    /// A hold at or above the advertisement is level, and a hold below it is
    /// behind. The comparison is **only** made against a recorded advertisement,
    /// so a node that has never heard a writer's own tip answers `Unknown`
    /// rather than claiming to be level.
    fn compare(&self, writer: &WriterState) -> Staleness {
        let Some(store) = self.advertisements.as_ref() else {
            // Nothing admissible was ever recorded for this writer. This node
            // cannot tell whether it is behind, and it must not guess.
            return Staleness::Unknown;
        };
        // An expired advertisement is not a comparison this node can make, and
        // the verdict is `Unknown` rather than `NeverSeen`: the writer was
        // heard from, and forgetting that would hand a behind node its
        // authority back. The store keeps the heard set for exactly this.
        let advertisement = match self.expiry.as_ref() {
            Some(expiry) => {
                store.get_live(writer.writer_epoch, expiry.now_ms(), expiry.max_age_ms())
            }
            None => store.get(writer.writer_epoch),
        };
        let Some(advertisement) = advertisement else {
            return Staleness::Unknown;
        };
        // Both sides are `WriterLsn`: the hold the substrate states for this
        // writer, and the watermark the writer itself advertised. Neither is the
        // node's own file LSN, and the type is what keeps the comparison from
        // being made against one by accident.
        if WriterLsn::from_held_position(writer.held_lsn) >= advertisement.writer_lsn {
            Staleness::Authoritative
        } else {
            // Behind the writer's own tip: an answer from here can serve a
            // capability the writer has since revoked. The verdict degrades
            // rather than refusing — the registry never denies an answer, and
            // a caller that requires authority asks someone else.
            Staleness::Stale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::SnapshotSegment;
    use crate::advertisement::AdvertisementStore;
    use crate::error::SyncError;
    use crate::identity::SyncPeerId;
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

    /// A node cannot be behind **itself**. Its own run needs no advertisement
    /// to be level, because it holds its own writer's entries by writing them.
    ///
    /// Demanding an advertisement for it would make every writer's own answers
    /// `Unknown` — and a node that both replicates a writer and writes as itself
    /// could then never answer as authoritative at all, because the worst verdict
    /// over its writers would always be the `Unknown` of its own run.
    #[test]
    fn a_nodes_own_writer_needs_no_advertisement() {
        let adapter = adapter();
        adapter.set_own_writer(Some(crate::types::OwnWriter {
            writer_epoch: 7,
            writer_lsn: 42,
        }));
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(7, true);

        let store = Arc::new(AdvertisementStore::new());
        assert_eq!(
            source_with(&adapter, &store).staleness(),
            Staleness::Authoritative,
            "a node is level with its own writer by construction"
        );
    }

    /// A node that both replicates a writer and writes as itself answers on the
    /// **worse** of the two holds — so a replicated hold that is behind still
    /// degrades the answer even though the node's own run is level.
    #[test]
    fn a_behind_replicated_hold_still_degrades_a_node_that_writes_as_itself() {
        let adapter = adapter();
        adapter.set_own_writer(Some(crate::types::OwnWriter {
            writer_epoch: 7,
            writer_lsn: 42,
        }));
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(7, true);
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 9,
            held_lsn: 3,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(9, true);

        let store = Arc::new(AdvertisementStore::new());
        store
            .record(9, tip(100), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();
        assert_eq!(
            source_with(&adapter, &store).staleness(),
            Staleness::Stale,
            "the own run is level, and the replicated hold is behind"
        );
    }

    /// An adapter that cannot state its own writer leaves every hold needing an
    /// advertisement: the safe direction, because it can only make the verdict
    /// worse.
    #[test]
    fn an_adapter_that_cannot_name_its_own_writer_needs_advertisements() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: true,
        });
        adapter.set_held_writer_contiguity(7, true);
        // No own writer is set, so the mock answers `None`.
        let store = Arc::new(AdvertisementStore::new());
        assert_eq!(
            source_with(&adapter, &store).staleness(),
            Staleness::Unknown
        );
    }

    fn source_with(
        adapter: &Arc<MockAdapter>,
        store: &Arc<AdvertisementStore>,
    ) -> HeldStateFreshness {
        HeldStateFreshness::with_advertisements(adapter.clone(), store.clone())
    }

    /// A watermark the writer itself advertised.
    fn tip(writer_lsn: u64) -> WriterLsn {
        WriterLsn::from_writers_own_watermark(writer_lsn)
    }

    /// An unbroken hold **level** with the writer's own advertised tip is
    /// authoritative. This is what the gate exists to allow: a node that is not
    /// behind answers normally, and only a node that is behind is denied.
    #[test]
    fn a_hold_level_with_the_writers_tip_is_authoritative() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();

        let verdict = source_with(&adapter, &store).staleness();
        assert_eq!(verdict, Staleness::Authoritative);
        assert!(verdict.is_authoritative());
    }

    /// A hold **below** the writer's advertised tip is behind, and an answer
    /// from a behind node can serve a capability the writer has since revoked.
    #[test]
    fn a_hold_below_the_writers_tip_is_stale() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 41,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();

        let verdict = source_with(&adapter, &store).staleness();
        assert_eq!(verdict, Staleness::Stale);
        assert!(
            !verdict.is_authoritative(),
            "a node behind the writer may not answer as authoritative"
        );
    }

    /// A hold **above** the recorded advertisement is level. The advertisement
    /// is a watermark the writer said at some point, and a node that has since
    /// caught up past it is not behind it.
    #[test]
    fn a_hold_above_the_recorded_advertisement_is_authoritative() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 50,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();

        assert_eq!(
            source_with(&adapter, &store).staleness(),
            Staleness::Authoritative
        );
    }

    /// An **inadmissible** advertisement is not recorded, so it cannot promote a
    /// behind node. A relay's chunk carries no advertisement at all, and the node
    /// that received only that has nothing to compare against.
    #[test]
    fn a_relays_chunk_cannot_promote_a_behind_node() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 1,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        // A relay's chunk: it does not claim the writer's own tip, so the
        // advertisement is refused and nothing is recorded.
        assert!(store
            .record(7, tip(9999), SyncPeerId([2u8; 32]), false, false, 0)
            .is_err());

        let verdict = source_with(&adapter, &store).staleness();
        assert_eq!(
            verdict,
            Staleness::Unknown,
            "a behind node must not be promoted by an inadmissible advertisement"
        );
        assert!(!verdict.is_authoritative());
    }

    /// A torn hold stays torn even when an advertisement says the node is level.
    /// The advertisement is about where the writer is, and contiguity is about
    /// what this node holds; neither answers the other's question.
    #[test]
    fn a_torn_hold_is_torn_whatever_the_advertisement_says() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, false);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();

        assert_eq!(source_with(&adapter, &store).staleness(), Staleness::Torn);
    }

    /// The comparison is epoch-scoped: an advertisement for one writer says
    /// nothing about a hold of another.
    #[test]
    fn an_advertisement_for_one_writer_says_nothing_about_another() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 9,
            held_lsn: 3,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(9, true);
        let store = Arc::new(AdvertisementStore::new());
        // Only writer 7's tip was ever advertised.
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 0)
            .unwrap();

        assert_eq!(
            source_with(&adapter, &store).staleness(),
            Staleness::Unknown,
            "writer 9 was never heard from, so this node cannot say it is level"
        );
    }

    fn source_expiring(
        adapter: &Arc<MockAdapter>,
        store: &Arc<AdvertisementStore>,
        expiry: AdvertisementExpiry,
    ) -> HeldStateFreshness {
        HeldStateFreshness::with_advertisements_expiring(adapter.clone(), store.clone(), expiry)
    }

    /// An advertisement inside its age is still a comparison this node can
    /// make, so a level hold answers normally. Expiry costs availability only
    /// when the writer really has gone quiet.
    #[test]
    fn a_live_advertisement_still_answers_authoritatively() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 1_000)
            .unwrap();

        let verdict = source_expiring(&adapter, &store, AdvertisementExpiry::new(1_000, || 1_500))
            .staleness();
        assert_eq!(verdict, Staleness::Authoritative);
    }

    /// A writer that advertised once and then died leaves a watermark that
    /// would otherwise stand for as long as the node runs. Past its age the
    /// comparison is not made, and the verdict is `Unknown` — never
    /// authoritative, and never `NeverSeen` either: this node **did** hear from
    /// that writer, and forgetting it is the promotion the gate exists to
    /// prevent.
    #[test]
    fn an_expired_advertisement_answers_unknown_and_not_never_seen() {
        let adapter = adapter();
        adapter.set_held_writer_state(WriterState {
            writer_epoch: 7,
            held_lsn: 42,
            holds_state: false,
        });
        adapter.set_held_writer_contiguity(7, true);
        let store = Arc::new(AdvertisementStore::new());
        store
            .record(7, tip(42), SyncPeerId([1u8; 32]), false, true, 1_000)
            .unwrap();

        let verdict = source_expiring(&adapter, &store, AdvertisementExpiry::new(1_000, || 10_000))
            .staleness();
        assert_eq!(
            verdict,
            Staleness::Unknown,
            "an expired watermark is not a comparison this node can make"
        );
        assert!(!verdict.is_authoritative());
        assert!(
            store.has_heard_of(7),
            "expiry must not turn a heard writer into a never-heard one"
        );
    }

    /// Without an advertisement store the source still refuses to claim
    /// authority — the constructor that takes no store is the fail-safe one.
    #[test]
    fn a_source_with_no_advertisements_never_claims_authority() {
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
