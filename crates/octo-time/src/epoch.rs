//! Epoch sources over **agreed** state, and the epoch-numbering rule the tree's
//! epoch-consuming types require.
//!
//! # What lives here and what does not
//!
//! The two sources are generic: one derives an epoch from an agreed *time*, the
//! other from an agreed *height*. Neither is ORR-specific, which is why they
//! are here rather than in the network crate that uses them.
//!
//! The **minimum epoch length is not here.** RFC-0858 mandates one hour for
//! route rotation, and that is a policy value belonging to the RFC that owns it.
//! Both constructors therefore take the minimum as a parameter, so this crate
//! states no policy of its own and a consumer with a different requirement is
//! not forced to inherit ORR's.
//!
//! # Epoch zero is reserved, so every series starts at 1
//!
//! Two epoch-consuming types in the coordinator substrate make epoch 0
//! **unrepresentable**, and one of them encodes a substrate rule in it: a seat
//! binding refuses a zero epoch because "the advertisement rule is that an
//! advertisement is admissible only when the writer is real, which the substrate
//! expresses as `epoch != 0`", and a nullifier refuses it for the same reason —
//! an uninitialised epoch would otherwise produce a value indistinguishable from
//! a real one.
//!
//! So a source that reported epoch 0 at genesis would hand its consumer a value
//! the consumer is built to read as *unset*: an unreal writer could be
//! advertised, which is precisely what making zero unrepresentable exists to
//! prevent. **Every source here numbers the first epoch 1**, and none can ever
//! report 0. This is not a remap bolted on to dodge a sentinel — it is the
//! epoch numbering the tree's own epoch-consuming types require.
//!
//! # Both refuse in this tree, and that is the point
//!
//! Nothing in this tree produces an agreed time or an agreed finalized height:
//! they are consumed as parameters and observed as values, never emitted. Both
//! sources therefore declare `requires.consensus`, and the registry refuses them
//! on a node that has not declared one. **A source that returns a plausible
//! number when it cannot stand behind it is the defect the clock module exists
//! to prevent.**
//!
//! # What is deliberately not here
//!
//! - **No wall clock is read.** The observation is supplied by the caller.
//! - **No beacon.** An attested beacon's operator can refuse to advance it, which
//!   is a censorship surface, and its signature would have to be verified or
//!   explicitly not verified.
//! - **No writer-term epoch.** The writer election's `term` is genuinely agreed
//!   per shard, but it advances when a writer is elected rather than on a fixed
//!   schedule, so it does not satisfy a "fixed schedule" requirement. It is a
//!   conforming source for a per-shard write fence and **not** for rotation.
//!
//! # Layer discipline
//!
//! Layer B. The observation and the registry come from the caller; this module
//! performs no I/O and reads no clock.

use std::sync::Arc;

use octo_scope::ScopeId;

use crate::clock::{
    ClockCapabilities, ClockError, ClockId, EpochReading, EpochSource, RealTimeRelation,
    Requirements, TimeBounds,
};

/// The epoch value reserved as the "unset" encoding.
///
/// No source may report it, and every epoch-consuming type refuses it. See the
/// module documentation for why reserving it is a substrate rule rather than a
/// sentinel convenience.
pub const RESERVED_EPOCH: u64 = 0;

/// The first epoch any source in this crate reports.
pub const FIRST_EPOCH: u64 = 1;

/// Whether `epoch` is the reserved "unset" value.
///
/// The single statement of the rule, so the coordinator substrate's
/// epoch-consuming types and the sources here cannot drift apart on it.
#[must_use]
pub const fn is_reserved_epoch(epoch: u64) -> bool {
    epoch == RESERVED_EPOCH
}

/// The clock id [`NetworkEpochSource`] answers to.
///
/// In the extension namespace, because it is an allocated source and not one of
/// the three canonical built-ins: "a new clock is an allocation, not a central
/// edit".
pub const NETWORK_EPOCH_CLOCK: ClockId = ClockId(0x0200);

/// Why a [`NetworkEpochSource`] could not be built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NetworkEpochError {
    /// The requested epoch length is below the minimum the caller requires.
    ///
    /// A shorter epoch is refused rather than clamped: clamping would silently
    /// produce an epoch series the caller does not permit, and the caller would
    /// have no way to tell.
    #[error("epoch length {requested_ms} ms is below the required {minimum_ms} ms minimum")]
    EpochTooShort {
        /// What the caller asked for.
        requested_ms: u64,
        /// The minimum the caller requires.
        minimum_ms: u64,
    },
}

