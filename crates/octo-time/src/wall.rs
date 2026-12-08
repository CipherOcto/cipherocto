//! Wall-clock observation: what time this node thinks it is.
//!
//! # Why this is not the same thing as an epoch clock
//!
//! The [`clock`](crate::clock) module answers "what epoch does the network
//! agree on", and an answer there is only usable if some consensus produced it.
//! This module answers a strictly local question: what does *this node's* clock
//! say. Caveat expiry, lease timeouts and staleness bounds need the local
//! answer and must never be given the agreed one, because a local observation
//! is exactly what an epoch source is forbidden to substitute for.
//!
//! # Why it moved here
//!
//! It used to live in `octo-cap-macaroon`, which had hand-rolled its own
//! `Clock` trait because the RFC it implemented referenced one that did not
//! exist on disk. That made two clock abstractions in one tree, and the second
//! one is always the one that drifts: a consumer could not ask "which clock
//! does this crate mean" without knowing which crate it was reading.
//!
//! # Layer discipline
//!
//! Layer B: one trait and three implementations. [`SystemClock`] is the only
//! place in this crate that reads the operating system clock, and it is the
//! only reason this module is not pure.

use std::sync::atomic::{AtomicU64, Ordering};

/// Wall-clock abstraction. Returns Unix time in milliseconds.
///
/// # Why there are three methods
///
/// [`unix_millis`](WallClock::unix_millis) is fail-soft and is what a caveat
/// evaluator wants: a misconfigured host clock should make a token refuse,
/// not abort the process.
///
/// [`try_unix_millis`](WallClock::try_unix_millis) is the refusing form. It
/// exists because one consumer needs the difference between "the clock says
/// 1970" and "the clock is unusable": `octo-reputation`'s freshness gate
/// treats a zero timestamp as fresh for any snapshot, so a frozen or
/// pre-epoch clock is a security bypass there and must not be silently
/// smoothed into a zero. That refusal belongs in the canonical home rather
/// than in each consumer that needs it.
///
/// [`unix_nanos`](WallClock::unix_nanos) is the same question at a finer
/// unit. The tree reads sub-millisecond time in one named helper; a clock
/// that can only answer in milliseconds would leave that consumer reading
/// the operating system itself.
pub trait WallClock: Send + Sync {
    /// Current Unix time in milliseconds. `0` when the host clock is before
    /// the Unix epoch.
    fn unix_millis(&self) -> u64;

    /// Current Unix time in milliseconds, or `None` when the clock cannot
    /// answer — a host clock set before the Unix epoch.
    ///
    /// A clock that always knows the time (a pinned or manually driven one)
    /// always answers `Some`.
    fn try_unix_millis(&self) -> Option<u64>;

    /// Current Unix time in nanoseconds. `0` when the host clock is before
    /// the Unix epoch. Saturates rather than wrapping.
    fn unix_nanos(&self) -> u64;
}

/// System clock backed by `std::time::SystemTime`.
///
/// A clock that reads a value before the Unix epoch returns `0` rather than
/// panicking: a caveat evaluator asked whether a token expired should refuse,
/// not abort the process, because the host clock is misconfigured. A consumer
/// that must distinguish that case calls
/// [`try_unix_millis`](WallClock::try_unix_millis) instead.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl WallClock for SystemClock {
    fn unix_millis(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    fn try_unix_millis(&self) -> Option<u64> {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_millis() as u64)
    }

    fn unix_nanos(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
            .unwrap_or(0)
    }
}

/// Fixed clock for tests and deterministic replay.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock {
    /// Pinned millis-unix value.
    pub millis: u64,
}

impl FixedClock {
    /// A clock pinned to `millis`.
    #[must_use]
    pub const fn new(millis: u64) -> Self {
        Self { millis }
    }
}

impl WallClock for FixedClock {
    fn unix_millis(&self) -> u64 {
        self.millis
    }

    fn try_unix_millis(&self) -> Option<u64> {
        Some(self.millis)
    }

    fn unix_nanos(&self) -> u64 {
        self.millis.saturating_mul(1_000_000)
    }
}

