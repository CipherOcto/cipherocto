//! Root authority — a test-environment selection that designates unilaterally.
//!
//! A production election is a vote among candidates. A test environment needs
//! the opposite: one authority that simply says who holds the seat, so a
//! multi-node scenario can be driven without standing up a quorum.
//!
//! # Why this is a separate function and not a `GovernanceModel` variant
//!
//! `elect_coordinator` routes on `GovernanceModel`, and a variant there would be
//! reachable from every caller that passes a model — including a production one
//! that was handed the wrong discriminant. A unilateral designation that can be
//! selected by a `u16` is a production election that silently stopped being an
//! election.
//!
//! So this is a distinct entry point that takes a [`RootAuthority`] token. The
//! token is not a security boundary — a test binary legitimately needs one — it
//! is a **greppable acknowledgement**: every use of unilateral designation in
//! the tree is a call to `acknowledge_test_environment`, and a reviewer can find
//! all of them with one search.
//!
//! # The invariant that is enforced
//!
//! The designator MUST be a bound candidate for the scope. A root authority may
//! choose *which* candidate holds the seat; it may not invent a holder that
//! never declared itself. That is the line between a test convenience and a
//! backdoor, and it is enforced here rather than trusted.
//!
//! # Role-agnostic
//!
//! This module takes a [`ScopeId`], not a mission id, and its error type
//! carries no variant from the mission-scoped `CoordinatorError`. It does not
//! route through `elect_coordinator` at all: a unilateral designation does not
//! count ballots, so there is no election substrate to refuse it. An earlier
//! revision carried a `Substrate(CoordinatorError)` variant for that
//! hypothetical; it was never constructed, and it was the only thing coupling
//! this module to the mission-specific election.

use octo_scope::ScopeId;

use crate::candidacy::CandidateSet;
use crate::state::{CoordinatorId, ElectionTally};

/// The governance-model discriminant a root-authority tally carries.
///
/// In the extension namespace, not the canonical `0x0001..=0x0005` range: a
/// root designation is deliberately **not** a governance model, and putting it
/// beside the canonical models would let it be mistaken for one.
pub const ROOT_AUTHORITY_MODEL: u16 = 0x0100;

/// Why a unilateral designation was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RootAuthorityError {
    /// The scope has no bound candidates, so there is nobody to designate.
    #[error("no candidate is bound to this scope")]
    NoCandidates,
    /// The designator is not a bound candidate for the scope. A root authority
    /// chooses among candidates; it does not create one.
    #[error("the designator is not a bound candidate for this scope")]
    NotACandidate,
}

/// The token a unilateral designation requires.
///
/// Constructed only by [`RootAuthority::acknowledge_test_environment`], so every
/// use is greppable. See the module documentation for why this is an
/// acknowledgement and not a security boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootAuthority {
    _private: (),
}

impl RootAuthority {
    /// Acknowledge that the caller is designating unilaterally, in a test
    /// environment.
    ///
    /// A production election path MUST NOT call this. There is no type-level
    /// proof available here — a test binary is a real binary — so the
    /// obligation is review, and this constructor is what makes the review
    /// possible.
    #[must_use]
    pub fn acknowledge_test_environment() -> Self {
        Self { _private: () }
    }
}

/// Designate a seat's holder unilaterally, among the scope's bound candidates.
///
/// Produces an [`ElectionTally`] so the result composes with the same registry
/// and persistence path a voted election would take — a root designation and a
/// voted election differ in **how** the winner was chosen, not in what a
/// consumer must do with the outcome.
///
/// # Errors
/// - [`RootAuthorityError::NoCandidates`] when the scope has no bound candidate.
/// - [`RootAuthorityError::NotACandidate`] when the designator is not bound to
///   the scope.
pub fn designate_unilaterally(
    _authority: &RootAuthority,
    scope: &ScopeId,
    designator: CoordinatorId,
    election_epoch: u64,
    candidates: &CandidateSet,
) -> Result<ElectionTally, RootAuthorityError> {
    if candidates.candidates_for(scope).is_empty() {
        return Err(RootAuthorityError::NoCandidates);
    }
    if !candidates.contains(scope, &designator) {
        return Err(RootAuthorityError::NotACandidate);
    }

    Ok(ElectionTally {
        election_id: scope.election_id(election_epoch, 0x00),
        scope: *scope,
        election_epoch,
        // A unilateral designation closes when it is made: there is no quorum
        // to wait for and no timeout to reach.
        closed_epoch: election_epoch,
        governance_model: ROOT_AUTHORITY_MODEL,
        // No ballots: nothing voted. A tally that claimed ballots here would
        // be a tally a consumer could not distinguish from a real vote.
        ballots: Vec::new(),
        winner: designator,
        votes_received: 0,
        votes_total: 0,
    })
}