/// A source over **agreed** time, deriving an epoch on a fixed schedule.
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
    /// `minimum_epoch_length_ms` is the **caller's** policy floor, not this
    /// crate's. RFC-0858's one hour belongs to RFC-0858, so it is passed in
    /// rather than baked in here.
    ///
    /// # Errors
    /// [`NetworkEpochError::EpochTooShort`] when `epoch_length_ms` is below
    /// `minimum_epoch_length_ms`.
    pub fn new(
        agreed_now_ms: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
        epoch_length_ms: u64,
        precision_ms: u64,
        minimum_epoch_length_ms: u64,
    ) -> Result<Self, NetworkEpochError> {
        if epoch_length_ms < minimum_epoch_length_ms {
            return Err(NetworkEpochError::EpochTooShort {
                requested_ms: epoch_length_ms,
                minimum_ms: minimum_epoch_length_ms,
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
        // The series starts at 1 because epoch 0 is reserved. Unlike the
        // height-derived source, this `+ 1` **can** overflow: the epoch length
        // is only bounded below by whatever minimum the caller passed, so a
        // caller passing 1 makes `now / 1` reach `u64::MAX`. The refusal is
        // therefore real, and it is a refusal rather than a wrap: a wrapped
        // epoch is a small number, and a small epoch is exactly what a wrap
        // would silently hand back.
        let Some(epoch) = (now / self.epoch_length_ms).checked_add(FIRST_EPOCH) else {
            return Err(ClockError::SourceRefused {
                clock: NETWORK_EPOCH_CLOCK,
                reason: "the agreed time yields an epoch above u64::MAX".to_string(),
            });
        };
        Ok(EpochReading {
            epoch,
            real_time: Some(TimeBounds {
                earliest_ms: now.saturating_sub(self.precision_ms),
                latest_ms: now.saturating_add(self.precision_ms),
            }),
        })
    }
}

/// The clock id [`ChainEpochSource`] answers to.
pub const CHAIN_EPOCH_CLOCK: ClockId = ClockId(0x0201);

/// Why a [`ChainEpochSource`] could not be built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ChainEpochError {
    /// A zero-length epoch is not a schedule; it is a division by zero.
    #[error("blocks_per_epoch must be at least 1")]
    ZeroBlocksPerEpoch,
    /// The declared schedule cannot reach the minimum the caller requires.
    ///
    /// Refused rather than clamped, for the same reason
    /// [`NetworkEpochError::EpochTooShort`] is: a clamped schedule would
    /// silently produce an epoch series the caller does not permit.
    #[error("blocks_per_epoch {blocks_per_epoch} at {block_time_ms} ms per block spans {epoch_ms} ms, below the required {minimum_ms} ms minimum")]
    EpochTooShort {
        /// How many blocks the caller wanted per epoch.
        blocks_per_epoch: u64,
        /// The chain's declared block time.
        block_time_ms: u64,
        /// The span the two produce.
        epoch_ms: u64,
        /// The minimum the caller requires.
        minimum_ms: u64,
    },
    /// The declared schedule overflows a `u64` of milliseconds.
    #[error("blocks_per_epoch times block_time_ms overflows u64")]
    ArithmeticOverflow,
    /// The chain's declared reorg depth can roll back a whole epoch.
    ///
    /// A height-derived epoch is monotonically increasing **only** while a reorg
    /// cannot cross an epoch boundary, so an epoch the chain can roll back
    /// entirely is not an epoch a rotation schedule can be valid for.
    #[error("blocks_per_epoch {blocks_per_epoch} is not greater than the declared reorg depth {max_reorg_depth}, so a reorg can roll back a whole epoch")]
    EpochWithinReorgDepth {
        /// How many blocks the caller wanted per epoch.
        blocks_per_epoch: u64,
        /// The chain's declared reorg depth.
        max_reorg_depth: u64,
    },
}

/// A source over an agreed **block height**, deriving the epoch as
/// `finalized_height / blocks_per_epoch`.
///
/// This is the shape a chain deployment can actually satisfy, because it needs
/// no time consensus at all — only the finality rule a chain already has. An
/// epoch schedule never needs wall time; it needs a monotonically advancing
/// **agreed integer**, and a height is one.
///
/// # What it honestly does not claim
///
/// `real_time` is [`RealTimeRelation::None`]: a height says nothing about wall
/// time, so "captured more than N hours ago" is not expressible and the source
/// does not pretend otherwise. The minimum epoch length is enforced against the
/// **declared** block time, which is a deployment parameter and not a
/// measurement — if the chain's real block time drifts above the declared one,
/// the epoch is shorter than this source was built to promise, and the source
/// cannot detect that.
///
/// # The height must be finalized
///
/// The observation function is named `finalized_height` because an unfinalized
/// head can be reorganised away, and a reorg lowers the epoch. The source
/// declares `monotonic: false` for exactly that reason, and the registry's fence
/// refuses the regression rather than trusting it.
///
/// **A regression is not a blip, and this is the cost of deriving an epoch from
/// a chain.** The fence keeps a high-water mark per `(clock, scope)`, so once
/// the epoch has been read at `e`, every read below `e` is refused **until the
/// chain advances back to `e`**. That is deliberate — accepting the regressed
/// epoch would contradict "monotonically increasing" — but it is an
/// availability cost, and it is stated here rather than discovered during an
/// incident.
///
/// The constructor's `max_reorg_depth` parameter bounds how often this can
/// happen at all: it refuses an epoch the chain's declared reorg depth could
/// roll back entirely. It cannot bound a reorg **deeper** than the deployment
/// declared; that case reaches the fence, which refuses.
pub struct ChainEpochSource {
    finalized_height: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    blocks_per_epoch: u64,
}

impl core::fmt::Debug for ChainEpochSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChainEpochSource")
            .field("blocks_per_epoch", &self.blocks_per_epoch)
            .finish_non_exhaustive()
    }
}

