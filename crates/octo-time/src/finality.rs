//! Finality vocabulary: what a consumer observes about a chain's finalized
//! head, and how deep an anchor must be buried for it to count as final.
//!
//! # What lives here and what does not
//!
//! The **shape** lives here: an observation of a finalized head, a trait for
//! the thing that produces one, and the depth comparison. The **policy** does
//! not: `MIN_FINALITY_BLOCKS = 12` belongs to RFC-0955 and stays in
//! `octo-reputation`. This module therefore takes the depth as a parameter, so
//! a consumer with a different requirement does not inherit someone else's.
//!
//! # No finality gadget
//!
//! This module does not make anything final. Accountable finality requires
//! slashable stake and a validator set, and finality is incompatible with
//! dynamic availability anyway. What it provides is the vocabulary a consumer
//! needs to say what it observed and how deep it is — not a claim that
//! anything cannot be reversed.
//!
//! # Why an observation carries a time
//!
//! A finalized height alone cannot distinguish "the chain finalized a block a
//! moment ago" from "the chain has not finalized anything in three days".
//! Those two states look identical to a reader that only sees a number, and
//! they are very different: the second is a finality **stall**, in which blocks
//! keep arriving while the finalized checkpoint flatlines.
//!
//! So [`FinalizedHead`] carries the time this node observed it. That is what
//! lets a consumer apply a bounded grace window — the shape Tor's directory
//! consensus uses, where a client keeps using its most recent consensus while
//! it expired less than 24 hours ago and refuses once it is older. **This
//! module deliberately does not choose the window**: how stale an observation
//! may be before a consumer refuses is that consumer's policy, and a substrate
//! crate that picked one would be inventing a rule no RFC states.
//!
//! # Layer discipline
//!
//! Layer B: types and pure comparisons. No I/O, no chain access. The trait is
//! implemented by a Layer-D adapter that actually talks to a chain.

/// An observation of a chain's finalized head.
///
/// `height` is the highest block the observing node considers finalized.
/// `observed_at_ms` is when **this node** observed it, in Unix milliseconds,
/// and is `None` only when the observer genuinely cannot say — in which case a
/// consumer cannot apply a staleness bound and must decide what that means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FinalizedHead {
    /// The highest finalized block height the observer knows of.
    pub height: u64,
    /// When this node observed `height`, in Unix milliseconds.
    pub observed_at_ms: Option<u64>,
}

impl FinalizedHead {
    /// An observation with a known observation time.
    #[must_use]
    pub const fn new(height: u64, observed_at_ms: u64) -> Self {
        Self {
            height,
            observed_at_ms: Some(observed_at_ms),
        }
    }

    /// An observation whose time the observer cannot state.
    #[must_use]
    pub const fn untimed(height: u64) -> Self {
        Self {
            height,
            observed_at_ms: None,
        }
    }

    /// How long ago this node observed the head, given `now_ms`.
    ///
    /// `None` when the observation is untimed, or when `now_ms` precedes the
    /// observation time — a clock that went backwards is not a staleness of
    /// zero, it is an observation this function cannot reason about.
    #[must_use]
    pub const fn staleness_ms(&self, now_ms: u64) -> Option<u64> {
        match self.observed_at_ms {
            Some(at) if now_ms >= at => Some(now_ms - at),
            _ => None,
        }
    }
}

/// Something that can report a chain's finalized head.
///
/// Implemented by a Layer-D adapter. It returns `None` when no finalized head
/// is available — the state of this tree, where nothing produces one. A refusal
/// is a refusal: no implementation may substitute a latest or pending head,
/// because an unfinalized head can be reorganised away.
pub trait FinalizedHeadSource: Send + Sync {
    /// The current finalized head, or `None` when none is available.
    fn finalized_head(&self) -> Option<FinalizedHead>;
}

/// Whether an anchor submitted at `submitted_at_height` has reached `depth`
/// blocks of confirmation under `finalized_head_height`.
///
/// The direction is the one a chain actually has: a finalized head sits
/// **above** the height an anchor was submitted at, so the depth is
/// `finalized_head_height - submitted_at_height`.
///
/// A head below the submission height — a reorg that rolled the anchor's block
/// away — saturates to zero rather than underflowing, which is below any
/// admissible depth, so it reports "not final". That is the correct answer: the
/// anchor is not buried, it is gone.
///
/// The depth is the **caller's** policy. RFC-0955's `MIN_FINALITY_BLOCKS = 12`
/// is passed in by `octo-reputation`, which owns it.
#[must_use]
pub const fn depth_reached(
    finalized_head_height: u64,
    submitted_at_height: u64,
    depth: u64,
) -> bool {
    finalized_head_height.saturating_sub(submitted_at_height) >= depth
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The depth RFC-0955 uses, as a caller would pass it.
    const DEPTH: u64 = 12;

    #[test]
    fn an_anchor_buried_exactly_at_the_depth_is_final() {
        assert!(depth_reached(112, 100, DEPTH));
    }

    #[test]
    fn an_anchor_one_block_short_of_the_depth_is_not_final() {
        assert!(!depth_reached(111, 100, DEPTH));
    }

    /// A reorg that rolled the anchor's block away puts the head below the
    /// submission height. Saturating to zero is correct: not buried, but gone.
    #[test]
    fn a_head_below_the_submission_height_is_not_final_and_does_not_underflow() {
        assert!(!depth_reached(50, 100, DEPTH));
        assert!(!depth_reached(0, u64::MAX, DEPTH));
    }

    #[test]
    fn a_zero_depth_is_always_reached() {
        // A caller that asks for no depth has asked for nothing, and a
        // saturated difference still satisfies it.
        assert!(depth_reached(0, 0, 0));
        assert!(depth_reached(50, 100, 0));
    }

    /// The depth is the caller's policy, so this module states none of its own.
    #[test]
    fn the_depth_is_the_callers_policy() {
        // One block of depth is a different question from twelve.
        assert!(depth_reached(101, 100, 1));
        assert!(!depth_reached(101, 100, 2));
    }

    #[test]
    fn a_timed_observation_reports_its_staleness() {
        let head = FinalizedHead::new(1_000, 5_000);
        assert_eq!(head.staleness_ms(5_250), Some(250));
        assert_eq!(head.staleness_ms(5_000), Some(0));
    }

    /// A clock that went backwards is not a staleness of zero: the observation
    /// cannot be reasoned about, and saying "zero" would report a fresh head.
    #[test]
    fn a_clock_that_went_backwards_is_not_reported_as_fresh() {
        let head = FinalizedHead::new(1_000, 5_000);
        assert_eq!(head.staleness_ms(4_000), None);
    }

    /// An untimed observation cannot support a staleness bound at all, and says
    /// so rather than claiming to be fresh.
    #[test]
    fn an_untimed_observation_has_no_staleness() {
        let head = FinalizedHead::untimed(1_000);
        assert_eq!(head.staleness_ms(9_999), None);
        assert_eq!(head.observed_at_ms, None);
    }

    /// The trait's contract: an implementation with nothing finalized returns
    /// `None` rather than a latest or pending head.
    #[test]
    fn a_source_with_no_finalized_head_returns_none() {
        struct NoHead;
        impl FinalizedHeadSource for NoHead {
            fn finalized_head(&self) -> Option<FinalizedHead> {
                None
            }
        }
        assert!(NoHead.finalized_head().is_none());
    }
}
