//! The clock as a **toolbox**: an epoch source is a registered, capability-
//! declaring implementation, chosen per scope by governance.
//!
//! # Why a registry and not a protocol
//!
//! The clock-consensus study surveyed BFT Time, Proof of History, PBTS and
//! TrueTime, and the global-proposer analysis then established that PBTS is
//! **not a clock** — it is a modification of Tendermint's consensus whose
//! guarantees are stated in the proposer's voting power. So "adopt PBTS" is not
//! a clock decision; it is a decision to have a consensus.
//!
//! The right shape for the epoch is therefore not "pick the best clock" but
//! "make the clock a choice", because which clock a scope needs depends on what
//! the scope is for: a nullifier set needs *agreement*, a capture shelf-life
//! needs a *real-time relation*, and a per-shard write fence needs only a
//! *monotone term*.
//!
//! So: an open [`ClockId`], a [`ClockRegistry`], an [`EpochSource`] trait, and
//! three built-ins that each declare honestly what they cannot do.
//!
//! # A reading is an interval, not an integer
//!
//! [`EpochSource::read`] returns an [`EpochReading`] carrying an optional
//! [`TimeBounds`]. This is TrueTime's transferable lesson: a source that cannot
//! say how wrong it might be is a source whose output cannot be bounded. The
//! uncertainty is a value, not an assumption, so a consumer can decide whether
//! the width is acceptable for its use.
//!
//! # The registry is where the gates live
//!
//! A source's [`ClockCapabilities`] are a claim; the registry checks the claim
//! against the reading **and** against what the caller says it can provide.
//! Three gates, each of which can fail:
//!
//! 1. **Consistency** — a reading that carries real-time bounds from a source
//!    declaring no real-time relation is refused, and vice versa. The bounds'
//!    width must fit the declared precision.
//! 2. **Requirements** — a source that needs a validator set or a consensus
//!    refuses unless the caller's [`Provided`] says it has one. This is what
//!    makes "PBTS needs a consensus" enforceable rather than aspirational.
//! 3. **Monotonicity** — the registry keeps a per-`(clock, scope)` high-water
//!    mark and refuses a reading that goes backwards. This is the consumer-side
//!    epoch fence the clock study found missing everywhere in the tree.
//!
//! # What is deliberately not registered
//!
//! No PBTS clock, and no attested beacon. PBTS requires a consensus the tree
//! does not have, and registering one would be an unwired path claiming to
//! work. An attested beacon is a source whose operator can refuse to advance
//! it — a censorship surface, and one whose signature this crate would have to
//! verify or explicitly not verify. Both are reachable: the
//! [`Requirements`] variants exist, and the extension namespace is open. Neither
//! is shipped as a built-in.
//!
//! # Layer discipline
//!
//! Layer B: types, a registry, and pure validation. The built-ins take a
//! caller-supplied time function rather than reading a clock, so this module
//! performs no I/O and owns no clock of its own — which is the same discipline
//! the seat-binding substrate states.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use borsh::{BorshDeserialize, BorshSerialize};

use octo_scope::ScopeId;

/// Clock id — an open `u16` discriminator.
///
/// A newtype rather than an enum, per CLAUDE.md §Extension over enumeration:
/// the built-ins are named constants and `0x0100..=0xFFFF` is the extension
/// namespace, so a third-party clock is an allocation rather than a central
/// edit.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
)]
pub struct ClockId(pub u16);

impl ClockId {
    /// A clock that returns a value the caller set. Deterministic tests, replay.
    pub const FIXED: ClockId = ClockId(0x0001);
    /// A monotone logical counter. No real-time relation at all.
    pub const COUNTER: ClockId = ClockId(0x0002);
    /// A caller-supplied local time, widened by a declared uncertainty.
    pub const BOUNDED_LOCAL: ClockId = ClockId(0x0003);

    /// First allocated extension slot. `0x0100..=0xFFFF` is the extension
    /// namespace; `0x0004..=0x00FF` is reserved.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// The wire value.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Whether this is one of the three built-in ids.
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0003
    }

    /// Whether this is in the extension namespace.
    #[must_use]
    pub const fn is_extension(self) -> bool {
        self.0 >= Self::FIRST_EXTENSION
    }

    /// Whether this is in the reserved range. The registry refuses to hold a
    /// source at a reserved id.
    #[must_use]
    pub const fn is_reserved(self) -> bool {
        !self.is_canonical() && !self.is_extension()
    }
}

impl core::fmt::Display for ClockId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}