impl ChainEpochSource {
    /// Build a source over a caller-supplied finalized block height.
    ///
    /// `block_time_ms` is the chain's **declared** block time. It is used only
    /// to check the schedule against the caller's minimum; the source never
    /// reads a clock and never uses it to derive an epoch.
    ///
    /// `max_reorg_depth` is the chain's **declared** reorg depth, in blocks.
    /// `blocks_per_epoch` MUST be strictly greater than it: otherwise a reorg
    /// of the declared depth crosses an epoch boundary, the epoch goes
    /// backwards, and "monotonically increasing" is not satisfied. This is the
    /// one place a height-derived source can be configured into a state its
    /// consumer forbids, so it is refused here rather than discovered when the
    /// chain reorganises.
    ///
    /// # Errors
    /// [`ChainEpochError::ZeroBlocksPerEpoch`] when `blocks_per_epoch` is zero,
    /// [`ChainEpochError::ArithmeticOverflow`] when the span does not fit a
    /// `u64`, [`ChainEpochError::EpochTooShort`] when the declared span is
    /// below `minimum_epoch_length_ms`, and
    /// [`ChainEpochError::EpochWithinReorgDepth`] when the epoch is not longer
    /// than the declared reorg depth.
    pub fn new(
        finalized_height: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
        blocks_per_epoch: u64,
        block_time_ms: u64,
        max_reorg_depth: u64,
        minimum_epoch_length_ms: u64,
    ) -> Result<Self, ChainEpochError> {
        if blocks_per_epoch == 0 {
            return Err(ChainEpochError::ZeroBlocksPerEpoch);
        }
        let epoch_ms = blocks_per_epoch
            .checked_mul(block_time_ms)
            .ok_or(ChainEpochError::ArithmeticOverflow)?;
        if epoch_ms < minimum_epoch_length_ms {
            return Err(ChainEpochError::EpochTooShort {
                blocks_per_epoch,
                block_time_ms,
                epoch_ms,
                minimum_ms: minimum_epoch_length_ms,
            });
        }
        if blocks_per_epoch <= max_reorg_depth {
            return Err(ChainEpochError::EpochWithinReorgDepth {
                blocks_per_epoch,
                max_reorg_depth,
            });
        }
        Ok(Self {
            finalized_height,
            blocks_per_epoch,
        })
    }

    /// How many blocks one epoch spans.
    #[must_use]
    pub const fn blocks_per_epoch(&self) -> u64 {
        self.blocks_per_epoch
    }
}

