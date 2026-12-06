//! The bounded report channel for revocations this node cannot attribute.
//!
//! RFC-0957-A2's R19 requires a peer that holds a revocation it cannot attribute
//! to **report it to the operator**. A revocation row cannot be removed
//! (R13a) and a revocation cannot be revoked (D8), so an unattributed row is a
//! permanent denial with no evidence — the report is the whole of the remaining
//! defence, and it is not optional.
//!
//! This module is that report's **destination, trigger and bound**, which
//! mission `an-unattributed-revocation-has-no-report-sink` records as the three
//! things R19 names none of.
//!
//! # Destination
//!
//! The operator channel is **`tracing`** — a `warn!` event under the fixed
//! target [`TARGET`], carrying only fixed-width fields. `octo-ident-storage`
//! already declares `tracing` (it used it nowhere before this module), so the
//! emitting dependency is not an architecture decision between options that do
//! not exist; what was missing was a decision to use it and a bound on what it
//! may carry.
//!
//! **The destination is deliberately NOT a table in the registry's file.** That
//! file is the one the row channel replicates: a report table written there
//! would travel to every peer, and a writer that can get rows written could then
//! grow every peer's report channel without limit — which is precisely the
//! attack the bound exists to stop. A sink that replicates is not a sink.
//!
//! # Trigger
//!
//! **Once per row, at first sight, per process.** Not per read: the read path
//! answers revocation from presence alone (RFC-0977's Rule F6), and putting an
//! attribution check there would put a signature verification back on the path
//! that decides whether a capability is live. First sight is recorded in this
//! module's state, so a second sighting of the same capability emits nothing.
//!
//! # Bound
//!
//! At most [`MAX_REPORTED_CAPABILITIES`] **distinct** unattributed capabilities
//! are reported individually. Beyond that, per-row events stop and the sighting
//! is **counted**: `suppressed` rises, and one further event announces that the
//! channel is full. So the channel emits at most
//! `MAX_REPORTED_CAPABILITIES + 1` events however many rows an attacker gets
//! written, and the state this module holds is at most
//! `MAX_REPORTED_CAPABILITIES` 32-byte digests.
//!
//! **What the bound denies, stated rather than assumed away:** the operator
//! learns the *count* of the rows past the cap and not their identities. It
//! denies no revocation, no attribution, and no row — a report may be dropped,
//! a revocation may not.
//!
//! **The bound is by aggregation, not by refusal, and that is why it does not
//! depend on the sibling mission.** Mission
//! `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
//! owns the growth bound on rows, which can only be an *admission* control
//! (the table is `APPEND ONLY` and RFC-0978's R12 refuses every retention
//! mechanism) and therefore denies a genuine revocation when it fires. This
//! module's bound needs no such trade: it bounds what this node **emits**, and
//! bounding an emission costs evidence, never a revocation. The two bounds are
//! independent, and this one is enforceable today.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

/// The `tracing` target every report event is emitted under.
///
/// An operator filters on this string; it is part of the channel's contract and
/// must not change with a refactor.
pub const TARGET: &str = "octo_ident_storage::unattributed_revocation";

/// The target for a **bound violation**: a capability holding more than one
/// revocation row.
///
/// A separate target, because this is a different condition with a different
/// cause and a different fix — it is the replicated apply installing a row the
/// table's unique index would refuse at the writer. An operator that filters one
/// channel must not silently receive the other.
pub const DUPLICATE_TARGET: &str = "octo_ident_storage::duplicate_revocation";

/// How many **distinct** unattributed capabilities are reported individually.
///
/// A fixed constant rather than a derived one: nothing in the tree measures a
/// rate that would justify a number, and a bound derived from an unmeasured
/// quantity is a guess. The value trades evidence against channel growth; it is
/// a policy knob, and it is stated here so that changing it is a visible edit.
pub const MAX_REPORTED_CAPABILITIES: usize = 64;

/// How much of an attribution failure's reason an event carries.
///
/// The reasons this crate produces are short literals, and the truncation makes
/// the field's width bounded even if a future reason is not.
const MAX_REASON_CHARS: usize = 160;

/// What happened to one sighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportOutcome {
    /// First sighting of this capability: an event was emitted.
    Reported,
    /// This capability was already reported in this process: nothing emitted.
    AlreadyReported,
    /// The channel is full: the sighting was counted and no event was emitted.
    Suppressed,
}