/// What a source needs to exist.
///
/// Declared by the source, checked against the caller's [`Provided`]. This is
/// how a clock that needs a consensus refuses on a node that has none, instead
/// of returning a number nobody can trust.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Requirements {
    /// Needs a readable local clock.
    pub local_clock: bool,
    /// Needs the local clock synchronized to an external source.
    pub ntp_sync: bool,
    /// Needs a set of validators with voting power.
    pub validator_set: bool,
    /// Needs a running BFT consensus with heights and rounds.
    pub consensus: bool,
}

impl Requirements {
    /// Needs nothing: the source is self-contained.
    pub const NONE: Requirements = Requirements {
        local_clock: false,
        ntp_sync: false,
        validator_set: false,
        consensus: false,
    };

    /// Whether `provided` satisfies every requirement.
    #[must_use]
    pub fn satisfied_by(&self, provided: &Provided) -> bool {
        (!self.local_clock || provided.local_clock)
            && (!self.ntp_sync || provided.ntp_sync)
            && (!self.validator_set || provided.validator_set)
            && (!self.consensus || provided.consensus)
    }
}

/// What the caller says it can provide.
///
/// A claim the caller makes about its own node, so the registry can refuse a
/// source whose requirements are unmet. It is not a proof — nothing here can be
/// one — it is the acknowledgement that makes an unsatisfied requirement
/// visible instead of silently ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Provided {
    /// Has a readable local clock.
    pub local_clock: bool,
    /// Has that clock synchronized to an external source.
    pub ntp_sync: bool,
    /// Has a validator set with voting power.
    pub validator_set: bool,
    /// Has a running BFT consensus.
    pub consensus: bool,
}

impl Provided {
    /// Nothing is available.
    pub const NOTHING: Provided = Provided {
        local_clock: false,
        ntp_sync: false,
        validator_set: false,
        consensus: false,
    };

    /// A readable local clock, unsynchronized.
    pub const LOCAL_CLOCK: Provided = Provided {
        local_clock: true,
        ntp_sync: false,
        validator_set: false,
        consensus: false,
    };
}

/// Whether an epoch can be related to real time, and how well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RealTimeRelation {
    /// No relation. "Captured more than N hours ago" is not expressible.
    None,
    /// Bounded: simultaneous reads at two correct nodes differ by at most
    /// `precision_ms`.
    Bounded {
        /// The bound, in milliseconds.
        precision_ms: u64,
    },
}

/// What a source claims about itself.
///
/// An honest declaration is the point: the tree already treats
/// `octo_ident::ZkSupport::None` as a substantive claim rather than a
/// placeholder, and the same applies here. A clock that cannot express
/// shelf-life must say so, so a consumer can refuse to use it for shelf-life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClockCapabilities {
    /// Whether an epoch relates to real time.
    pub real_time: RealTimeRelation,
    /// Whether the source's own epochs never go backwards. The registry
    /// enforces monotonicity regardless; this says whether the *source*
    /// guarantees it, which a consumer may need to know.
    pub monotonic: bool,
    /// Voting power a Byzantine set may hold before it can steer the epoch, in
    /// basis points. `None` means the source makes no Byzantine fault-tolerance
    /// claim — which is the case for every built-in.
    pub byzantine_tolerance_bps: Option<u32>,
    /// What the source needs to exist.
    pub requires: Requirements,
}

/// The real-time window a reading is known to fall in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct TimeBounds {
    /// Earliest real time, in milliseconds, the epoch could correspond to.
    pub earliest_ms: u64,
    /// Latest real time, in milliseconds, the epoch could correspond to.
    pub latest_ms: u64,
}

/// One reading from a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct EpochReading {
    /// The epoch.
    pub epoch: u64,
    /// The real-time window, present **iff** the source declares
    /// [`RealTimeRelation::Bounded`]. The registry enforces both directions.
    pub real_time: Option<TimeBounds>,
}