impl EpochSource for ChainEpochSource {
    fn id(&self) -> ClockId {
        CHAIN_EPOCH_CLOCK
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            // A height carries no relation to wall time. Saying otherwise would
            // be an overclaim the clock module exists to prevent.
            real_time: RealTimeRelation::None,
            // A reorg can lower the finalized height, so the epoch can go
            // backwards. The registry's fence is what refuses that.
            monotonic: false,
            // No Byzantine fault-tolerance claim: finality is the chain's
            // property, not this source's, and claiming it here would be a
            // claim this type cannot check.
            byzantine_tolerance_bps: None,
            // The height is consensus-derived, so the source requires one.
            requires: Requirements {
                consensus: true,
                ..Requirements::NONE
            },
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        let Some(height) = (self.finalized_height)() else {
            return Err(ClockError::SourceRefused {
                clock: CHAIN_EPOCH_CLOCK,
                reason: "no finalized block height is available: nothing in this tree produces one"
                    .to_string(),
            });
        };
        // The series starts at 1, because epoch 0 is reserved as the "unset"
        // encoding. This `+ 1` **can** overflow: `blocks_per_epoch` of 1 is
        // admissible (with a one-hour block time and a declared reorg depth of
        // 0), so a height of `u64::MAX` yields `u64::MAX + 1`. The refusal is
        // real, and it is a refusal rather than a wrap: a wrapped epoch would be
        // a small number, and a small epoch is exactly what a wrap would
        // silently hand back.
        let Some(epoch) = (height / self.blocks_per_epoch).checked_add(FIRST_EPOCH) else {
            return Err(ClockError::SourceRefused {
                clock: CHAIN_EPOCH_CLOCK,
                reason: "the finalized height yields an epoch above u64::MAX".to_string(),
            });
        };
        Ok(EpochReading {
            epoch,
            real_time: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ClockRegistry, Provided};

    /// RFC-0858's floor, used by the tests below as the caller policy would be.
    const ONE_HOUR_MS: u64 = 3_600_000;

    fn scope() -> ScopeId {
        ScopeId::new(octo_scope::ScopeKind::MISSION, [0x42; 32])
    }

    fn agreeing(ms: u64) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(move || Some(ms))
    }

    fn absent() -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(|| None)
    }