/// What the channel holds right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnattributedReportSummary {
    /// How many distinct capabilities have been reported individually.
    pub reported: usize,
    /// How many sightings were counted past the cap instead of reported.
    pub suppressed: u64,
    /// Whether the cap has been reached.
    pub channel_full: bool,
    /// How many distinct capabilities were seen holding more than one
    /// revocation row, and were named.
    pub duplicated: usize,
    /// How many duplicate sightings were counted past the cap instead of named.
    pub duplicates_suppressed: u64,
}

#[derive(Debug, Default)]
struct State {
    reported: BTreeSet<[u8; 32]>,
    suppressed: u64,
    full_announced: bool,
    /// Capabilities seen holding more than one revocation row.
    duplicated: BTreeSet<[u8; 32]>,
    duplicates_suppressed: u64,
    duplicates_full_announced: bool,
}

/// The bounded report channel.
///
/// Held by the registry and shared behind an `Arc`, so a caller that composes a
/// node can read the summary without reaching into the registry's storage.
#[derive(Debug, Default)]
pub struct UnattributedReporter {
    state: Mutex<State>,
}

impl UnattributedReporter {
    /// An empty channel.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one sighting of an unattributed capability.
    ///
    /// The emission decision is made **here**, under the lock, so two sightings
    /// of one capability cannot both emit and two sightings past the cap cannot
    /// both announce the full channel.
    pub fn record(&self, cap_root_hash: &[u8; 32], reason: &str) -> ReportOutcome {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);

        if state.reported.contains(cap_root_hash) {
            return ReportOutcome::AlreadyReported;
        }

        if state.reported.len() >= MAX_REPORTED_CAPABILITIES {
            state.suppressed = state.suppressed.saturating_add(1);
            if !state.full_announced {
                state.full_announced = true;
                tracing::warn!(
                    target: TARGET,
                    event = "unattributed_revocation_channel_full",
                    reported = MAX_REPORTED_CAPABILITIES,
                    "the unattributed-revocation report channel is full; further \
                     unattributed rows are counted and not reported individually"
                );
            }
            return ReportOutcome::Suppressed;
        }

        state.reported.insert(*cap_root_hash);
        let suppressed = state.suppressed;
        tracing::warn!(
            target: TARGET,
            event = "unattributed_revocation",
            cap_root_hash = %hex(cap_root_hash),
            reason = %truncate(reason),
            reported_so_far = state.reported.len(),
            suppressed_so_far = suppressed,
            "this node holds a revocation it cannot attribute; the revocation stands"
        );
        ReportOutcome::Reported
    }

    /// Record that one capability holds more than one revocation row.
    ///
    /// The table declares `UNIQUE(cap_root_hash)`, so this state can only be
    /// reached on the **replicated apply path**, which resolves a primary-key
    /// conflict and does not consult a unique index. The registry cannot refuse
    /// the row — the substrate has already installed it — so what it can do is
    /// refuse to be silent about it.
    ///
    /// Bounded by the same cap and on the same terms as [`Self::record`]: a
    /// distinct capability is named once, and past the cap the sighting is
    /// counted.
    pub fn record_duplicate(&self, cap_root_hash: &[u8; 32], rows: i64) -> ReportOutcome {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);

        if state.duplicated.contains(cap_root_hash) {
            return ReportOutcome::AlreadyReported;
        }

        if state.duplicated.len() >= MAX_REPORTED_CAPABILITIES {
            state.duplicates_suppressed = state.duplicates_suppressed.saturating_add(1);
            if !state.duplicates_full_announced {
                state.duplicates_full_announced = true;
                tracing::warn!(
                    target: DUPLICATE_TARGET,
                    event = "duplicate_revocation_channel_full",
                    reported = MAX_REPORTED_CAPABILITIES,
                    "the duplicate-revocation channel is full; further capabilities \
                     holding more than one revocation row are counted and not named"
                );
            }
            return ReportOutcome::Suppressed;
        }

        state.duplicated.insert(*cap_root_hash);
        tracing::warn!(
            target: DUPLICATE_TARGET,
            event = "duplicate_revocation",
            cap_root_hash = %hex(cap_root_hash),
            rows,
            "this node holds more than one revocation row for one capability; the \
             table's UNIQUE(cap_root_hash) is not enforced on the replicated apply path"
        );
        ReportOutcome::Reported
    }

    /// What the channel holds right now.
    #[must_use]
    pub fn summary(&self) -> UnattributedReportSummary {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        UnattributedReportSummary {
            reported: state.reported.len(),
            suppressed: state.suppressed,
            channel_full: state.reported.len() >= MAX_REPORTED_CAPABILITIES,
            duplicated: state.duplicated.len(),
            duplicates_suppressed: state.duplicates_suppressed,
        }
    }
}

