//! Calendar arithmetic over Unix time.
//!
//! # Why this module exists
//!
//! Two crates each carried a byte-equivalent copy of the civil-from-days
//! algorithm as a private `epoch_days_to_ymd`. Both were pinned by tests to the
//! same known values and neither had drifted, but a function with two homes has
//! no owner, and the first change to one copy is the last moment the two agree.
//!
//! This is the same defect as the three hand-rolled clock traits, in the same
//! domain. The placement criteria resolve it without argument: the *arithmetic*
//! is a rule, and rules move down to the canonical home.
//!
//! # What is deliberately not here
//!
//! Formatting. Whether a zero epoch renders as `<unknown>`, whether the
//! parameter is `u64` or `i64`, and how many fractional digits are emitted are
//! each crate's **presentation policy**, and criterion 2 keeps policy with its
//! owner. The two callers made different choices on purpose, and this module
//! does not reconcile them.
//!
//! # Attribution
//!
//! The algorithm is Howard Hinnant's civil-from-days, from his `date` library
//! (public domain). Both crates already attributed it; the attribution moves
//! with the code.

/// Convert a count of days since 1970-01-01 to `(year, month, day)` in the
/// proleptic Gregorian calendar.
///
/// Valid for any `i64` day count, including dates before the Unix epoch.
#[must_use]
pub fn epoch_days_to_ymd(days_since_epoch: i64) -> (i32, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if m <= 2 { y + 1 } else { y } as i32;
    (year, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_1970_01_01() {
        assert_eq!(epoch_days_to_ymd(0), (1970, 1, 1));
    }

    #[test]
    fn known_date_round_trips() {
        // Carried over from the two crates' copies, which both pinned this.
        assert_eq!(epoch_days_to_ymd(20_000), (2024, 10, 4));
    }

    #[test]
    fn day_before_epoch_is_1969_12_31() {
        // The proleptic calendar extends backwards; a caller converting a
        // pre-epoch timestamp must get a real date, not a panic or a zero.
        assert_eq!(epoch_days_to_ymd(-1), (1969, 12, 31));
    }

    #[test]
    fn leap_day_is_a_real_day() {
        // 2024-02-29 is day 19_782. A month-length table that forgets leap
        // years is the classic way this arithmetic goes wrong.
        assert_eq!(epoch_days_to_ymd(19_782), (2024, 2, 29));
    }

    #[test]
    fn century_non_leap_year_is_not_a_leap_year() {
        // 1900 is not a leap year; 2000 is. Day 0 of 1900 is -25_567.
        assert_eq!(epoch_days_to_ymd(-25_567), (1900, 1, 1));
    }
}