/// Why a clock was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClockError {
    /// No source is registered under this id.
    #[error("no epoch source is registered under clock {clock}")]
    UnregisteredClock {
        /// The id that resolved to nothing.
        clock: ClockId,
    },
    /// A source is already registered under this id. Refused even when the two
    /// sources are byte-identical: two behaviours under one id is an ambiguity,
    /// not a redundancy.
    #[error("an epoch source is already registered under clock {clock}")]
    DuplicateClock {
        /// The id that is already taken.
        clock: ClockId,
    },
    /// The id is in the reserved range.
    #[error("clock {clock} is in the reserved range and cannot be registered")]
    ReservedId {
        /// The rejected id.
        clock: ClockId,
    },
    /// A source's capabilities contradict themselves.
    ///
    /// The case that matters: a source claiming a bounded real-time relation
    /// while requiring nothing that could produce one.
    #[error("clock {clock} claims a real-time relation but requires nothing that can produce one")]
    UnsoundDeclaration {
        /// The clock with the contradictory declaration.
        clock: ClockId,
    },
    /// The source's requirements are not met by what the caller provides.
    #[error("clock {clock} requires a capability this node has not provided")]
    UnsatisfiedRequirement {
        /// The clock whose requirements are unmet.
        clock: ClockId,
        /// What the source needs.
        required: Requirements,
        /// What the caller said it has.
        provided: Provided,
    },
    /// The reading contradicts the source's own declared capabilities.
    #[error(
        "clock {clock} returned a reading that contradicts its declared capabilities: {reason}"
    )]
    InconsistentReading {
        /// The clock that produced the reading.
        clock: ClockId,
        /// What was wrong.
        reason: &'static str,
    },
    /// The epoch went backwards for this scope.
    ///
    /// The consumer-side fence. The registry keeps the high-water mark, so a
    /// source that regresses is refused rather than trusted.
    #[error("clock {clock} regressed for this scope: read {read} after {last}")]
    EpochRegressed {
        /// The clock that regressed.
        clock: ClockId,
        /// The epoch just read.
        read: u64,
        /// The highest epoch previously accepted.
        last: u64,
    },
    /// The source itself refused.
    #[error("clock {clock} cannot produce a reading: {reason}")]
    SourceRefused {
        /// The clock that refused.
        clock: ClockId,
        /// Why.
        reason: String,
    },
}

/// An epoch source.
///
/// The extension point. A third party implements this and registers it under an
/// id in the extension namespace; no edit to this crate is required.
pub trait EpochSource: Send + Sync {
    /// The id this source answers to.
    fn id(&self) -> ClockId;

    /// What this source claims, and what it needs.
    fn capabilities(&self) -> ClockCapabilities;

    /// Produce a reading for a scope.
    ///
    /// # Errors
    /// [`ClockError::SourceRefused`] when the source cannot produce one. A
    /// source must refuse rather than return a value it cannot stand behind.
    fn read(&self, scope: &ScopeId) -> Result<EpochReading, ClockError>;
}

/// The registry of epoch sources.
///
/// `RwLock<BTreeMap<..>>` for ordered, deterministic lookup, mirroring
/// `octo_ident::AlgorithmRegistry`. Also owns the per-`(clock, scope)`
/// high-water marks that make the monotonicity fence possible.
#[derive(Default)]
pub struct ClockRegistry {
    sources: RwLock<BTreeMap<ClockId, Arc<dyn EpochSource>>>,
    high_water: RwLock<BTreeMap<(ClockId, ScopeId), u64>>,
}

impl core::fmt::Debug for ClockRegistry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ClockRegistry")
            .field("clocks", &self.ids())
            .finish()
    }
}

impl ClockRegistry {
    /// An empty registry. Every id refuses.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry holding the three built-in sources.
    ///
    /// `PinnedEpochSource` starts at epoch 1 and is not advanced; `CounterClock`
    /// starts at 1 and advances on every read; `BoundedLocalClock` needs a time
    /// function and so is **not** registered here — see
    /// [`BoundedLocalClock::new`].
    #[must_use]
    pub fn with_builtins() -> Self {
        let registry = Self::new();
        registry
            .register(Arc::new(PinnedEpochSource::new(1)))
            .expect("built-in Fixed registers");
        registry
            .register(Arc::new(CounterClock::new(1)))
            .expect("built-in Counter registers");
        registry
    }

    /// Register a source.
    ///
    /// # Errors
    /// [`ClockError::ReservedId`] for `0x0004..=0x00FF`,
    /// [`ClockError::DuplicateClock`] when the id is taken — even by a
    /// byte-identical source — and [`ClockError::UnsoundDeclaration`] when the
    /// capabilities contradict themselves. The id is the source's own `id()`,
    /// so a source cannot be registered under an id it does not claim.
    pub fn register(&self, source: Arc<dyn EpochSource>) -> Result<(), ClockError> {
        let clock = source.id();
        if clock.is_reserved() {
            return Err(ClockError::ReservedId { clock });
        }
        let capabilities = source.capabilities();
        if capabilities.real_time != RealTimeRelation::None
            && !capabilities.requires.local_clock
            && !capabilities.requires.ntp_sync
            && !capabilities.requires.consensus
        {
            return Err(ClockError::UnsoundDeclaration { clock });
        }
        let mut guard = self
            .sources
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.contains_key(&clock) {
            return Err(ClockError::DuplicateClock { clock });
        }
        guard.insert(clock, source);
        Ok(())
    }