/// Lowercase hex of a 32-byte digest — 64 characters, so the field's width is
/// bounded by the type rather than by the value.
fn hex(bytes: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

/// At most [`MAX_REASON_CHARS`] characters of a reason.
fn truncate(reason: &str) -> String {
    if reason.chars().count() <= MAX_REASON_CHARS {
        return reason.to_owned();
    }
    let mut out: String = reason.chars().take(MAX_REASON_CHARS).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(seed: u8) -> [u8; 32] {
        [seed; 32]
    }

    #[test]
    fn a_capability_is_reported_once_and_not_again() {
        let reporter = UnattributedReporter::new();
        assert_eq!(reporter.record(&cap(1), "why"), ReportOutcome::Reported);
        assert_eq!(
            reporter.record(&cap(1), "why"),
            ReportOutcome::AlreadyReported
        );
        let summary = reporter.summary();
        assert_eq!(summary.reported, 1);
        assert_eq!(summary.suppressed, 0);
        assert!(!summary.channel_full);
    }

    #[test]
    fn the_channel_stops_reporting_at_the_cap_and_counts_the_rest() {
        let reporter = UnattributedReporter::new();
        for seed in 0..MAX_REPORTED_CAPABILITIES {
            let seed = u8::try_from(seed).expect("the cap fits in a byte");
            assert_eq!(reporter.record(&cap(seed), "why"), ReportOutcome::Reported);
        }
        // Past the cap every sighting is counted, never reported.
        for seed in 0..10u8 {
            assert_eq!(
                reporter.record(&cap(200 + seed), "why"),
                ReportOutcome::Suppressed
            );
        }
        let summary = reporter.summary();
        assert_eq!(summary.reported, MAX_REPORTED_CAPABILITIES);
        assert_eq!(summary.suppressed, 10);
        assert!(summary.channel_full);
    }

    #[test]
    fn a_capability_reported_before_the_cap_is_never_suppressed() {
        let reporter = UnattributedReporter::new();
        for seed in 0..MAX_REPORTED_CAPABILITIES {
            let seed = u8::try_from(seed).expect("the cap fits in a byte");
            reporter.record(&cap(seed), "why");
        }
        // Re-sighting a row that was already reported must not consume a slot
        // or be counted as suppressed — the bound is on distinct capabilities.
        assert_eq!(
            reporter.record(&cap(0), "why"),
            ReportOutcome::AlreadyReported
        );
        assert_eq!(reporter.summary().suppressed, 0);
    }

    /// The duplicate channel names a capability once and is bounded on the same
    /// terms as the unattributed one — and the two budgets are separate, so a
    /// flood of bound violations cannot consume the budget that reports an
    /// unattributed revocation.
    #[test]
    fn the_duplicate_channel_is_separate_and_bounded() {
        let reporter = UnattributedReporter::new();

        assert_eq!(
            reporter.record_duplicate(&cap(1), 2),
            ReportOutcome::Reported
        );
        assert_eq!(
            reporter.record_duplicate(&cap(1), 3),
            ReportOutcome::AlreadyReported,
            "one capability is named once"
        );

        // `cap(1)` already occupies one slot, so the loop fills the rest.
        for seed in 0..(MAX_REPORTED_CAPABILITIES - 1) {
            let seed = u8::try_from(seed).expect("the cap fits in a byte");
            let mut key = cap(seed);
            key[1] = 0xD0;
            reporter.record_duplicate(&key, 2);
        }
        assert_eq!(
            reporter.record_duplicate(&cap(0xFE), 2),
            ReportOutcome::Suppressed
        );

        let summary = reporter.summary();
        assert_eq!(summary.duplicated, MAX_REPORTED_CAPABILITIES);
        assert_eq!(summary.duplicates_suppressed, 1);
        // The unattributed budget is untouched by a flood of duplicates.
        assert_eq!(summary.reported, 0);
        assert_eq!(summary.suppressed, 0);
        assert!(!summary.channel_full);
    }

    #[test]
    fn hex_is_64_characters_and_truncation_is_bounded() {
        assert_eq!(hex(&cap(0xab)).len(), 64);
        assert!(hex(&cap(0xab)).starts_with("abab"));
        let long = "x".repeat(MAX_REASON_CHARS + 50);
        assert_eq!(truncate(&long).chars().count(), MAX_REASON_CHARS + 1);
        assert_eq!(truncate("short"), "short");
    }
}
