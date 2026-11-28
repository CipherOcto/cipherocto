//! The unverified marker — a stored identity that no key can re-derive.
//!
//! RFC-0976 §The unverified marker.
//!
//! ## What this module is for
//!
//! An artifact that stores an identity will, sooner or later, hold a record
//! whose identity cannot be re-derived from a key: a row whose spelling was
//! retired, a record whose key was lost, a row whose identity contradicts
//! the key it was filed with. The question the marker answers is not "how do
//! we fix this row" — that is an operator's decision, and RFC-0976 §B4
//! specifies it — but "what happens to the row **until** that decision".
//!
//! The answer is: **the row is kept**. A holder's balance is not the price
//! of an operator's uncertainty. But the row is **marked**, it is
//! **excluded from the verified aggregate**, and it is **reported** — so a
//! doubt cannot pass unnoticed by being folded into a total that looks
//! clean.
//!
//! ## What this module deliberately does not do
//!
//! It does not adjudicate. RFC-0976 §B4's three decisions — re-key, refund,
//! write off — are the operator's, and an operator's decision is an audited
//! act. Nothing in this module destroys, rewrites or refunds a record, and
//! nothing in this module is a path that could.
//!
//! ## The three reasons
//!
//! They are distinguished because they are different problems with
//! different remedies, and a single reason would hide the one that matters:
//!
//! - [`UnverifiedReason::NoKeyAvailable`] — no key was available to check
//!   against. The identity may well be right; nobody could look.
//! - [`UnverifiedReason::ContradictsItsKey`] — a key **was** available and
//!   the identity does not derive from it. This is the one that matters:
//!   the record names an actor the record's own key does not vouch for.
//! - [`UnverifiedReason::RetiredSpelling`] — the value is a spelling the
//!   artifact has migrated past. The remedy is mechanical, and it is the
//!   migration's job.

use std::collections::BTreeMap;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// A stored identity that no key can re-derive.
///
/// The row is **kept** — a balance is never destroyed by a doubt — but it
/// is marked, excluded from verified aggregates, and reported.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct UnverifiedIdentity {
    /// The artifact that holds the record.
    pub artifact: String,
    /// The record's identifier.
    pub record_id: String,
    /// The identity as it is stored.
    pub stored_identity: String,
    /// Why it is unverified.
    pub reason: UnverifiedReason,
    /// When it was observed.
    pub observed_at_unix_ms: i64,
}

/// Why a stored identity is unverified.
///
/// The three reasons are distinguished because they are different problems
/// with different remedies, and a single reason would hide the one that
/// matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum UnverifiedReason {
    /// No key was available to re-derive the identity from.
    NoKeyAvailable,
    /// The key was available and the identity does not derive from it.
    ContradictsItsKey,
    /// The value is a retired spelling that the artifact has migrated past.
    RetiredSpelling,
}

impl UnverifiedReason {
    /// The reason's stable name, as it is persisted.
    ///
    /// The persisted form is the enum's variant name, not its `Display`
    /// text: the `Display` text is for a human reading a report, and a
    /// human-readable string is a poor primary key for a persisted
    /// classification.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NoKeyAvailable => "NoKeyAvailable",
            Self::ContradictsItsKey => "ContradictsItsKey",
            Self::RetiredSpelling => "RetiredSpelling",
        }
    }

    /// The reason named by its stable name.
    ///
    /// # Errors
    /// Returns `None` for a name this version does not know. A persisted
    /// classification this version cannot read is a record to report, not a
    /// record to guess at.
    #[must_use]
    pub fn from_str_name(name: &str) -> Option<Self> {
        match name {
            "NoKeyAvailable" => Some(Self::NoKeyAvailable),
            "ContradictsItsKey" => Some(Self::ContradictsItsKey),
            "RetiredSpelling" => Some(Self::RetiredSpelling),
            _ => None,
        }
    }
}

impl std::fmt::Display for UnverifiedReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKeyAvailable => f.write_str("no key available"),
            Self::ContradictsItsKey => f.write_str("contradicts its key"),
            Self::RetiredSpelling => f.write_str("retired spelling"),
        }
    }
}

/// The artifact's marker set — every record it could not verify.
///
/// The set is **persisted**: a marker that lives only in memory is a marker
/// that a restart erases, and a doubt that a restart erases is a doubt the
/// operator never learns about. The set is keyed by
/// `(artifact, record_id)`, so a record is marked once and marking it twice
/// is not two marks but one mark seen twice.
///
/// The set holds **no** destructive operation. It records a doubt; it does
/// not act on one. Every way of removing a marker is a way of saying "this
/// record is verified now" or "this record is gone", and both of those are
/// decisions the artifact's owner makes, not the set's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct UnverifiedMarkerSet {
    markers: BTreeMap<(String, String), UnverifiedIdentity>,
}

