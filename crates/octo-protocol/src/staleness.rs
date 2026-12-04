//! The freshness of a registry answer (mission `0977c`).
//!
//! A registry answer is not only a record: it is a record **and a statement about
//! how much of the writer's log this node has applied**. A node that has fallen
//! behind the writer can hold a capability that the writer has since revoked, and
//! an answer that does not say so serves a revoked capability as active.
//!
//! RFC-0977's Rule F7 says a peer that is behind MUST NOT answer `lookup_active`
//! as authoritative — it refuses or it marks the answer stale. This module is the
//! mark: [`Staleness`], the verdict that travels with the answer, and
//! [`FreshnessSource`], the seam a registry consults for it.
//!
//! # Why the verdict lives here
//!
//! The verdict is a statement about **replication**, so it is a sync-protocol
//! concept; the registry that carries it is an identity crate. Both
//! `octo-cap-macaroon` and `octo-sync` depend on this crate, so the type can be
//! shared without either crate depending on the other — and without a Layer-B
//! identity crate growing a sync-protocol vocabulary of its own.
//!
//! # The five verdicts, and why there are five
//!
//! | Verdict         | Means                                                                 | A caller that needs authority |
//! | --------------- | --------------------------------------------------------------------- | ----------------------------- |
//! | `Authoritative` | this node can speak for the writer at the position it holds           | may act                        |
//! | `Stale`         | this node is **behind**: it holds less than the writer has published  | must ask someone else          |
//! | `Torn`          | this node's hold is not a state — a cut below a hole plus a fragment above it | must ask someone else  |
//! | `Unknown`       | this node **cannot tell**: it has seen the writer advertise and cannot compare | must ask someone else  |
//! | `NeverSeen`     | this node replicates no writer it could be behind                      | may act                        |
//!
//! `Unknown` and `NeverSeen` are distinct because they require **opposite**
//! behaviour: a node that has never seen a writer's advertisement is not behind
//! anything, and a node that saw one and lost the means to compare is exactly the
//! case the rule exists for. Collapsing them promotes a behind node back to
//! authoritative, which is the failure the whole gate is written against.

use std::fmt;

/// How much of the writer's log this node has applied, as a verdict on an answer.
///
/// The verdict **degrades** an answer; it never denies one. A caller that needs
/// authority acts only on [`Staleness::Authoritative`], and a caller that merely
/// needs the record can still see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Staleness {
    /// This node can speak for the writer at the position it holds.
    Authoritative,
    /// This node is behind the writer: it holds less than the writer published.
    Stale,
    /// This node's hold is not a state — a cut below a hole plus a fragment
    /// above it.
    Torn,
    /// This node cannot tell: it has seen the writer advertise and cannot
    /// compare its hold against it.
    Unknown,
    /// This node replicates no writer it could be behind.
    NeverSeen,
}

impl Staleness {
    /// Whether a caller that needs authority may act on an answer with this
    /// verdict.
    ///
    /// Only [`Staleness::Authoritative`] and [`Staleness::NeverSeen`] qualify:
    /// the first says the node can speak for the writer, and the second says
    /// there is no writer to be behind.
    #[must_use]
    pub const fn is_authoritative(self) -> bool {
        matches!(self, Self::Authoritative | Self::NeverSeen)
    }

    /// The worst of two verdicts.
    ///
    /// A node can hold more than one writer, and an answer that depends on rows
    /// from two epochs is only as good as the worse of the two holds. Taking the
    /// best would let a node that is level with one writer speak for another it
    /// is behind; taking the worst is an availability cost that is visible
    /// rather than silent.
    ///
    /// The ranking, worst last: `NeverSeen` and `Authoritative` (a caller may
    /// act), then `Stale`, then `Torn`, then `Unknown`. **`Unknown` is the worst
    /// verdict**, because a node that cannot tell may be behind on anything,
    /// while a torn hold is a bounded and known defect — fill the hole and it is
    /// gone. `NeverSeen` is not "worse than nothing": it is the absence of a
    /// writer, so any real verdict wins over it.
    #[must_use]
    pub const fn worst(self, other: Self) -> Self {
        match (self, other) {
            (Self::NeverSeen, other) => other,
            (other, Self::NeverSeen) => other,
            (Self::Authoritative, other) => other,
            (other, Self::Authoritative) => other,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Torn, _) | (_, Self::Torn) => Self::Torn,
            (Self::Stale, Self::Stale) => Self::Stale,
        }
    }
}

impl fmt::Display for Staleness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Authoritative => "authoritative",
            Self::Stale => "stale",
            Self::Torn => "torn",
            Self::Unknown => "unknown",
            Self::NeverSeen => "never-seen",
        })
    }
}

