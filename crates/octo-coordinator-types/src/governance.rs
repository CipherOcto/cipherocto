//! Governance models as a **registry**, not an enum.
//!
//! # Why the enum is gone
//!
//! `GovernanceModel` used to be a five-variant `#[repr(u16)]` enum. Two of its
//! variants returned `GovernanceModelNotImplemented`, and adding a sixth meant
//! editing the enum in this crate and reviewing every match site across the
//! tree — which is the "central edit + cross-crate review" that CLAUDE.md
//! §Extension over enumeration exists to prevent. `#[non_exhaustive]` does not
//! solve it: it forces a wildcard arm at match sites, but **nobody outside the
//! crate can register a model**.
//!
//! [`ScopeKind`](crate::candidacy::ScopeKind) already got this right — a `u16`
//! newtype with named constants and an extension namespace. This module applies
//! the same discipline to governance, and separates the two things the enum
//! conflated:
//!
//! | | What it is | Stability |
//! | --- | --- | --- |
//! | [`GovernanceModelId`] | the wire discriminant naming *which* model is in use | frozen; adding one is an allocation |
//! | [`GovernancePolicy`] | what that id *does* | volatile; third parties register it |
//!
//! # The id range
//!
//! Canonical ids are `0x0001..=0x0005`. `0x0004` and `0x0005` are **reserved
//! and unregistered** — see §The deferred models. `0x0006..=0x00FF` is reserved
//! and the registry refuses it. `0x0100..=0xFFFF` is the extension namespace,
//! which is where [`REPUTATION_WEIGHTED_MODEL`](crate::weighted::REPUTATION_WEIGHTED_MODEL)
//! and [`ROOT_AUTHORITY_MODEL`](crate::root::ROOT_AUTHORITY_MODEL) already sit.
//!
//! # The deferred models
//!
//! `AI_ASSISTED` and `AUTONOMOUS` were `GovernanceModelNotImplemented`. With a
//! registry that framing is wrong: the core no longer knows which models exist,
//! so "not implemented" is not a property it can have. An unregistered id is a
//! *registry state*, reported as [`ElectionError::UnregisteredModel`]. A third
//! party registers a policy under the reserved id and the model exists.
//!
//! # The one tally
//!
//! Every ballot-driven policy routes through
//! [`elect_weighted`](crate::weighted::elect_weighted). Reputation, stake and
//! representative weight differ only in what fills a
//! [`VoterWeight`](crate::weighted::VoterWeight), so a second tally over the
//! same inputs would be a parallel abstraction — and a second, unweighted tally
//! is exactly what produced the `elect_dao` defect this module replaces.
//!
//! # Layer discipline
//!
//! Layer B: pure types plus deterministic tallying. No I/O, no storage, no
//! clock. What a weight *means* is the caller's to define; what a quorum *is*
//! is the policy's.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use borsh::{BorshDeserialize, BorshSerialize};

use crate::candidacy::{CandidateSet, ScopeId};
use crate::state::{CoordinatorId, ElectionBallot, ElectionTally};
use crate::weighted::{elect_weighted, VoterWeight, WeightedElectionError};

/// Governance model id — an open `u16` discriminator.
///
/// A newtype rather than an enum, per CLAUDE.md §Extension over enumeration:
/// the canonical ids are named constants and `0x0100..=0xFFFF` is the
/// RFC-allocated extension namespace, so a new model is an allocation rather
/// than a central edit. Old code fails closed on an unregistered id rather than
/// mis-reading it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
)]
pub struct GovernanceModelId(pub u16);

impl GovernanceModelId {
    /// Creator-designated genesis; replacement by 2/3 of counted weight.
    pub const CENTRALIZED: GovernanceModelId = GovernanceModelId(0x0001);
    /// One ballot per voter, weighted by the voter's stake.
    pub const DAO: GovernanceModelId = GovernanceModelId(0x0002);
    /// One ballot per voter, weighted by the voter's representative weight.
    pub const FEDERATED: GovernanceModelId = GovernanceModelId(0x0003);
    /// Reserved, unregistered: AI proposes, humans ratify.
    pub const AI_ASSISTED: GovernanceModelId = GovernanceModelId(0x0004);
    /// Reserved, unregistered: protocol-defined rotation by term ordering.
    pub const AUTONOMOUS: GovernanceModelId = GovernanceModelId(0x0005);