impl UnverifiedMarkerSet {
    /// An empty marker set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark a record as unverified.
    ///
    /// Returns `true` if the mark is new, and `false` if the record was
    /// already marked — in which case the **existing** marker is kept, with
    /// its original observation time. A later observation does not
    /// overwrite the first: the first observation is when the doubt
    /// started, and a report that names the later time would hide the
    /// duration of the doubt.
    ///
    /// A record whose reason changes is a **new** doubt and replaces the
    /// old one: "nobody could check" becoming "the key contradicts it" is
    /// a change of what is known, and the report must say so.
    pub fn mark(&mut self, marker: UnverifiedIdentity) -> bool {
        let key = (marker.artifact.clone(), marker.record_id.clone());
        match self.markers.get_mut(&key) {
            Some(existing) if existing.reason == marker.reason => false,
            _ => {
                self.markers.insert(key, marker);
                true
            }
        }
    }

    /// Clear the marker on a record.
    ///
    /// This is the "the operator has adjudicated" path: the record is now
    /// verified, so it leaves the marked set and rejoins the verified
    /// aggregate. It does **not** touch the record itself — the record's
    /// contents, its balance and its history are not this set's business.
    ///
    /// Returns `true` if a marker was cleared.
    pub fn clear(&mut self, artifact: &str, record_id: &str) -> bool {
        self.markers
            .remove(&(artifact.to_owned(), record_id.to_owned()))
            .is_some()
    }

    /// The marker on a record, if it has one.
    #[must_use]
    pub fn get(&self, artifact: &str, record_id: &str) -> Option<&UnverifiedIdentity> {
        self.markers
            .get(&(artifact.to_owned(), record_id.to_owned()))
    }

    /// Is this record marked?
    #[must_use]
    pub fn is_marked(&self, artifact: &str, record_id: &str) -> bool {
        self.get(artifact, record_id).is_some()
    }

    /// Every marker, in a stable order.
    ///
    /// The order is by artifact and then by record, so a report is
    /// reproducible: two runs over the same set print the same lines in the
    /// same order, and a diff between two reports is a diff between two
    /// sets.
    pub fn markers(&self) -> impl Iterator<Item = &UnverifiedIdentity> {
        self.markers.values()
    }

    /// How many records are marked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.markers.len()
    }

    /// Is nothing marked?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.markers.is_empty()
    }

    /// The operator report — each marked record, its reason and its balance.
    ///
    /// The **balance** is the artifact's to know and the set's not, so it
    /// is asked for: `balance_of` is given the marker and returns what the
    /// record holds, or `None` for a record the artifact no longer holds.
    /// A record the artifact has lost is still reported, with no balance —
    /// the doubt outlived the record, and the operator needs to know that
    /// too.
    ///
    /// The report is the whole point of the marker. A marked record that is
    /// kept and excluded and never **named** is a doubt that has been
    /// filed and forgotten, which is the same as a doubt that was never
    /// filed.
    pub fn operator_report<B>(
        &self,
        balance_of: impl Fn(&UnverifiedIdentity) -> Option<B>,
    ) -> Vec<UnverifiedReportEntry<B>> {
        self.markers
            .values()
            .map(|marker| UnverifiedReportEntry {
                marker: marker.clone(),
                balance: balance_of(marker),
            })
            .collect()
    }
}

/// One line of the operator report.
///
/// The report names the **record**, the **reason** and the **balance**, so
/// the operator can adjudicate without opening the database. A report that
/// named only the record would make the operator open the database to
/// find out what the doubt is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedReportEntry<B> {
    /// The marker: the record, its stored identity and its reason.
    pub marker: UnverifiedIdentity,
    /// What the record holds, or `None` if the artifact no longer holds it.
    pub balance: Option<B>,
}

impl<B: std::fmt::Display> std::fmt::Display for UnverifiedReportEntry<B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} ({}): {}",
            self.marker.artifact,
            self.marker.record_id,
            self.marker.reason,
            match &self.balance {
                Some(balance) => balance.to_string(),
                None => "no balance".to_owned(),
            }
        )?;
        if !self.marker.stored_identity.is_empty() {
            write!(f, " [stored as {}]", self.marker.stored_identity)?;
        }
        Ok(())
    }
}