    fn height(h: u64) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(move || Some(h))
    }

    fn no_height() -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(|| None)
    }

    #[test]
    fn the_reserved_epoch_is_zero_and_the_first_epoch_is_one() {
        assert!(is_reserved_epoch(0));
        assert!(!is_reserved_epoch(1));
        assert_eq!(RESERVED_EPOCH, 0);
        assert_eq!(FIRST_EPOCH, 1);
    }

    /// The floor is the caller's, so a caller with a shorter requirement is not
    /// forced to inherit RFC-0858's one hour.
    #[test]
    fn the_minimum_epoch_length_is_the_callers_policy() {
        // A one-minute epoch is refused under the one-hour floor...
        assert!(NetworkEpochSource::new(agreeing(0), 60_000, 1, ONE_HOUR_MS).is_err());
        // ...and admitted when the caller asks for a one-minute floor.
        assert!(NetworkEpochSource::new(agreeing(0), 60_000, 1, 60_000).is_ok());
    }

    #[test]
    fn an_epoch_shorter_than_the_required_minimum_is_refused() {
        let err = NetworkEpochSource::new(agreeing(0), ONE_HOUR_MS - 1, 1, ONE_HOUR_MS)
            .expect_err("below the required minimum");
        assert_eq!(
            err,
            NetworkEpochError::EpochTooShort {
                requested_ms: ONE_HOUR_MS - 1,
                minimum_ms: ONE_HOUR_MS,
            }
        );
        // The boundary itself is admissible.
        assert!(NetworkEpochSource::new(agreeing(0), ONE_HOUR_MS, 1, ONE_HOUR_MS).is_ok());
    }

    #[test]
    fn the_epoch_advances_on_the_fixed_schedule() {
        let source =
            NetworkEpochSource::new(agreeing(7 * ONE_HOUR_MS + 12), ONE_HOUR_MS, 5, ONE_HOUR_MS)
                .expect("at the minimum");
        let reading = source.read(&scope()).expect("an agreed observation exists");
        // The series starts at 1, so seven elapsed epochs is epoch 8.
        assert_eq!(reading.epoch, 8);
        assert_eq!(
            reading.real_time,
            Some(TimeBounds {
                earliest_ms: 7 * ONE_HOUR_MS + 12 - 5,
                latest_ms: 7 * ONE_HOUR_MS + 12 + 5,
            })
        );
    }

    /// The state of this tree: no agreed time exists, so the source refuses
    /// rather than inventing an epoch.
    #[test]
    fn an_absent_agreed_time_is_refused_not_zero() {
        let source =
            NetworkEpochSource::new(absent(), ONE_HOUR_MS, 5, ONE_HOUR_MS).expect("at the minimum");
        let err = source.read(&scope()).expect_err("nothing to derive from");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }

    /// With an injected minimum of 1 the `+ 1` genuinely overflows, so the
    /// refusal branch is reachable and is a real gate.
    #[test]
    fn an_epoch_that_would_overflow_is_refused_not_wrapped() {
        let source = NetworkEpochSource::new(agreeing(u64::MAX), 1, 0, 1).expect("minimum of 1");
        let err = source
            .read(&scope())
            .expect_err("u64::MAX + 1 does not fit");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }

    /// A node that has not declared a consensus cannot use this source, even
    /// if the observation function would have returned a value.
    #[test]
    fn a_node_without_a_consensus_is_refused_the_source() {
        let source = NetworkEpochSource::new(agreeing(ONE_HOUR_MS), ONE_HOUR_MS, 5, ONE_HOUR_MS)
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

    /// A chain whose declared schedule cannot reach the required minimum is
    /// refused, not clamped.
    #[test]
    fn a_chain_epoch_that_cannot_reach_the_minimum_is_refused() {
        // 10 blocks at 6 seconds each is one minute.
        let err = ChainEpochSource::new(height(0), 10, 6_000, 0, ONE_HOUR_MS)
            .expect_err("one minute is below the required minimum");
        assert_eq!(
            err,
            ChainEpochError::EpochTooShort {
                blocks_per_epoch: 10,
                block_time_ms: 6_000,
                epoch_ms: 60_000,
                minimum_ms: ONE_HOUR_MS
            }
        );

        // The boundary itself is admissible: 600 blocks at 6s is exactly one hour.
        assert!(ChainEpochSource::new(height(0), 600, 6_000, 12, ONE_HOUR_MS).is_ok());
    }

    /// A zero-length epoch is a division by zero, so it is refused rather than
    /// producing a panic at read time.
    #[test]
    fn a_zero_length_chain_epoch_is_refused() {
        assert_eq!(
            ChainEpochSource::new(height(0), 0, 6_000, 0, ONE_HOUR_MS)
                .expect_err("zero blocks per epoch"),
            ChainEpochError::ZeroBlocksPerEpoch
        );
    }

    /// A declared schedule that overflows is refused rather than wrapping into
    /// a span that looks admissible.
    #[test]
    fn an_overflowing_chain_schedule_is_refused() {
        assert_eq!(
            ChainEpochSource::new(height(0), u64::MAX, u64::MAX, 0, ONE_HOUR_MS)
                .expect_err("the product does not fit a u64"),
            ChainEpochError::ArithmeticOverflow
        );
    }

    /// The epoch advances with the finalized height, and claims no relation to
    /// wall time — which is what a height can honestly say.
    #[test]
    fn the_chain_epoch_follows_the_finalized_height() {
        let source =
            ChainEpochSource::new(height(1_500), 600, 6_000, 12, ONE_HOUR_MS).expect("one hour");
        let reading = source.read(&scope()).expect("a finalized height exists");
        // 1500 / 600 is two elapsed epochs, which is epoch 3.
        assert_eq!(reading.epoch, 3);
        assert_eq!(
            reading.real_time, None,
            "a height carries no real-time relation"
        );
        assert_eq!(source.blocks_per_epoch(), 600);
    }

    /// The state of this tree: no chain head producer exists, so the source
    /// refuses rather than inventing an epoch.
    #[test]
    fn an_absent_finalized_height_is_refused_not_zero() {
        let source =
            ChainEpochSource::new(no_height(), 600, 6_000, 12, ONE_HOUR_MS).expect("one hour");
        let err = source.read(&scope()).expect_err("nothing to derive from");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }

    /// The source requires a consensus, and the registry refuses it on a node
    /// that has not declared one — the height is consensus-derived.
    #[test]
    fn a_node_without_a_consensus_is_refused_the_chain_source() {
        let source =
            ChainEpochSource::new(height(1_500), 600, 6_000, 12, ONE_HOUR_MS).expect("one hour");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");
        let err = registry
            .now(CHAIN_EPOCH_CLOCK, &scope(), &Provided::NOTHING)
            .expect_err("no consensus declared");
        assert!(
            matches!(err, ClockError::UnsatisfiedRequirement { .. }),
            "expected UnsatisfiedRequirement, got {err:?}"
        );
    }

    /// A reorg can lower the finalized height, so the epoch can regress — and
    /// the registry's fence refuses it rather than trusting the source.
    #[test]
    fn a_reorg_that_lowers_the_height_is_refused_by_the_fence() {
        let cell = Arc::new(std::sync::atomic::AtomicU64::new(1_500));
        let observed = Arc::clone(&cell);
        let source = ChainEpochSource::new(
            Arc::new(move || Some(observed.load(std::sync::atomic::Ordering::SeqCst))),
            600,
            6_000,
            12,
            ONE_HOUR_MS,
        )
        .expect("one hour");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");

        let provided = Provided {
            consensus: true,
            ..Provided::NOTHING
        };
        assert_eq!(
            registry
                .now(CHAIN_EPOCH_CLOCK, &scope(), &provided)
                .expect("first read")
                .epoch,
            3
        );

        // A reorg drops the finalized height into the previous epoch.
        cell.store(300, std::sync::atomic::Ordering::SeqCst);
        let err = registry
            .now(CHAIN_EPOCH_CLOCK, &scope(), &provided)
            .expect_err("the epoch went backwards");
        assert!(
            matches!(err, ClockError::EpochRegressed { .. }),
            "expected EpochRegressed, got {err:?}"
        );
    }

    /// A regression is not a blip: the fence holds until the chain advances
    /// back to the high-water epoch. This is the availability cost of deriving
    /// an epoch from a chain, and it is asserted rather than left implicit.
    #[test]
    fn a_regressed_epoch_stays_refused_until_the_chain_catches_up() {
        let cell = Arc::new(std::sync::atomic::AtomicU64::new(1_500));
        let observed = Arc::clone(&cell);
        let source = ChainEpochSource::new(
            Arc::new(move || Some(observed.load(std::sync::atomic::Ordering::SeqCst))),
            600,
            6_000,
            12,
            ONE_HOUR_MS,
        )
        .expect("one hour");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");
        let provided = Provided {
            consensus: true,
            ..Provided::NOTHING
        };

        // Epoch 3 is read once, and becomes the high-water mark.
        assert_eq!(
            registry
                .now(CHAIN_EPOCH_CLOCK, &scope(), &provided)
                .expect("epoch 3")
                .epoch,
            3
        );

        // The chain reorgs down. Every read below the mark is refused, and
        // staying refused is the point — it is not a one-shot error.
        for h in [600_u64, 599, 0] {
            cell.store(h, std::sync::atomic::Ordering::SeqCst);
            assert!(
                matches!(
                    registry.now(CHAIN_EPOCH_CLOCK, &scope(), &provided),
                    Err(ClockError::EpochRegressed { .. })
                ),
                "height {h} must stay refused"
            );
        }

        // Once the chain advances back to the high-water epoch, reads resume.
        cell.store(1_200, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            registry
                .now(CHAIN_EPOCH_CLOCK, &scope(), &provided)
                .expect("the chain has caught up")
                .epoch,
            3
        );
    }

    /// An epoch the declared reorg depth could roll back entirely is refused at
    /// construction, because such an epoch cannot satisfy "monotonically
    /// increasing" in the first place.
    #[test]
    fn an_epoch_the_declared_reorg_depth_can_roll_back_is_refused() {
        let err = ChainEpochSource::new(height(0), 12, 600_000, 12, ONE_HOUR_MS)
            .expect_err("a reorg of the declared depth crosses the boundary");
        assert_eq!(
            err,
            ChainEpochError::EpochWithinReorgDepth {
                blocks_per_epoch: 12,
                max_reorg_depth: 12,
            }
        );
    }

    /// Epoch 0 is reserved as the "unset" encoding, so neither source may ever
    /// report it — not even at genesis, where the raw division would yield zero.
    #[test]
    fn neither_source_ever_reports_epoch_zero() {
        let network =
            NetworkEpochSource::new(agreeing(0), ONE_HOUR_MS, 5, ONE_HOUR_MS).expect("admissible");
        assert_eq!(
            network.read(&scope()).expect("an observation exists").epoch,
            1
        );

        let chain =
            ChainEpochSource::new(height(0), 600, 6_000, 12, ONE_HOUR_MS).expect("admissible");
        assert_eq!(chain.read(&scope()).expect("a height exists").epoch, 1);
    }

    /// A chain epoch that would overflow is refused rather than wrapped.
    #[test]
    fn a_chain_epoch_that_would_overflow_is_refused_not_wrapped() {
        let source = ChainEpochSource::new(height(u64::MAX), 1, ONE_HOUR_MS, 0, ONE_HOUR_MS)
            .expect("one block per hour is admissible at reorg depth 0");
        let err = source
            .read(&scope())
            .expect_err("u64::MAX + 1 does not fit");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }
}