    /// First allocated extension slot. `0x0100..=0xFFFF` is the extension
    /// namespace; `0x0006..=0x00FF` is reserved.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// The wire value.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Whether this is one of the five canonical ids.
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0005
    }

    /// Whether this is in the extension namespace.
    #[must_use]
    pub const fn is_extension(self) -> bool {
        self.0 >= Self::FIRST_EXTENSION
    }

    /// Whether this is in the reserved range — neither canonical nor extension.
    /// The registry refuses to hold a policy at a reserved id.
    #[must_use]
    pub const fn is_reserved(self) -> bool {
        !self.is_canonical() && !self.is_extension()
    }
}

impl core::fmt::Display for GovernanceModelId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}

/// Why an election was refused.
///
/// Deliberately **not** [`crate::state::CoordinatorError`]: that type is
/// mission-scoped, and a role-agnostic election must not borrow its variants —
/// the same reasoning [`crate::root`] gives for its own error type.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ElectionError {
    /// The scope has no bound candidates, so there is nobody to elect.
    #[error("no candidate is bound to this scope")]
    NoCandidates,
    /// No eligible ballot was cast.
    #[error("no eligible ballot was cast")]
    NoBallots,
    /// No policy is registered under this id.
    ///
    /// Distinct from a policy that refuses: this says the *registry* has nothing
    /// for the id, which is the state the two reserved models are in.
    #[error("no governance policy is registered under model {model}")]
    UnregisteredModel {
        /// The id that resolved to nothing.
        model: GovernanceModelId,
    },
    /// A ballot's voter has no eligibility entry.
    ///
    /// Refused rather than dropped: a ballot from a voter this node has no
    /// eligibility record for means the two nodes disagree about the electorate,
    /// and running the election anyway produces a winner another replica would
    /// not reproduce.
    #[error("ballot's voter has no eligibility entry")]
    UnknownVoter {
        /// The voter with no eligibility entry.
        voter: CoordinatorId,
    },
    /// A unilateral designation named a node that is not a bound candidate.
    ///
    /// The invariant [`crate::root`] enforces: a designator chooses *which*
    /// candidate holds the seat, it does not invent a holder.
    #[error("the designator is not a bound candidate for this scope")]
    DesignatorNotACandidate {
        /// The designator that is not a candidate.
        designator: CoordinatorId,
    },
    /// A genesis designation was required and none was supplied.
    #[error("no ballots and no designator: nothing can hold the seat")]
    NoDesignator,
    /// The weighted tally refused, with its figures.
    #[error(transparent)]
    Weighted(#[from] WeightedElectionError),
}

/// Everything a policy may read. One shape, so a policy is a rule and not a
/// signature.
///
/// A policy uses what it needs and ignores the rest; the fields it ignores are
/// not thereby optional for the *caller*, because another policy may need them.
/// The registry cannot know which, so the input carries all of them.
pub struct ElectionInput<'a> {
    /// The seat being filled.
    pub scope: &'a ScopeId,
    /// The epoch the election runs at.
    pub election_epoch: u64,
    /// Ballots cast. Not yet filtered by eligibility.
    pub ballots: &'a [ElectionBallot],
    /// Voter eligibility records.
    pub voters: &'a [crate::election::VoterEligibility],
    /// Per-voter weights, for policies that weigh a vote.
    pub weights: &'a [VoterWeight],
    /// The nodes that may hold the seat.
    pub candidates: &'a CandidateSet,
    /// A unilateral designator, for policies that accept one.
    pub designator: Option<CoordinatorId>,
}

/// A governance model: how a seat is filled.
///
/// The extension point. A third party implements this and registers it under an
/// id in the extension namespace; no edit to this crate is required.
pub trait GovernancePolicy: Send + Sync {
    /// The id this policy answers to.
    fn id(&self) -> GovernanceModelId;