/// The verified aggregate, with the marked records excluded.
///
/// The exclusion is the marker's second job, and it is the one that is easy
/// to get wrong: a marked record that is folded into the total is a doubt
/// that has been **disappeared** by arithmetic. So the subtraction is here,
/// in one place, and it is the **only** way an artifact computes a verified
/// total.
///
/// `total` is the artifact's own total over every record, marked or not.
/// `marked` is the sum over the marked records. `subtract` is the
/// artifact's own subtraction — quantities are not one type, and this
/// module does not know what a balance is.
#[must_use]
pub fn verified_aggregate<T, B>(total: T, marked: B, subtract: impl FnOnce(T, B) -> T) -> T {
    subtract(total, marked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(record_id: &str, reason: UnverifiedReason) -> UnverifiedIdentity {
        UnverifiedIdentity {
            artifact: "spend_ledger".to_owned(),
            record_id: record_id.to_owned(),
            stored_identity: "did:octo:zRetired".to_owned(),
            reason,
            observed_at_unix_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn marking_a_record_twice_is_one_mark() {
        let mut set = UnverifiedMarkerSet::new();
        assert!(set.mark(marker("r1", UnverifiedReason::RetiredSpelling)));
        assert!(!set.mark(marker("r1", UnverifiedReason::RetiredSpelling)));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn a_changed_reason_is_a_new_doubt() {
        let mut set = UnverifiedMarkerSet::new();
        set.mark(marker("r1", UnverifiedReason::NoKeyAvailable));
        assert!(set.mark(marker("r1", UnverifiedReason::ContradictsItsKey)));
        assert_eq!(set.len(), 1);
        assert_eq!(
            set.get("spend_ledger", "r1").map(|m| m.reason),
            Some(UnverifiedReason::ContradictsItsKey)
        );
    }

    #[test]
    fn the_first_observation_time_is_kept() {
        let mut set = UnverifiedMarkerSet::new();
        let mut first = marker("r1", UnverifiedReason::RetiredSpelling);
        first.observed_at_unix_ms = 111;
        set.mark(first);
        let mut later = marker("r1", UnverifiedReason::RetiredSpelling);
        later.observed_at_unix_ms = 222;
        set.mark(later);
        assert_eq!(
            set.get("spend_ledger", "r1").map(|m| m.observed_at_unix_ms),
            Some(111)
        );
    }

    #[test]
    fn the_report_names_the_record_the_reason_and_the_balance() {
        let mut set = UnverifiedMarkerSet::new();
        set.mark(marker("r1", UnverifiedReason::ContradictsItsKey));
        let report = set.operator_report(|m| Some(m.record_id.len() as u64 * 100));
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].balance, Some(200));
        let text = report[0].to_string();
        assert!(text.contains("spend_ledger"), "{text}");
        assert!(text.contains("r1"), "{text}");
        assert!(text.contains("contradicts its key"), "{text}");
        assert!(text.contains("200"), "{text}");
    }

    #[test]
    fn a_record_the_artifact_lost_is_still_reported() {
        let mut set = UnverifiedMarkerSet::new();
        set.mark(marker("r1", UnverifiedReason::RetiredSpelling));
        let report: Vec<UnverifiedReportEntry<u64>> = set.operator_report(|_| None);
        assert_eq!(report[0].balance, None);
        assert!(report[0].to_string().contains("no balance"));
    }

    #[test]
    fn clearing_a_marker_ends_the_doubt_and_touches_nothing_else() {
        let mut set = UnverifiedMarkerSet::new();
        set.mark(marker("r1", UnverifiedReason::RetiredSpelling));
        assert!(set.clear("spend_ledger", "r1"));
        assert!(!set.clear("spend_ledger", "r1"));
        assert!(set.is_empty());
        assert!(!set.is_marked("spend_ledger", "r1"));
    }

    #[test]
    fn the_reason_survives_a_round_trip_through_its_name() {
        for reason in [
            UnverifiedReason::NoKeyAvailable,
            UnverifiedReason::ContradictsItsKey,
            UnverifiedReason::RetiredSpelling,
        ] {
            assert_eq!(
                UnverifiedReason::from_str_name(reason.as_str()),
                Some(reason)
            );
        }
        assert_eq!(UnverifiedReason::from_str_name("SomethingElse"), None);
    }

    #[test]
    fn the_verified_aggregate_excludes_the_marked_records() {
        let verified = verified_aggregate(1000u64, 400u64, |total, marked| total - marked);
        assert_eq!(verified, 600);
    }
}