/// A wall clock the caller moves, for tests that need time to pass.
///
/// Two crates were hand-rolling this shape — `octo-protocol` called it
/// `MockClock` and `octo-governance` called it `FixedClock` — and both needed
/// the same thing: a clock that is deterministic, thread-safe, and advanceable
/// without an external lock. It lives here because a need two crates share is
/// exactly what this crate is for.
///
/// Interior mutability via `AtomicU64`, so an async dispatcher can advance time
/// while holding only `&self`.
#[derive(Debug)]
pub struct ManualClock {
    millis: AtomicU64,
}

impl ManualClock {
    /// A clock starting at `millis`.
    #[must_use]
    pub fn new(millis: u64) -> Self {
        Self {
            millis: AtomicU64::new(millis),
        }
    }

    /// Advance by `delta_ms`. Returns the new value.
    ///
    /// Saturates rather than wrapping: a test that advances past `u64::MAX`
    /// gets a clock stuck at the end of time, not one that has silently
    /// travelled back to the beginning and made an expired token look live.
    pub fn advance(&self, delta_ms: u64) -> u64 {
        let mut now = self.millis.load(Ordering::SeqCst);
        loop {
            let next = now.saturating_add(delta_ms);
            match self
                .millis
                .compare_exchange_weak(now, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return next,
                Err(actual) => now = actual,
            }
        }
    }

    /// Set the clock to `millis`.
    pub fn set(&self, millis: u64) {
        self.millis.store(millis, Ordering::SeqCst);
    }
}

impl WallClock for ManualClock {
    fn unix_millis(&self) -> u64 {
        self.millis.load(Ordering::SeqCst)
    }

    fn try_unix_millis(&self) -> Option<u64> {
        Some(self.unix_millis())
    }

    fn unix_nanos(&self) -> u64 {
        self.unix_millis().saturating_mul(1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_returns_pinned_value() {
        let c = FixedClock::new(1_700_000_000_000);
        assert_eq!(c.unix_millis(), 1_700_000_000_000);
    }

    #[test]
    fn system_clock_returns_nonzero_post_epoch() {
        let c = SystemClock;
        let ms = c.unix_millis();
        // 2021-01-01 = 1_609_459_200_000ms. Anything below that is a clock bug.
        assert!(
            ms > 1_609_459_200_000,
            "system clock should be after 2021: got {ms}"
        );
    }

    #[test]
    fn clock_is_object_safe() {
        // Compile-time check: `&dyn WallClock` is the canonical signature.
        fn _accept(_c: &dyn WallClock) {}
        _accept(&SystemClock);
        _accept(&FixedClock::new(0));
        _accept(&ManualClock::new(0));
    }

    #[test]
    fn manual_clock_starts_advances_and_sets() {
        let c = ManualClock::new(1_000);
        assert_eq!(c.unix_millis(), 1_000);
        assert_eq!(c.advance(500), 1_500);
        assert_eq!(c.unix_millis(), 1_500);
        c.set(10_000);
        assert_eq!(c.unix_millis(), 10_000);
    }

    #[test]
    fn manual_clock_saturates_instead_of_wrapping() {
        let c = ManualClock::new(u64::MAX - 10);
        // A wrapping add would put this clock back near zero, which would make
        // an expired caveat read as live.
        assert_eq!(c.advance(1_000), u64::MAX);
        assert_eq!(c.unix_millis(), u64::MAX);
    }

    #[test]
    fn a_clock_that_always_knows_the_time_always_answers_some() {
        // The refusing form exists for a host clock that cannot answer. A
        // pinned or manually driven clock always can, so it must never report
        // the clock as unusable.
        assert_eq!(FixedClock::new(0).try_unix_millis(), Some(0));
        assert_eq!(ManualClock::new(7).try_unix_millis(), Some(7));
        // A live system clock is after the epoch, so it answers too. If this
        // ever fails the host clock is wrong, which is the case the method
        // exists to surface.
        assert!(SystemClock.try_unix_millis().is_some());
    }

    #[test]
    fn nanos_are_millis_scaled_and_saturating() {
        assert_eq!(FixedClock::new(1_500).unix_nanos(), 1_500_000_000);
        // A pinned clock at the end of time must not wrap to a small value.
        assert_eq!(FixedClock::new(u64::MAX).unix_nanos(), u64::MAX);
        assert_eq!(ManualClock::new(2).unix_nanos(), 2_000_000);
    }

    #[test]
    fn system_clock_nanos_are_after_2021() {
        assert!(SystemClock.unix_nanos() > 1_609_459_200_000_000_000);
    }
}