    /// Fill the seat, or refuse with a reason.
    ///
    /// # Errors
    /// Any [`ElectionError`]. A policy must refuse rather than silently drop a
    /// ballot, treat an absent weight as zero, or saturate a total.
    fn elect(&self, input: &ElectionInput<'_>) -> Result<ElectionTally, ElectionError>;
}

/// Why a registration was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    /// A policy is already registered under this id.
    ///
    /// Refused even when the two policies are byte-identical: two behaviours
    /// under one id is an ambiguity, not a redundancy. Mirrors
    /// `octo_ident::AlgorithmRegistry`.
    #[error("a governance policy is already registered under model {model}")]
    DuplicateModel {
        /// The id that is already taken.
        model: GovernanceModelId,
    },
    /// The id is in the reserved range `0x0006..=0x00FF`.
    #[error("model {model} is in the reserved range and cannot be registered")]
    ReservedId {
        /// The rejected id.
        model: GovernanceModelId,
    },
}

/// The registry of governance policies.
///
/// `RwLock<BTreeMap<..>>` so registration is ordered and an id lookup is
/// deterministic. Mirrors `octo_ident::AlgorithmRegistry`.
#[derive(Default)]
pub struct GovernanceRegistry {
    inner: RwLock<BTreeMap<GovernanceModelId, Arc<dyn GovernancePolicy>>>,
}

impl core::fmt::Debug for GovernanceRegistry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let ids = self.ids();
        f.debug_struct("GovernanceRegistry")
            .field("models", &ids)
            .finish()
    }
}

impl GovernanceRegistry {
    /// An empty registry. Nothing is registered, so every id refuses.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry holding the three built-in policies.
    ///
    /// The "options to start": [`CentralizedPolicy`], [`StakeWeightedPolicy`]
    /// and [`RepresentativePolicy`]. `AI_ASSISTED` and `AUTONOMOUS` are
    /// deliberately **not** registered — they are reserved ids, and an
    /// unregistered id fails closed.
    #[must_use]
    pub fn with_builtins() -> Self {
        let registry = Self::new();
        // Built-ins sit at canonical ids, which registration accepts, and they
        // cannot collide with each other, so this cannot fail.
        registry
            .register(Arc::new(CentralizedPolicy))
            .expect("built-in Centralized registers");
        registry
            .register(Arc::new(StakeWeightedPolicy::default()))
            .expect("built-in DAO registers");
        registry
            .register(Arc::new(RepresentativePolicy::default()))
            .expect("built-in Federated registers");
        registry
    }

    /// Register a policy.
    ///
    /// # Errors
    /// [`RegistryError::ReservedId`] for `0x0006..=0x00FF`,
    /// [`RegistryError::DuplicateModel`] when the id is taken — even by a
    /// byte-identical policy. The id is the policy's own `id()`, so a policy
    /// cannot be registered under an id it does not claim.
    pub fn register(&self, policy: Arc<dyn GovernancePolicy>) -> Result<(), RegistryError> {
        let model = policy.id();
        if model.is_reserved() {
            return Err(RegistryError::ReservedId { model });
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.contains_key(&model) {
            return Err(RegistryError::DuplicateModel { model });
        }
        guard.insert(model, policy);
        Ok(())
    }

    /// Whether a policy is registered under `model`.
    #[must_use]
    pub fn contains(&self, model: GovernanceModelId) -> bool {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(&model)
    }

    /// The registered ids, in ascending order.
    #[must_use]
    pub fn ids(&self) -> Vec<GovernanceModelId> {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .keys()
            .copied()
            .collect()
    }

    /// Fill a seat under `model`.
    ///
    /// # Errors
    /// [`ElectionError::UnregisteredModel`] when no policy is registered under
    /// `model`, otherwise whatever the policy refuses with.
    pub fn elect(
        &self,
        model: GovernanceModelId,
        input: &ElectionInput<'_>,
    ) -> Result<ElectionTally, ElectionError> {
        let policy = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&model)
            .cloned()
            .ok_or(ElectionError::UnregisteredModel { model })?;
        policy.elect(input)
    }
}