    /// Whether a source is registered under `clock`.
    #[must_use]
    pub fn contains(&self, clock: ClockId) -> bool {
        self.sources
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(&clock)
    }

    /// The registered ids, in ascending order.
    #[must_use]
    pub fn ids(&self) -> Vec<ClockId> {
        self.sources
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .keys()
            .copied()
            .collect()
    }

    /// Read an epoch for a scope, enforcing every gate.
    ///
    /// # Errors
    /// [`ClockError::UnregisteredClock`] when nothing is registered,
    /// [`ClockError::UnsatisfiedRequirement`] when the source needs more than
    /// `provided`, [`ClockError::InconsistentReading`] when the reading
    /// contradicts the declared capabilities, and [`ClockError::EpochRegressed`]
    /// when the epoch goes backwards for this scope.
    pub fn now(
        &self,
        clock: ClockId,
        scope: &ScopeId,
        provided: &Provided,
    ) -> Result<EpochReading, ClockError> {
        let source = self
            .sources
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&clock)
            .cloned()
            .ok_or(ClockError::UnregisteredClock { clock })?;

        let capabilities = source.capabilities();
        if !capabilities.requires.satisfied_by(provided) {
            return Err(ClockError::UnsatisfiedRequirement {
                clock,
                required: capabilities.requires,
                provided: *provided,
            });
        }

        let reading = source.read(scope)?;
        validate_reading(clock, &capabilities, &reading)?;

        // The fence. Held under the write lock so two concurrent reads cannot
        // both accept the same regressed epoch.
        let mut marks = self
            .high_water
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(&last) = marks.get(&(clock, *scope)) {
            if reading.epoch < last {
                return Err(ClockError::EpochRegressed {
                    clock,
                    read: reading.epoch,
                    last,
                });
            }
        }
        marks.insert((clock, *scope), reading.epoch);
        Ok(reading)
    }

    /// Forget a scope's high-water mark, so a lower epoch is accepted again.
    ///
    /// For a scope whose epoch source was deliberately reset — a test, or a
    /// migration that restarts an epoch series. Not a way to make a regression
    /// pass: it discards the fence, so a caller must mean it.
    pub fn reset_fence(&self, clock: ClockId, scope: &ScopeId) {
        self.high_water
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(clock, *scope));
    }
}

