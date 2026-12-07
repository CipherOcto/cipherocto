//! The network epoch source, and the wire from the clock registry to route
//! rotation (RFC-0858 §9, §Operational Requirements; RFC-0850 §R-Epoch;
//! RFC-0855p-b §R-Clock).
//!
//! # What this is
//!
//! RFC-0858 requires a source to build routes against **the network's epoch** —
//! "a monotonically increasing u64 that the network advances on a fixed
//! schedule" — and forbids a locally invented one. RFC-0850 §5.3 forbids
//! consensus ordering depending on NTP, platform timestamps or the local system
//! clock. So [`BoundedLocalClock`](octo_coordinator_types::clock::BoundedLocalClock)
//! is **not** a conforming source for this RFC: it declares
//! `requires.local_clock`, which is exactly the dependence §5.3 prohibits.
//!
//! What is missing is a source over **agreed** time. [`NetworkEpochSource`] is
//! that shape: it derives `epoch = agreed_now_ms / epoch_length_ms` from a
//! caller-supplied *agreed* observation, and it refuses when no agreed
//! observation is available.
//!
//! # It refuses in this tree, and that is the point
//!
//! Nothing in this tree produces an agreed time. RFC-0850 §R-Epoch says so
//! plainly: `block_height` and `chain_block_height` are consumed as parameters
//! and observed as values, never emitted. So [`NetworkEpochSource`] declares
//! `requires.consensus`, and the registry refuses it on any node that has not
//! declared one. **A source that returns a plausible number when it cannot
//! stand behind it is the defect RFC-0855p-b §R-Clock-2 exists to prevent.**
//!
//! This module therefore does not make the epoch available. It makes the
//! **absence** of the epoch a runtime refusal instead of an unsatisfiable
//! requirement buried in prose, and it is shaped so that when a consensus
//! exists the source works without a protocol change.
//!
//! # What is deliberately not here
//!
//! - **No wall clock is read.** The observation is supplied by the caller.
//! - **No beacon.** An attested beacon's operator can refuse to advance it, which
//!   is a censorship surface, and its signature would have to be verified or
//!   explicitly not verified. RFC-0855p-b §R-Clock-7 keeps it out.
//! - **No writer-term epoch.** The writer election's `term` is genuinely agreed
//!   per shard, but it advances when a writer is elected rather than on a fixed
//!   schedule, so it does not satisfy §9's "fixed schedule" or the one-hour
//!   minimum. It is a conforming source for a per-shard write fence and **not**
//!   for route rotation.
//!
//! # Layer discipline
//!
//! Layer C. The observation and the registry come from the caller; this module
//! performs no I/O and reads no clock.

use std::sync::Arc;

use octo_coordinator_types::candidacy::ScopeId;
use octo_coordinator_types::clock::{
    ClockCapabilities, ClockError, ClockId, ClockRegistry, EpochReading, EpochSource, Provided,
    RealTimeRelation, Requirements, TimeBounds,
};

/// The minimum epoch length RFC-0858 §Operational Requirements permits, in
/// milliseconds: "at least **1 hour**".
pub const MIN_EPOCH_LENGTH_MS: u64 = 3_600_000;

/// The clock id [`NetworkEpochSource`] answers to.
///
/// In the extension namespace, because it is this RFC's source and not one of
/// the three canonical built-ins. RFC-0855p-b §R-Clock-1: "a new clock is an
/// allocation, not a central edit".
pub const NETWORK_EPOCH_CLOCK: ClockId = ClockId(0x0200);

/// Why a [`NetworkEpochSource`] could not be built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NetworkEpochError {
    /// The requested epoch length is below RFC-0858's one-hour minimum.
    ///
    /// A shorter epoch is refused rather than clamped: clamping would silently
    /// produce an epoch series this RFC does not permit, and the caller would
    /// have no way to tell.
    #[error("epoch length {requested_ms} ms is below RFC-0858's {minimum_ms} ms minimum")]
    EpochTooShort {
        /// What the caller asked for.
        requested_ms: u64,
        /// The minimum this RFC permits.
        minimum_ms: u64,
    },
}

/// A source over **agreed** time, deriving the network epoch on a fixed
/// schedule.
///
/// The observation function returns `None` when no agreed time is available.
/// That is not an error case to be smoothed over — it is the state of this tree
/// today, and the source refuses.
pub struct NetworkEpochSource {
    agreed_now_ms: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    epoch_length_ms: u64,
    precision_ms: u64,
}