// -----------------------------------------------------------------------------
// Shared eligibility filter
// -----------------------------------------------------------------------------

/// Filter ballots to eligible voters, refusing a ballot whose voter has no
/// eligibility record.
///
/// A *known but ineligible* voter — slash-banned, under the trust floor, not a
/// participant — is excluded by the rule, and the tally records exactly which
/// ballots counted. A *unknown* voter is refused: it means this node and the
/// voter's disagree about the electorate, and running anyway produces a winner
/// another replica would not reproduce.
fn eligible_ballots(input: &ElectionInput<'_>) -> Result<Vec<ElectionBallot>, ElectionError> {
    let mut ordered: Vec<ElectionBallot> = Vec::with_capacity(input.ballots.len());
    for ballot in input.ballots {
        let Some(eligibility) = input
            .voters
            .iter()
            .find(|v| v.voter == ballot.voter_peer_id)
        else {
            return Err(ElectionError::UnknownVoter {
                voter: ballot.voter_peer_id,
            });
        };
        if eligibility.is_eligible() {
            ordered.push(ballot.clone());
        }
    }
    ordered.sort_by(|a, b| {
        a.voter_peer_id
            .cmp(&b.voter_peer_id)
            .then(a.ballot_epoch.cmp(&b.ballot_epoch))
    });
    Ok(ordered)
}

/// Quorum in basis points for "at least two thirds".
///
/// `6666`, not `6667`: at `total = 3`, two thirds is exactly 2, and `6667`
/// would demand 3. Verified against the integer form `ceil(total * 2 / 3)`.
pub const TWO_THIRDS_BPS: u32 = 6_666;

/// Quorum in basis points for "strictly more than half".
///
/// `5001`, not `5000`: at an even total, exactly half must **not** carry a
/// majority. Matches the integer form `total / 2 + 1`.
pub const MAJORITY_BPS: u32 = 5_001;

// -----------------------------------------------------------------------------
// Built-in policy: Centralized
// -----------------------------------------------------------------------------

/// Creator-designated genesis; replacement by two thirds of counted ballots.
///
/// With no eligible ballot the designator holds the seat — and the designator
/// **must be a bound candidate**, the invariant [`crate::root`] enforces, so a
/// designation cannot invent a holder.
///
/// On replacement, each eligible voter's ballot counts 1. That is expressed as
/// a [`VoterWeight`] of 1 rather than a separate counting path, so the tally
/// still routes through the one weighted core and still refuses duplicates,
/// unbound candidates and an overflowing total.
#[derive(Clone, Copy, Debug, Default)]
pub struct CentralizedPolicy;

impl GovernancePolicy for CentralizedPolicy {
    fn id(&self) -> GovernanceModelId {
        GovernanceModelId::CENTRALIZED
    }

    fn elect(&self, input: &ElectionInput<'_>) -> Result<ElectionTally, ElectionError> {
        let ballots = eligible_ballots(input)?;
        if input.candidates.candidates_for(input.scope).is_empty() {
            return Err(ElectionError::NoCandidates);
        }

        if ballots.is_empty() {
            let designator = input.designator.ok_or(ElectionError::NoDesignator)?;
            if !input.candidates.contains(input.scope, &designator) {
                return Err(ElectionError::DesignatorNotACandidate { designator });
            }
            return Ok(ElectionTally {
                election_id: input.scope.election_id(input.election_epoch, 0x00),
                scope: *input.scope,
                election_epoch: input.election_epoch,
                closed_epoch: input.election_epoch,
                governance_model: self.id().get(),
                ballots: Vec::new(),
                winner: designator,
                votes_received: 0,
                votes_total: 0,
            });
        }

        // One ballot, one unit of weight.
        let weights: Vec<VoterWeight> = ballots
            .iter()
            .map(|b| VoterWeight::new(b.voter_peer_id, 1))
            .collect();

        Ok(elect_weighted(
            input.scope,
            input.election_epoch,
            &ballots,
            &weights,
            TWO_THIRDS_BPS,
            input.candidates,
            self.id(),
        )?)
    }
}

