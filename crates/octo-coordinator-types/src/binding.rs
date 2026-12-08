//! Seat binding — which node holds which seat, from when.
//!
//! # Why this type exists
//!
//! Two mechanisms in the tree elect a holder for a seat, and they are not the
//! same mechanism. A mission coordinator is elected per term from ballots
//! ([`crate::weighted::elect_weighted`], [`crate::election::elect_coordinator`]).
//! A shard writer holds a **lease** — acquired, heartbeated, expired,
//! force-relinquished under a governance attestation (RFC-0862).
//!
//! Forcing them into one mechanism would give a lease a ballot count it has no
//! use for, or a tally a TTL it has no use for. What they must share is what
//! they elect *into*: the binding. The staleness gate's production freshness
//! source is this type, and until it existed neither mechanism produced a shape
//! the other — or the gate — could read.
//!
//! # The ordering is the epoch, and nothing else
//!
//! A binding is current for its scope because its epoch is the highest that
//! scope has seen. There is no clock here: [`crate`] is Layer B, pure types and
//! deterministic logic, and a clock is neither.
//!
//! RFC-0862 additionally orders same-term events by an HLC. That is a lease
//! concern and stays in `octo-sync`; if two bindings for one scope ever carry
//! the same epoch with different holders, this module **refuses** to rank them
//! rather than inventing a tie-break, because a tie-break the core does not own
//! is a tie-break two replicas can disagree about.
//!
//! # Epoch zero cannot be represented
//!
//! The advertisement rule is that an advertisement is admissible only when the
//! writer is real, which the substrate expresses as `epoch != 0`. Making epoch
//! zero unrepresentable turns that runtime check into a type property: a
//! [`SeatBinding`] in hand *is* a real writer. A caller cannot construct an
//! "unreal" binding and then check whether it is real.
//!
//! # Layer discipline
//!
//! Layer B: pure types plus deterministic comparison. No I/O, no storage, no
//! clock, no floats. `octo-sync` adapts its lease to this type, never the
//! reverse — `octo-sync` is a leaf workspace and the core must not depend on
//! it.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::state::{CoordinatorId, ElectionTally};
use octo_scope::ScopeId;

/// Why a binding was refused, or two bindings could not be ranked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BindingError {
    /// Epoch zero is not a binding. It is what an unset field encodes, and the
    /// advertisement rule reads `epoch != 0` as "the writer is real" — so a
    /// binding that could carry zero would let an unreal writer be advertised.
    #[error("epoch zero is not a binding: it is what an unset field encodes")]
    ZeroEpoch,
    /// A tally with no winner cannot bind a seat. `ElectionTally.winner` is a
    /// bare `CoordinatorId`, so the zero id is what an unset winner encodes.
    #[error("a tally with no winner cannot bind a seat")]
    TallyHasNoWinner,
    /// Two bindings for one scope carry the same epoch with different holders.
    ///
    /// Refused rather than tie-broken: the core owns no clock and no HLC, and a
    /// tie-break it invented would be one two replicas could disagree about.
    /// The lease layer resolves same-term ordering with its own HLC and hands
    /// this module a binding whose epoch already reflects it.
    #[error("two bindings for one scope share epoch {epoch} with different holders")]
    AmbiguousEpoch {
        /// The epoch both bindings claim.
        epoch: u64,
    },
    /// Two bindings name different scopes, so they do not compete.
    #[error("bindings name different scopes and do not compete")]
    ScopeMismatch {
        /// The first binding's scope.
        left: ScopeId,
        /// The second binding's scope.
        right: ScopeId,
    },
}

/// Which node holds which seat, from which epoch.
///
/// A binding is **current** for its scope while no binding with a higher epoch
/// exists for that scope. See [`SeatBinding::supersedes`].
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
)]
pub struct SeatBinding {
    /// The seat.
    pub scope: ScopeId,
    /// The node holding it.
    pub holder: CoordinatorId,
    /// The election epoch this binding takes effect at. Never zero.
    pub epoch: u64,
}

impl SeatBinding {
    /// Bind a seat to a holder at an epoch.
    ///
    /// # Errors
    /// [`BindingError::ZeroEpoch`] when `epoch` is zero.
    pub fn new(scope: ScopeId, holder: CoordinatorId, epoch: u64) -> Result<Self, BindingError> {
        if octo_time::epoch::is_reserved_epoch(epoch) {
            return Err(BindingError::ZeroEpoch);
        }
        Ok(Self {
            scope,
            holder,
            epoch,
        })
    }

    /// The binding an [`ElectionTally`] produces.
    ///
    /// This is the tally mechanism electing *into* the binding: a winner at an
    /// election epoch means that holder holds that seat from that epoch. The
    /// lease mechanism produces a binding of its own; both are the same type,
    /// which is the point.
    ///
    /// # Errors
    /// - [`BindingError::TallyHasNoWinner`] when the tally's winner is the zero
    ///   id, which is what an unset `winner` encodes.
    /// - [`BindingError::ZeroEpoch`] when the tally's epoch is zero.
    pub fn from_tally(tally: &ElectionTally) -> Result<Self, BindingError> {
        if tally.winner == [0u8; 32] {
            return Err(BindingError::TallyHasNoWinner);
        }
        Self::new(tally.scope, tally.winner, tally.election_epoch)
    }

    /// Whether this binding supersedes `other`.
    ///
    /// `Ok(true)` when this binding is for the same scope and carries a
    /// strictly higher epoch. `Ok(false)` when it carries a strictly lower
    /// one.
    ///
    /// # Errors
    /// - [`BindingError::ScopeMismatch`] when the two name different scopes —
    ///   they do not compete, and ranking them would be meaningless.
    /// - [`BindingError::AmbiguousEpoch`] when they share an epoch with
    ///   different holders. Refused rather than tie-broken: see the module
    ///   documentation.
    pub fn supersedes(&self, other: &Self) -> Result<bool, BindingError> {
        if self.scope != other.scope {
            return Err(BindingError::ScopeMismatch {
                left: self.scope,
                right: other.scope,
            });
        }
        match self.epoch.cmp(&other.epoch) {
            std::cmp::Ordering::Greater => Ok(true),
            std::cmp::Ordering::Less => Ok(false),
            std::cmp::Ordering::Equal => {
                if self.holder == other.holder {
                    // The same fact stated twice: neither supersedes, and that
                    // is not a conflict.
                    Ok(false)
                } else {
                    Err(BindingError::AmbiguousEpoch { epoch: self.epoch })
                }
            }
        }
    }

    /// The current binding among a set, or `None` when the set is empty.
    ///
    /// # Errors
    /// [`BindingError::ScopeMismatch`] when the set spans more than one scope,
    /// or [`BindingError::AmbiguousEpoch`] when the highest epoch is claimed by
    /// two different holders.
    pub fn current(bindings: &[Self]) -> Result<Option<Self>, BindingError> {
        let mut best: Option<Self> = None;
        for binding in bindings {
            match &best {
                None => best = Some(*binding),
                Some(current) => {
                    if binding.supersedes(current)? {
                        best = Some(*binding);
                    }
                }
            }
        }
        Ok(best)
    }
}