impl core::fmt::Debug for NetworkEpochSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NetworkEpochSource")
            .field("epoch_length_ms", &self.epoch_length_ms)
            .field("precision_ms", &self.precision_ms)
            .finish_non_exhaustive()
    }
}

impl NetworkEpochSource {
    /// Build a source over a caller-supplied agreed-time observation.
    ///
    /// `precision_ms` is the caller's bound on how far the agreed observation
    /// may be from true time. No inter-node skew has been measured in this
    /// tree, so there is no default to offer and the caller must state one.
    ///
    /// # Errors
    /// [`NetworkEpochError::EpochTooShort`] when `epoch_length_ms` is below
    /// [`MIN_EPOCH_LENGTH_MS`].
    pub fn new(
        agreed_now_ms: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
        epoch_length_ms: u64,
        precision_ms: u64,
    ) -> Result<Self, NetworkEpochError> {
        if epoch_length_ms < MIN_EPOCH_LENGTH_MS {
            return Err(NetworkEpochError::EpochTooShort {
                requested_ms: epoch_length_ms,
                minimum_ms: MIN_EPOCH_LENGTH_MS,
            });
        }
        Ok(Self {
            agreed_now_ms,
            epoch_length_ms,
            precision_ms,
        })
    }

    /// The epoch length this source advances on.
    #[must_use]
    pub const fn epoch_length_ms(&self) -> u64 {
        self.epoch_length_ms
    }
}

impl EpochSource for NetworkEpochSource {
    fn id(&self) -> ClockId {
        NETWORK_EPOCH_CLOCK
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::Bounded {
                precision_ms: self.precision_ms,
            },
            // The epoch is derived from a division, so a *decreasing* agreed
            // time would regress it. The source does not guarantee monotonicity;
            // the registry's fence is what refuses a regression.
            monotonic: false,
            // No Byzantine fault-tolerance claim: nothing here is a consensus,
            // and claiming one would be the overclaim this crate refuses.
            byzantine_tolerance_bps: None,
            // The honest declaration. An agreed time is what a consensus
            // provides, so the source requires one, and the registry refuses it
            // on a node that declares it has none.
            requires: Requirements {
                consensus: true,
                ..Requirements::NONE
            },
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        let Some(now) = (self.agreed_now_ms)() else {
            return Err(ClockError::SourceRefused {
                clock: NETWORK_EPOCH_CLOCK,
                reason: "no agreed network time is available: nothing in this tree produces one"
                    .to_string(),
            });
        };
        Ok(EpochReading {
            epoch: now / self.epoch_length_ms,
            real_time: Some(TimeBounds {
                earliest_ms: now.saturating_sub(self.precision_ms),
                latest_ms: now.saturating_add(self.precision_ms),
            }),
        })
    }
}

/// Why a rotation decision could not be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RotationReadError {
    /// The clock registry refused to produce an epoch.
    ///
    /// RFC-0858's source-side rule: "A source that cannot learn the network's
    /// epoch MUST NOT construct a route", and it MUST NOT default to epoch zero
    /// either — `0` is a valid epoch at genesis, so defaulting would silently
    /// construct routes that are invalid on arrival.
    #[error("cannot learn the network's epoch, so no rotation decision may be made")]
    NoEpoch(#[from] ClockError),
}