/// Where a registry gets its freshness verdict.
///
/// The registry does not know anything about replication: it holds rows. This
/// trait is the seam. A registry with no source answers
/// [`Staleness::Authoritative`] — it is not a sync reader, so there is no writer
/// it could be behind — and a registry that replicates asks a source that does
/// know.
///
/// The source is consulted **per answer**, and it is a pure function of what the
/// node holds: it is not a state machine, and there is no transition to get
/// stuck in.
pub trait FreshnessSource: Send + Sync {
    /// The verdict for an answer this node is about to give.
    fn staleness(&self) -> Staleness;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_authoritative_and_never_seen_may_be_acted_on() {
        assert!(Staleness::Authoritative.is_authoritative());
        assert!(Staleness::NeverSeen.is_authoritative());
        assert!(!Staleness::Stale.is_authoritative());
        assert!(!Staleness::Torn.is_authoritative());
        assert!(!Staleness::Unknown.is_authoritative());
    }

    #[test]
    fn never_seen_does_not_outrank_a_real_verdict() {
        assert_eq!(
            Staleness::NeverSeen.worst(Staleness::Stale),
            Staleness::Stale
        );
        assert_eq!(
            Staleness::Stale.worst(Staleness::NeverSeen),
            Staleness::Stale
        );
        assert_eq!(
            Staleness::NeverSeen.worst(Staleness::NeverSeen),
            Staleness::NeverSeen
        );
    }

    #[test]
    fn the_worst_verdict_wins_over_the_best() {
        assert_eq!(
            Staleness::Authoritative.worst(Staleness::Stale),
            Staleness::Stale
        );
        assert_eq!(
            Staleness::Stale.worst(Staleness::Authoritative),
            Staleness::Stale
        );
        assert_eq!(Staleness::Stale.worst(Staleness::Torn), Staleness::Torn);
        assert_eq!(
            Staleness::Torn.worst(Staleness::Unknown),
            Staleness::Unknown
        );
        assert_eq!(
            Staleness::Unknown.worst(Staleness::Authoritative),
            Staleness::Unknown
        );
    }

    #[test]
    fn the_verdict_renders_as_a_stable_word() {
        assert_eq!(Staleness::Authoritative.to_string(), "authoritative");
        assert_eq!(Staleness::Stale.to_string(), "stale");
        assert_eq!(Staleness::Torn.to_string(), "torn");
        assert_eq!(Staleness::Unknown.to_string(), "unknown");
        assert_eq!(Staleness::NeverSeen.to_string(), "never-seen");
    }

    /// The ranking is a **total order**, and `worst` is the whole of it. A
    /// reordering of the match arms would silently change which verdict a
    /// multi-writer answer carries, so every pair is pinned rather than the
    /// handful the behavioural tests happen to reach.
    ///
    /// The order, best first: `NeverSeen` and `Authoritative` (a caller may
    /// act), then `Stale`, then `Torn`, then `Unknown`.
    #[test]
    fn every_pair_of_the_ranking_is_pinned() {
        // Rank, best first. `NeverSeen` sits below `Authoritative` so that a
        // real verdict wins over the absence of a writer, which is what the
        // implementation's first two arms say.
        const ORDER: [Staleness; 5] = [
            Staleness::NeverSeen,
            Staleness::Authoritative,
            Staleness::Stale,
            Staleness::Torn,
            Staleness::Unknown,
        ];

        // Expected: whichever of the two sits later in the ranking.
        let expected = |a: Staleness, b: Staleness| {
            let ia = ORDER.iter().position(|v| *v == a).unwrap();
            let ib = ORDER.iter().position(|v| *v == b).unwrap();
            ORDER[ia.max(ib)]
        };

        for a in ORDER {
            for b in ORDER {
                assert_eq!(
                    a.worst(b),
                    expected(a, b),
                    "worst({a:?}, {b:?}) must be the worse of the two"
                );
                // Commutative, so the fold over writers is order-independent.
                assert_eq!(a.worst(b), b.worst(a), "worst must be commutative");
            }
        }
    }

    /// The fold over writers relies on associativity: a verdict taken over
    /// three writers must not depend on the order they were folded in.
    #[test]
    fn the_worst_of_three_does_not_depend_on_the_order() {
        const VARIANTS: [Staleness; 5] = [
            Staleness::NeverSeen,
            Staleness::Authoritative,
            Staleness::Stale,
            Staleness::Torn,
            Staleness::Unknown,
        ];
        for a in VARIANTS {
            for b in VARIANTS {
                for c in VARIANTS {
                    let left = a.worst(b).worst(c);
                    let right = a.worst(b.worst(c));
                    assert_eq!(
                        left, right,
                        "worst must be associative over {a:?} {b:?} {c:?}"
                    );
                }
            }
        }
    }
}