/// Check a reading against the capabilities its source declared.
fn validate_reading(
    clock: ClockId,
    capabilities: &ClockCapabilities,
    reading: &EpochReading,
) -> Result<(), ClockError> {
    let inconsistent = |reason: &'static str| ClockError::InconsistentReading { clock, reason };

    match (capabilities.real_time, reading.real_time) {
        (RealTimeRelation::None, Some(_)) => {
            return Err(inconsistent(
                "a source declaring no real-time relation returned real-time bounds",
            ));
        }
        (RealTimeRelation::Bounded { .. }, None) => {
            return Err(inconsistent(
                "a source declaring a bounded real-time relation returned no bounds",
            ));
        }
        (RealTimeRelation::Bounded { precision_ms }, Some(bounds)) => {
            if bounds.earliest_ms > bounds.latest_ms {
                return Err(inconsistent("the real-time window is inverted"));
            }
            let width = bounds.latest_ms - bounds.earliest_ms;
            // Two nodes reading simultaneously differ by at most `precision`,
            // so a single node's uncertainty window cannot exceed `2 *
            // precision` without contradicting the declaration.
            if width > precision_ms.saturating_mul(2) {
                return Err(inconsistent(
                    "the real-time window is wider than the declared precision allows",
                ));
            }
        }
        (RealTimeRelation::None, None) => {}
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// Built-in: PinnedEpochSource
// -----------------------------------------------------------------------------

/// An epoch source that returns a value the caller set.
///
/// For deterministic tests and replay. It declares
/// [`RealTimeRelation::None`] and [`monotonic: false`](ClockCapabilities)
/// because it has no source at all — the registry's fence is what stops it
/// regressing, not the source.
///
/// **Named for what it is.** This used to be called `FixedClock`, which
/// collided with the wall-clock [`FixedClock`](crate::wall::FixedClock) once
/// both lived in this crate. The two are unrelated — one answers "what epoch
/// does the network agree on", the other "what time does this node think it
/// is" — and a shared name invited exactly the confusion this crate exists to
/// remove.
#[derive(Debug)]
pub struct PinnedEpochSource {
    epoch: AtomicU64,
}

impl PinnedEpochSource {
    /// A clock pinned at `epoch`.
    #[must_use]
    pub fn new(epoch: u64) -> Self {
        Self {
            epoch: AtomicU64::new(epoch),
        }
    }

    /// Move the clock. The registry's fence will refuse a move backwards for a
    /// scope already read, unless [`ClockRegistry::reset_fence`] is called.
    pub fn set(&self, epoch: u64) {
        self.epoch.store(epoch, Ordering::SeqCst);
    }
}

impl EpochSource for PinnedEpochSource {
    fn id(&self) -> ClockId {
        ClockId::FIXED
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::None,
            monotonic: false,
            byzantine_tolerance_bps: None,
            requires: Requirements::NONE,
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        Ok(EpochReading {
            epoch: self.epoch.load(Ordering::SeqCst),
            real_time: None,
        })
    }
}

// -----------------------------------------------------------------------------
// Built-in: CounterClock
// -----------------------------------------------------------------------------

/// A monotone logical counter.
///
/// Agreement and monotonicity only. It **cannot** express "captured more than N
/// hours ago", and it declares [`RealTimeRelation::None`] so a consumer can see
/// that rather than infer it.
#[derive(Debug)]
pub struct CounterClock {
    next: AtomicU64,
}

impl CounterClock {
    /// A counter whose first read returns `start`.
    #[must_use]
    pub fn new(start: u64) -> Self {
        Self {
            next: AtomicU64::new(start),
        }
    }
}

impl EpochSource for CounterClock {
    fn id(&self) -> ClockId {
        ClockId::COUNTER
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::None,
            monotonic: true,
            byzantine_tolerance_bps: None,
            requires: Requirements::NONE,
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        Ok(EpochReading {
            epoch: self.next.fetch_add(1, Ordering::SeqCst),
            real_time: None,
        })
    }
}

// -----------------------------------------------------------------------------
// Built-in: BoundedLocalClock
// -----------------------------------------------------------------------------

/// A caller-supplied local time, widened by a declared uncertainty.
///
/// The interval shape, honestly declared: `precision_ms` is the caller's claim
/// about how wrong its clock might be, and every reading is a window of width
/// `2 * precision_ms` around the read. The registry refuses a reading wider
/// than the declaration allows.
///
/// # `precision_ms` is a parameter, not a default
///
/// No inter-node skew has been measured in this tree, so there is no value to
/// recommend. An unmeasured metric is `null`, not an estimate, and this type
/// therefore has no default precision.
///
/// # Layer discipline
///
/// The time function is supplied by the caller, so this module reads no clock
/// and performs no I/O. Reading a real clock is a Layer C/D concern.
pub struct BoundedLocalClock {
    now_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
    precision_ms: u64,
    epoch_length_ms: u64,
}

impl core::fmt::Debug for BoundedLocalClock {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BoundedLocalClock")
            .field("precision_ms", &self.precision_ms)
            .field("epoch_length_ms", &self.epoch_length_ms)
            .finish_non_exhaustive()
    }
}

impl BoundedLocalClock {
    /// Construct a clock over a caller-supplied millisecond source.
    ///
    /// `precision_ms` is the caller's bound on its own error; `epoch_length_ms`
    /// is how much real time one epoch spans, and must be non-zero.
    #[must_use]
    pub fn new(
        now_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
        precision_ms: u64,
        epoch_length_ms: u64,
    ) -> Self {
        Self {
            now_ms,
            precision_ms,
            epoch_length_ms: epoch_length_ms.max(1),
        }
    }
}

impl EpochSource for BoundedLocalClock {
    fn id(&self) -> ClockId {
        ClockId::BOUNDED_LOCAL
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::Bounded {
                precision_ms: self.precision_ms,
            },
            monotonic: false,
            byzantine_tolerance_bps: None,
            requires: Requirements {
                local_clock: true,
                ..Requirements::NONE
            },
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        let now = (self.now_ms)();
        Ok(EpochReading {
            epoch: now / self.epoch_length_ms,
            real_time: Some(TimeBounds {
                earliest_ms: now.saturating_sub(self.precision_ms),
                latest_ms: now.saturating_add(self.precision_ms),
            }),
        })
    }
}