/// Whether the rotator should rotate, reading the epoch from `registry`.
///
/// This is the wire from the clock toolbox to route rotation. It is
/// deliberately fallible: [`RouteRotator::should_rotate`] keeps its pure
/// epoch-parameter form for callers that already hold an epoch, and this
/// function is the one that goes and gets one.
///
/// A refusal is **not** converted to `false`. Returning `false` would mean "no
/// rotation needed", which is a decision — and RFC-0858 forbids making one
/// without the network's epoch.
pub fn should_rotate_at(
    rotator: &crate::orr::route::RouteRotator,
    registry: &ClockRegistry,
    clock: ClockId,
    scope: &ScopeId,
    provided: &Provided,
) -> Result<bool, RotationReadError> {
    let reading = registry.now(clock, scope, provided)?;
    Ok(rotator.should_rotate(reading.epoch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orr::route::{RotationConfig, RotationTrigger, RouteRotator};
    use octo_coordinator_types::clock::ClockRegistry;

    fn scope() -> ScopeId {
        ScopeId::new(
            octo_coordinator_types::candidacy::ScopeKind::MISSION,
            [0x42; 32],
        )
    }

    fn agreeing(ms: u64) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(move || Some(ms))
    }

    fn absent() -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(|| None)
    }

    #[test]
    fn an_epoch_shorter_than_one_hour_is_refused() {
        let err = NetworkEpochSource::new(agreeing(0), MIN_EPOCH_LENGTH_MS - 1, 1)
            .expect_err("below the RFC's minimum");
        assert_eq!(
            err,
            NetworkEpochError::EpochTooShort {
                requested_ms: MIN_EPOCH_LENGTH_MS - 1,
                minimum_ms: MIN_EPOCH_LENGTH_MS,
            }
        );
        // The boundary itself is admissible.
        assert!(NetworkEpochSource::new(agreeing(0), MIN_EPOCH_LENGTH_MS, 1).is_ok());
    }

    #[test]
    fn the_epoch_advances_on_the_fixed_schedule() {
        let source = NetworkEpochSource::new(
            agreeing(7 * MIN_EPOCH_LENGTH_MS + 12),
            MIN_EPOCH_LENGTH_MS,
            5,
        )
        .expect("at the minimum");
        let reading = source.read(&scope()).expect("an agreed observation exists");
        assert_eq!(reading.epoch, 7);
        assert_eq!(
            reading.real_time,
            Some(TimeBounds {
                earliest_ms: 7 * MIN_EPOCH_LENGTH_MS + 12 - 5,
                latest_ms: 7 * MIN_EPOCH_LENGTH_MS + 12 + 5,
            })
        );
    }

    /// The state of this tree: no agreed time exists, so the source refuses
    /// rather than inventing an epoch.
    #[test]
    fn an_absent_agreed_time_is_refused_not_zero() {
        let source =
            NetworkEpochSource::new(absent(), MIN_EPOCH_LENGTH_MS, 5).expect("at the minimum");
        let err = source.read(&scope()).expect_err("nothing to derive from");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }

    /// A node that has not declared a consensus cannot use this source, even
    /// if the observation function would have returned a value.
    #[test]
    fn a_node_without_a_consensus_is_refused_the_source() {
        let source = NetworkEpochSource::new(agreeing(MIN_EPOCH_LENGTH_MS), MIN_EPOCH_LENGTH_MS, 5)
            .expect("at the minimum");
        let registry = ClockRegistry::new();
        registry
            .register(Arc::new(source))
            .expect("the id is in the extension namespace");
        let err = registry
            .now(NETWORK_EPOCH_CLOCK, &scope(), &Provided::NOTHING)
            .expect_err("no consensus declared");
        assert!(
            matches!(err, ClockError::UnsatisfiedRequirement { .. }),
            "expected UnsatisfiedRequirement, got {err:?}"
        );
    }

    /// With a consensus declared and an agreed observation present, the wired
    /// path produces a decision.
    #[test]
    fn the_wired_path_reads_the_epoch_and_decides() {
        let source =
            NetworkEpochSource::new(agreeing(10 * MIN_EPOCH_LENGTH_MS), MIN_EPOCH_LENGTH_MS, 5)
                .expect("at the minimum");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");

        let mut rotator = RouteRotator::new(RotationConfig {
            trigger: RotationTrigger::TimeBased,
            interval: 2,
            ..RotationConfig::default()
        });
        rotator.set_route([0x01; 32], 0);

        let provided = Provided {
            consensus: true,
            ..Provided::NOTHING
        };
        assert!(should_rotate_at(
            &rotator,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &provided
        )
        .expect("a consensus is declared"));
    }

    /// A refusal is not a decision: it must not become `false`.
    #[test]
    fn a_refusal_is_not_a_negative_decision() {
        let rotator = RouteRotator::new(RotationConfig {
            trigger: RotationTrigger::TimeBased,
            interval: 2,
            ..RotationConfig::default()
        });
        let registry = ClockRegistry::new();
        let err = should_rotate_at(
            &rotator,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &Provided::NOTHING,
        )
        .expect_err("no source is registered");
        assert!(matches!(
            err,
            RotationReadError::NoEpoch(ClockError::UnregisteredClock { .. })
        ));
    }
}
