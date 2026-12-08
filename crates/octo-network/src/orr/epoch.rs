//! The network epoch source, and the wires from the clock registry to the two
//! source-side decisions that RFC-0858 binds to the network's epoch: route
//! rotation (§9) and route construction (§2.1). Also RFC-0850 §R-Epoch and
//! RFC-0855p-b §R-Clock.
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
//! What is missing is a source over **agreed** state. Two shapes are provided,
//! and they are not equally hard to satisfy:
//!
//! - [`ChainEpochSource`] derives `epoch = finalized_height / blocks_per_epoch`
//!   from an agreed **block height**. This is the shape a chain deployment can
//!   actually satisfy, because it needs no time consensus at all — only the
//!   finality rule a chain already has. **RFC-0858 never needs wall time; it
//!   needs a monotonically advancing agreed integer**, and a height is one.
//! - [`NetworkEpochSource`] derives `epoch = agreed_now_ms / epoch_length_ms`
//!   from an agreed **wall-clock** observation. It is the shape for a deployment
//!   whose consensus agrees on *when*, which is a strictly harder thing to
//!   build than agreeing on *how far*.
//!
//! Both refuse when their observation is absent.
//!
//! # Epoch zero is reserved, so the series starts at 1
//!
//! Two Layer B types make epoch 0 **unrepresentable**, and one of them encodes a
//! substrate rule in it: `SeatBinding` refuses a zero epoch because "the
//! advertisement rule is that an advertisement is admissible only when the
//! writer is real, which the substrate expresses as `epoch != 0`", and
//! `nullifier_checked` refuses it for the same reason — an uninitialised epoch
//! would otherwise produce a value indistinguishable from a real one.
//!
//! So a source that reported epoch 0 at genesis would hand its consumer a value
//! the consumer is built to read as *unset*: an unreal writer could be
//! advertised, which is precisely what making zero unrepresentable exists to
//! prevent. **Both sources therefore number the first epoch 1**, and neither can
//! ever report 0. This is not a remap bolted on to dodge a sentinel — it is the
//! epoch numbering the tree's own epoch-consuming types require.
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
            // The series starts at 1: epoch 0 is **reserved** as the "unset"
            // encoding across the tree's epoch-consuming types, so no source may
            // ever report it. See the module documentation.
            //
            // The `+ 1` cannot overflow. `epoch_length_ms` is at least
            // `MIN_EPOCH_LENGTH_MS`, so `now / epoch_length_ms` is at most
            // `u64::MAX / 3_600_000`, which is about 5.12e12 — eleven orders of
            // magnitude below `u64::MAX`. No refusal branch is written for it,
            // because a branch that cannot be reached is not a gate.
            epoch: now / self.epoch_length_ms + 1,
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
    /// The declared schedule cannot reach RFC-0858's one-hour minimum.
    ///
    /// Refused rather than clamped, for the same reason
    /// [`NetworkEpochError::EpochTooShort`] is: a clamped schedule would
    /// silently produce an epoch series this RFC does not permit.
    #[error("blocks_per_epoch {blocks_per_epoch} at {block_time_ms} ms per block spans {epoch_ms} ms, below RFC-0858's {minimum_ms} ms minimum")]
    EpochTooShort {
        /// How many blocks the caller wanted per epoch.
        blocks_per_epoch: u64,
        /// The chain's declared block time.
        block_time_ms: u64,
        /// The span the two produce.
        epoch_ms: u64,
        /// The minimum this RFC permits.
        minimum_ms: u64,
    },
    /// The declared schedule overflows a `u64` of milliseconds.
    #[error("blocks_per_epoch times block_time_ms overflows u64")]
    ArithmeticOverflow,
    /// The chain's declared reorg depth can roll back a whole epoch.
    ///
    /// RFC-0858 §2.1 defines the epoch as "a monotonically increasing u64". A
    /// height-derived epoch is monotonically increasing **only** while a reorg
    /// cannot cross an epoch boundary, so an epoch the chain can roll back
    /// entirely is not an epoch this RFC's routes can be valid for.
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
/// This is the shape a chain deployment can actually satisfy, and it exists
/// because RFC-0858 never needs wall time — it needs a monotonically advancing
/// **agreed integer**. RFC-0850 §5.1 calls the epoch "consensus-derived", and
/// what a consensus derives is a height. RFC-0850 §5.3 and §R-Epoch-1 forbid
/// deriving the epoch from a physical clock, and a height contains no clock at
/// all, so this source satisfies that prohibition more strictly than a
/// time-derived one rather than less.
///
/// It therefore needs **no time consensus**. `NetworkEpochSource` requires a
/// consensus that agrees on *when*; this one requires only a consensus that
/// agrees on *how far*, which is what a chain's finality rule already provides.
///
/// # What it honestly does not claim
///
/// `real_time` is [`RealTimeRelation::None`]: a height says nothing about wall
/// time, so "captured more than N hours ago" is not expressible and the source
/// does not pretend otherwise. The one-hour minimum is enforced against the
/// **declared** block time, which is a deployment parameter and not a
/// measurement — if the chain's real block time drifts above the declared one,
/// the epoch is shorter than this source was built to promise, and the source
/// cannot detect that.
///
/// # The height must be finalized
///
/// The observation function is named `finalized_height` because an unfinalized
/// head can be reorganised away, and a reorg lowers the epoch. The source
/// declares `monotonic: false` for exactly that reason, and the registry's
/// fence refuses the regression rather than trusting it (RFC-0855p-b §R-Clock-12).
///
/// **A regression is not a blip, and this is the cost of deriving an epoch from
/// a chain.** The fence keeps a high-water mark per `(clock, scope)`, so once
/// the epoch has been read at `e`, every read below `e` is refused **until the
/// chain advances back to `e`**. A node that has read epoch 10 and sees a reorg
/// to epoch 9 cannot construct routes for as long as the chain sits below 10.
/// That is deliberate — accepting the regressed epoch would contradict §2.1's
/// "monotonically increasing" — but it is an availability cost, and it is
/// stated here rather than discovered during an incident.
///
/// [`ClockRegistry::reset_fence`](octo_coordinator_types::clock::ClockRegistry::reset_fence)
/// would re-admit a lower epoch, and it **must not** be used to paper over a
/// reorg: it discards the fence, so a caller that uses it accepts an epoch the
/// chain has rolled back. Its documented purpose is a deliberate epoch-series
/// reset — a test, or a migration — and a reorg is neither.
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
    /// to check the schedule against RFC-0858's one-hour minimum; the source
    /// never reads a clock and never uses it to derive an epoch.
    ///
    /// `max_reorg_depth` is the chain's **declared** reorg depth, in blocks.
    /// `blocks_per_epoch` MUST be strictly greater than it: otherwise a reorg
    /// of the declared depth crosses an epoch boundary, the epoch goes
    /// backwards, and RFC-0858 §2.1's "monotonically increasing" is not
    /// satisfied. This is the one place a height-derived source can be
    /// configured into a state the RFC forbids, so it is refused here rather
    /// than discovered when the chain reorganises.
    ///
    /// # Errors
    /// [`ChainEpochError::ZeroBlocksPerEpoch`] when `blocks_per_epoch` is zero,
    /// [`ChainEpochError::ArithmeticOverflow`] when the span does not fit a
    /// `u64`, [`ChainEpochError::EpochTooShort`] when the declared span is
    /// below [`MIN_EPOCH_LENGTH_MS`], and
    /// [`ChainEpochError::EpochWithinReorgDepth`] when the epoch is not longer
    /// than the declared reorg depth.
    pub fn new(
        finalized_height: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
        blocks_per_epoch: u64,
        block_time_ms: u64,
        max_reorg_depth: u64,
    ) -> Result<Self, ChainEpochError> {
        if blocks_per_epoch == 0 {
            return Err(ChainEpochError::ZeroBlocksPerEpoch);
        }
        let epoch_ms = blocks_per_epoch
            .checked_mul(block_time_ms)
            .ok_or(ChainEpochError::ArithmeticOverflow)?;
        if epoch_ms < MIN_EPOCH_LENGTH_MS {
            return Err(ChainEpochError::EpochTooShort {
                blocks_per_epoch,
                block_time_ms,
                epoch_ms,
                minimum_ms: MIN_EPOCH_LENGTH_MS,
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
            // be the overclaim RFC-0855p-b §R-Clock-2 exists to prevent.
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
        // encoding. Unlike the time-derived source, this `+ 1` **can** overflow:
        // `blocks_per_epoch` of 1 is admissible (with a one-hour block time and a
        // declared reorg depth of 0), so a height of `u64::MAX` yields
        // `u64::MAX + 1`. The refusal is real, and it is a refusal rather than a
        // wrap: a wrapped epoch would be a small number, and a small epoch is
        // exactly what a wrap would silently hand back.
        let Some(epoch) = (height / self.blocks_per_epoch).checked_add(1) else {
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

/// Why a rotation decision could not be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RotationReadError {
    /// The clock registry refused to produce an epoch.
    ///
    /// RFC-0858's source-side rule: "A source that cannot learn the network's
    /// epoch MUST NOT construct a route", and it MUST NOT default to epoch zero
    /// either — `0` is reserved as the "unset" encoding by `SeatBinding` and
    /// `nullifier_checked`, so both sources number the first epoch 1 and a
    /// default of `0` would read as "no real writer" rather than as a genesis
    /// epoch.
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

/// Why a route could not be constructed against the network's epoch.
///
/// This wraps rather than extends [`OrrError`](crate::orr::error::OrrError):
/// that enum is the RFC's frozen error surface, with a variant count and a
/// monitoring reason-name table that an additive variant would silently
/// invalidate. The epoch gates are this module's own obligation, so they get
/// their own type.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionReadError {
    /// The clock registry refused to produce an epoch.
    ///
    /// RFC-0858 §2.1: "A source that cannot learn the network's epoch MUST NOT
    /// construct a route, and MUST NOT default to epoch zero."
    #[error("cannot learn the network's epoch, so no route may be constructed")]
    NoEpoch(#[from] ClockError),
    /// The plan carries an epoch that is not the network's current one.
    ///
    /// This is the locally-invented epoch §2.1 prohibits. It is refused rather
    /// than corrected, and it is refused at **every** difference, in both
    /// directions: a past epoch builds a route that is expired on arrival, and a
    /// future one is an epoch no relay will ever agree with. Neither is
    /// detectable downstream — `route_epoch` is inside the route id preimage and
    /// the route id is a one-way digest, so no relay can recover the epoch and
    /// check it (§2.1). The source is the only place this can be caught, and it
    /// is caught before any key material is derived from the wrong value.
    #[error("the plan's epoch {planned} is not the network's epoch {network}")]
    EpochMismatch { planned: u64, network: u64 },
    /// The plan's source onion secret has already served a different epoch.
    ///
    /// RFC-0858 §3.3's rotation MUST, refused at the boundary rather than left
    /// to the caller's discipline.
    #[error("source onion secret has already served another epoch: {0}")]
    SecretReused(#[from] SecretEpochError),
    /// Construction itself refused, for a reason unrelated to the epoch.
    #[error("onion construction failed: {0}")]
    Construct(#[from] crate::orr::error::OrrError),
}

/// The label of the secret's binding digest, as ASCII bytes.
const SECRET_BINDING_LABEL: &[u8] = b"ocrypt:onion:v2:secret_epoch_binding";

/// Why a source onion secret could not be bound to an epoch.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretEpochError {
    /// The secret has already served a different epoch.
    ///
    /// RFC-0858 §3.3 and §Security Considerations: an adversary holding
    /// `source_onion_secret` "recomputes every ephemeral private key — the
    /// derivation is deterministic — and therefore every session key, of every
    /// message the source has ever sent", so the source "MUST rotate
    /// `source_onion_secret` per route epoch". This is the refusal that makes
    /// that MUST observable.
    #[error("source onion secret already served epoch {bound_epoch}, so it may not serve epoch {attempted_epoch}")]
    ReusedAcrossEpochs {
        /// The epoch this secret was first bound to.
        bound_epoch: u64,
        /// The epoch it was offered for now.
        attempted_epoch: u64,
    },
}

/// Records which epoch each source onion secret has served, and refuses to let
/// one secret serve two.
///
/// This **detects** a missing rotation; it does not perform one. A source still
/// has to draw a fresh secret per epoch, and this type's only claim is that a
/// secret it has seen in one epoch will not be accepted in another.
///
/// # What it stores, and why that is safe
///
/// A digest of the secret, never the secret. The digest is unkeyed because the
/// store is source-local: an adversary who can read it is already on the source
/// and can read the secret itself, so keying the digest would add a key to
/// protect against an attacker who has already won. Comparing digests in a
/// `HashMap` is not constant-time, and does not need to be — the only thing the
/// comparison's timing can reveal is which digest matched, which is the answer
/// the caller is about to be told anyway.
///
/// # What it does not guarantee
///
/// It is in memory, so it forgets on restart, and a source that restarts can
/// reuse a secret across an epoch boundary. RFC-0858 states a durability rule
/// for the route-nonce record in §2.1 and states **none** for this one, so this
/// type does not invent one: making the binding durable is the caller's
/// obligation, and until it is durable the check holds only within a process.
/// Stated here rather than left to be discovered.
#[derive(Clone, Debug, Default)]
pub struct SecretEpochBinding {
    /// Digest of the secret to the epoch it was first bound to.
    bound: std::collections::HashMap<[u8; 32], u64>,
}

impl SecretEpochBinding {
    /// An empty binding.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The digest a secret is recorded under.
    #[must_use]
    fn digest(secret: &[u8; 32]) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(SECRET_BINDING_LABEL);
        hasher.update(secret);
        *hasher.finalize().as_bytes()
    }

    /// Bind `secret` to `epoch`, refusing if it has already served another.
    ///
    /// Binding the same secret to the same epoch again is **not** an error: a
    /// source sends many messages in one epoch under one secret, and this is
    /// called once per construction.
    ///
    /// # Errors
    /// [`SecretEpochError::ReusedAcrossEpochs`] when this secret has already
    /// been bound to a different epoch.
    pub fn bind(&mut self, secret: &[u8; 32], epoch: u64) -> Result<(), SecretEpochError> {
        match self.bound.get(&Self::digest(secret)) {
            Some(&bound_epoch) if bound_epoch != epoch => {
                Err(SecretEpochError::ReusedAcrossEpochs {
                    bound_epoch,
                    attempted_epoch: epoch,
                })
            }
            Some(_) => Ok(()),
            None => {
                self.bound.insert(Self::digest(secret), epoch);
                Ok(())
            }
        }
    }

    /// The epoch this secret is bound to, if any.
    #[must_use]
    pub fn epoch_of(&self, secret: &[u8; 32]) -> Option<u64> {
        self.bound.get(&Self::digest(secret)).copied()
    }
}

/// Construct an onion, first checking that the plan is on the network's epoch.
///
/// [`construct`](crate::orr::onion::construct) is the pure form: it takes
/// `route_epoch` as a caller-supplied `u64` and cannot know whether that value
/// is the network's. This is the wired form, and it is the one a source that
/// holds a registry should call.
///
/// The comparison is **equality**, not "at least". `route_epoch` is baked into
/// the route id, and the route id is what every hop's AAD binds, so an epoch
/// that is merely *plausible* is not enough: §2.1 says the source MUST use the
/// network's **current** epoch, and a route whose `route_epoch` is not the
/// network's "would be invalid from the moment it is built".
///
/// A refusal is never converted into a construction. There is no fallback path
/// that builds the route anyway and lets a caller decide later.
///
/// # The order of the three checks, and why it is this order
///
/// The epoch is read first, because the other two checks are meaningless
/// without it. The plan's epoch is compared second, and the secret is bound
/// **third** — after the epoch check and before any key material is derived.
///
/// Binding before the epoch check would give a **refusal a side effect**: a plan
/// that was never constructed would still consume the secret's binding, and a
/// caller that retries the same plan would then be told its secret was reused
/// rather than that its epoch was wrong. Refusals here mutate nothing.
///
/// Binding after construction would derive ephemeral keys from a secret the RFC
/// forbids using in this epoch, and then refuse — which is the thing the gate
/// exists to prevent.
///
/// A construction that fails for an unrelated reason leaves the binding
/// recorded. That is deliberate: the secret was offered for that epoch, and the
/// conservative direction is to refuse more, never less.
pub fn construct_at(
    plan: &crate::orr::onion::SourcePlan<'_>,
    registry: &ClockRegistry,
    clock: ClockId,
    scope: &ScopeId,
    provided: &Provided,
    binding: &mut SecretEpochBinding,
) -> Result<crate::orr::onion::ConstructedOnion, ConstructionReadError> {
    let reading = registry.now(clock, scope, provided)?;
    if plan.route_epoch != reading.epoch {
        return Err(ConstructionReadError::EpochMismatch {
            planned: plan.route_epoch,
            network: reading.epoch,
        });
    }
    binding.bind(plan.source_onion_secret, reading.epoch)?;
    Ok(crate::orr::onion::construct(plan)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orr::onion::{HopPlan, SourcePlan};
    use crate::orr::route::{RotationConfig, RotationTrigger, RouteRotator};
    use crate::orr::types::{DiversityScores, TransportVector};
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
        // The series starts at 1, so seven elapsed epochs is epoch 8.
        assert_eq!(reading.epoch, 8);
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

    // ---- The construction wire (§2.1) ----

    fn transport(seed: u8) -> TransportVector {
        TransportVector {
            transport_type: 3,
            domain_id: [seed; 32],
            priority: 7,
            bandwidth_class: 2,
            censorship_score: 4,
        }
    }

    /// A two-hop plan — the minimum route — on `epoch`.
    fn plan_on<'a>(
        epoch: u64,
        secret: &'a [u8; 32],
        nonce: &'a [u8; 32],
        hops: &'a [HopPlan],
        scores: &'a [DiversityScores],
    ) -> SourcePlan<'a> {
        SourcePlan {
            source_onion_secret: secret,
            mission_id: &[0u8; 32],
            route_epoch: epoch,
            construction_timestamp: 20260527,
            route_nonce: nonce,
            hops,
            entry_gateway: &[1u8; 32],
            exit_gateway: &[4u8; 32],
            destination_gateway: &[5u8; 32],
            destination_static_public: &[9u8; 32],
            payload: b"payload",
            counter: 0,
            diversity_scores: scores,
        }
    }

    fn two_hops() -> Vec<HopPlan> {
        vec![
            HopPlan {
                relay_gateway: [2u8; 32],
                relay_static_public: [0x11u8; 32],
                transport: transport(0xD1),
            },
            HopPlan {
                relay_gateway: [3u8; 32],
                relay_static_public: [0x33u8; 32],
                transport: transport(0xD2),
            },
        ]
    }

    /// A registry whose time-derived source **reports** `epoch`.
    ///
    /// The series starts at 1, so reporting epoch `e` means `e - 1` elapsed
    /// epoch lengths. Callers assert against the reported epoch, not the
    /// elapsed count.
    fn registry_reading_epoch(epoch: u64) -> ClockRegistry {
        let source = NetworkEpochSource::new(
            agreeing((epoch - 1) * MIN_EPOCH_LENGTH_MS),
            MIN_EPOCH_LENGTH_MS,
            5,
        )
        .expect("at the minimum");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");
        registry
    }

    const CONSENSUS: Provided = Provided {
        consensus: true,
        ..Provided::NOTHING
    };

    /// §2.1: a source that cannot learn the network's epoch MUST NOT construct.
    #[test]
    fn a_route_is_not_constructed_without_the_networks_epoch() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);

        let registry = ClockRegistry::new();
        let mut binding = SecretEpochBinding::new();
        let err = construct_at(
            &plan,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &Provided::NOTHING,
            &mut binding,
        )
        .expect_err("no source is registered");
        assert!(
            matches!(
                err,
                ConstructionReadError::NoEpoch(ClockError::UnregisteredClock { .. })
            ),
            "expected NoEpoch, got {err:?}"
        );
        assert_eq!(
            binding.epoch_of(&secret),
            None,
            "an unreadable epoch must not bind the secret to anything"
        );
    }

    /// §2.1: a locally invented epoch is refused, and refused before any key
    /// material is derived from it.
    ///
    /// The **same** binding is carried across both calls on purpose. If the
    /// secret were bound before the epoch check, the second call would answer
    /// `SecretReused` rather than `EpochMismatch`, because the first call would
    /// have bound the secret to an epoch the plan was refused for. Asserting
    /// `EpochMismatch` twice is what pins the documented order.
    #[test]
    fn a_plan_on_a_locally_invented_epoch_is_refused() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let registry = registry_reading_epoch(10);
        let mut binding = SecretEpochBinding::new();

        // A future epoch — invented, and one no relay will agree with.
        let plan = plan_on(11, &secret, &nonce, &hops, &scores);
        assert_eq!(
            construct_at(
                &plan,
                &registry,
                NETWORK_EPOCH_CLOCK,
                &scope(),
                &CONSENSUS,
                &mut binding
            )
            .expect_err("epoch 11 is not the network's"),
            ConstructionReadError::EpochMismatch {
                planned: 11,
                network: 10
            }
        );

        // A past epoch — expired on arrival. Refused in the same direction, so
        // "at least" is not an admissible reading of §2.1's "current".
        let plan = plan_on(9, &secret, &nonce, &hops, &scores);
        assert_eq!(
            construct_at(
                &plan,
                &registry,
                NETWORK_EPOCH_CLOCK,
                &scope(),
                &CONSENSUS,
                &mut binding
            )
            .expect_err("epoch 9 is not the network's"),
            ConstructionReadError::EpochMismatch {
                planned: 9,
                network: 10
            }
        );

        assert_eq!(
            binding.epoch_of(&secret),
            None,
            "a plan refused for its epoch must not bind the secret either"
        );
    }

    /// With a consensus declared and the plan on the network's epoch, the wired
    /// path constructs, and the epoch that reaches the route is the network's.
    #[test]
    fn a_plan_on_the_networks_epoch_is_constructed() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let registry = registry_reading_epoch(10);
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);
        let mut binding = SecretEpochBinding::new();

        let built = construct_at(
            &plan,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect("the plan is on the network's epoch");
        assert_eq!(built.route.route_epoch, 10);
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    // ---- The chain-height source ----

    fn height(h: u64) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(move || Some(h))
    }

    fn no_height() -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(|| None)
    }

    /// A chain whose declared schedule cannot reach RFC-0858's minimum is
    /// refused, not clamped.
    #[test]
    fn a_chain_epoch_that_cannot_reach_one_hour_is_refused() {
        // 10 blocks at 6 seconds each is one minute.
        let err = ChainEpochSource::new(height(0), 10, 6_000, 0)
            .expect_err("one minute is below the RFC's minimum");
        assert_eq!(
            err,
            ChainEpochError::EpochTooShort {
                blocks_per_epoch: 10,
                block_time_ms: 6_000,
                epoch_ms: 60_000,
                minimum_ms: MIN_EPOCH_LENGTH_MS
            }
        );

        // The boundary itself is admissible: 600 blocks at 6s is exactly one hour.
        assert!(ChainEpochSource::new(height(0), 600, 6_000, 12).is_ok());
    }

    /// A zero-length epoch is a division by zero, so it is refused rather than
    /// producing a panic at read time.
    #[test]
    fn a_zero_length_chain_epoch_is_refused() {
        assert_eq!(
            ChainEpochSource::new(height(0), 0, 6_000, 0).expect_err("zero blocks per epoch"),
            ChainEpochError::ZeroBlocksPerEpoch
        );
    }

    /// A declared schedule that overflows is refused rather than wrapping into
    /// a span that looks admissible.
    #[test]
    fn an_overflowing_chain_schedule_is_refused() {
        assert_eq!(
            ChainEpochSource::new(height(0), u64::MAX, u64::MAX, 0)
                .expect_err("the product does not fit a u64"),
            ChainEpochError::ArithmeticOverflow
        );
    }

    /// The epoch advances with the finalized height, and claims no relation to
    /// wall time — which is what a height can honestly say.
    #[test]
    fn the_chain_epoch_follows_the_finalized_height() {
        let source = ChainEpochSource::new(height(1_500), 600, 6_000, 12).expect("one hour");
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
        let source = ChainEpochSource::new(no_height(), 600, 6_000, 12).expect("one hour");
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
        let source = ChainEpochSource::new(height(1_500), 600, 6_000, 12).expect("one hour");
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
                .expect("epoch 3")
                .epoch,
            3
        );

        // The chain reorgs to a lower finalized height.
        cell.store(600, std::sync::atomic::Ordering::SeqCst);
        let err = registry
            .now(CHAIN_EPOCH_CLOCK, &scope(), &provided)
            .expect_err("the epoch went backwards");
        assert!(
            matches!(err, ClockError::EpochRegressed { .. }),
            "expected EpochRegressed, got {err:?}"
        );
    }

    /// RFC-0858 §2.1 defines the epoch as "a monotonically increasing u64". An
    /// epoch the chain's declared reorg depth could roll back entirely is not
    /// monotonically increasing, so it is refused at construction.
    #[test]
    fn an_epoch_the_declared_reorg_depth_can_roll_back_is_refused() {
        // Exactly the reorg depth: a reorg that deep crosses the boundary.
        assert_eq!(
            ChainEpochSource::new(height(0), 12, 600_000, 12)
                .expect_err("a reorg of the declared depth rolls this epoch back"),
            ChainEpochError::EpochWithinReorgDepth {
                blocks_per_epoch: 12,
                max_reorg_depth: 12
            }
        );

        // One block longer than the reorg depth cannot be rolled back whole.
        assert!(ChainEpochSource::new(height(0), 13, 600_000, 12).is_ok());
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

    /// Epoch 0 is reserved as the "unset" encoding by `SeatBinding` and
    /// `nullifier_checked`, so neither source may ever report it — not even at
    /// genesis, where the raw division would yield zero.
    #[test]
    fn neither_source_ever_reports_epoch_zero() {
        let chain = ChainEpochSource::new(height(0), 600, 6_000, 12).expect("one hour");
        assert_eq!(
            chain
                .read(&scope())
                .expect("height zero is still an epoch")
                .epoch,
            1,
            "the chain's first epoch is 1, not 0"
        );

        let time =
            NetworkEpochSource::new(agreeing(0), MIN_EPOCH_LENGTH_MS, 5).expect("at the minimum");
        assert_eq!(
            time.read(&scope())
                .expect("time zero is still an epoch")
                .epoch,
            1,
            "the first elapsed period is epoch 1, not 0"
        );
    }

    /// The chain source's `+ 1` can overflow where the time source's cannot, so
    /// it is a real refusal rather than a dead branch: one block per epoch is
    /// admissible, and then a height of `u64::MAX` yields `u64::MAX + 1`.
    #[test]
    fn an_epoch_that_would_overflow_is_refused_not_wrapped() {
        let source = ChainEpochSource::new(height(u64::MAX), 1, MIN_EPOCH_LENGTH_MS, 0)
            .expect("one block per epoch at a one-hour block time is admissible");
        let err = source
            .read(&scope())
            .expect_err("u64::MAX + 1 does not exist");
        assert!(
            matches!(err, ClockError::SourceRefused { .. }),
            "expected SourceRefused, got {err:?}"
        );
    }

    // ---- The secret's epoch binding (§3.3) ----

    /// A source sends many messages in one epoch under one secret, so binding
    /// the same secret to the same epoch again is not a violation.
    #[test]
    fn one_secret_may_serve_many_messages_in_one_epoch() {
        let secret = [0xC3u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&secret, 10).expect("first binding");
        binding
            .bind(&secret, 10)
            .expect("the same secret in the same epoch");
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    /// §3.3: the source MUST rotate `source_onion_secret` per route epoch.
    #[test]
    fn a_secret_may_not_serve_two_epochs() {
        let secret = [0xC3u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&secret, 10).expect("first binding");
        assert_eq!(
            binding
                .bind(&secret, 11)
                .expect_err("rotation per epoch is a MUST"),
            SecretEpochError::ReusedAcrossEpochs {
                bound_epoch: 10,
                attempted_epoch: 11
            }
        );
        // The refusal leaves the recorded binding intact.
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    /// A rotated secret is accepted in the next epoch — the gate refuses reuse,
    /// it does not freeze the source.
    #[test]
    fn a_rotated_secret_serves_the_next_epoch() {
        let first = [0xC3u8; 32];
        let second = [0xD4u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&first, 10).expect("epoch 10");
        binding
            .bind(&second, 11)
            .expect("a fresh secret in epoch 11");
        assert_eq!(binding.epoch_of(&first), Some(10));
        assert_eq!(binding.epoch_of(&second), Some(11));
    }

    /// The binding is not a standalone store that a caller may forget: the wired
    /// path refuses a secret that already served an earlier epoch.
    #[test]
    fn the_wired_path_refuses_a_secret_that_already_served_another_epoch() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let mut binding = SecretEpochBinding::new();

        // Epoch 10: the secret serves, and is bound.
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);
        construct_at(
            &plan,
            &registry_reading_epoch(10),
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect("epoch 10");

        // Epoch 11: the same secret is offered again, and is refused.
        let plan = plan_on(11, &secret, &nonce, &hops, &scores);
        let err = construct_at(
            &plan,
            &registry_reading_epoch(11),
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect_err("the secret already served epoch 10");
        assert_eq!(
            err,
            ConstructionReadError::SecretReused(SecretEpochError::ReusedAcrossEpochs {
                bound_epoch: 10,
                attempted_epoch: 11
            })
        );
    }
}