// -----------------------------------------------------------------------------
// Built-in policy: DAO (stake-weighted)
// -----------------------------------------------------------------------------

/// One ballot per voter, weighted by the **voter's** stake.
///
/// # What changed, and why
///
/// `elect_dao` compared a candidate's **ballot count** against half the **total
/// stake**. The in-tree comment said so plainly: it "mixes units", it "elects
/// the ballot-count leader, which the RFC's own table says should not change the
/// winner", and no canonical vector reached the branch. Re-scaling that
/// comparison would leave a tally whose `votes_received` no consumer can
/// interpret.
///
/// So DAO is a weighted vote: weight is the voter's stake, quorum is a share of
/// the total weight, and both tally fields are stake units. This is also the
/// shape a PBTS-style proposer needs, because PBTS states its guarantees in
/// **voting power**.
///
/// # The top-stake fallback is gone
///
/// The old branch fell back to "the top-stake candidate wins" when no candidate
/// reached a majority. That is not a vote — it ignores ballots entirely and
/// designates by plutocracy. A deployment that wants designation-by-stake
/// registers a *different policy*, which is what the registry is for.
#[derive(Clone, Copy, Debug)]
pub struct StakeWeightedPolicy {
    /// Quorum, in basis points of the total stake.
    pub quorum_bps: u32,
}

impl Default for StakeWeightedPolicy {
    fn default() -> Self {
        Self {
            quorum_bps: MAJORITY_BPS,
        }
    }
}

impl GovernancePolicy for StakeWeightedPolicy {
    fn id(&self) -> GovernanceModelId {
        GovernanceModelId::DAO
    }

    fn elect(&self, input: &ElectionInput<'_>) -> Result<ElectionTally, ElectionError> {
        let ballots = eligible_ballots(input)?;
        if ballots.is_empty() {
            return Err(ElectionError::NoBallots);
        }
        Ok(elect_weighted(
            input.scope,
            input.election_epoch,
            &ballots,
            input.weights,
            self.quorum_bps,
            input.candidates,
            self.id(),
        )?)
    }
}

// -----------------------------------------------------------------------------
// Built-in policy: Federated (representative-weighted)
// -----------------------------------------------------------------------------

/// One ballot per voter, weighted by the voter's **representative weight**.
///
/// # This is a quorum, not a BFT commit threshold
///
/// The old `elect_federated` documented itself as "`f+1` of `2f+1` Byzantine FT
/// consensus" while computing a majority over **ballot counts**. Two things
/// were wrong: the count was not weight, and `f+1` of `2f+1` is a simple
/// majority — not the `2f+1` of `3f+1` a BFT commit needs.
///
/// The default here is the honest version of the old rule: a strict majority of
/// total weight. A deployment needing a `2f+1`-of-`3f+1` commit threshold
/// constructs this policy with [`TWO_THIRDS_BPS`], or registers its own.
#[derive(Clone, Copy, Debug)]
pub struct RepresentativePolicy {
    /// Quorum, in basis points of the total representative weight.
    pub quorum_bps: u32,
}

impl Default for RepresentativePolicy {
    fn default() -> Self {
        Self {
            quorum_bps: MAJORITY_BPS,
        }
    }
}

impl GovernancePolicy for RepresentativePolicy {
    fn id(&self) -> GovernanceModelId {
        GovernanceModelId::FEDERATED
    }

    fn elect(&self, input: &ElectionInput<'_>) -> Result<ElectionTally, ElectionError> {
        let ballots = eligible_ballots(input)?;
        if ballots.is_empty() {
            return Err(ElectionError::NoBallots);
        }
        Ok(elect_weighted(
            input.scope,
            input.election_epoch,
            &ballots,
            input.weights,
            self.quorum_bps,
            input.candidates,
            self.id(),
        )?)
    }
}
