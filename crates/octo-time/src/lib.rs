//! The canonical home for **clock, epoch, finality and calendar** substrate
//! (Layer B).
//!
//! # Why this crate exists
//!
//! These concerns used to be spread across three crates: the clock
//! registry lived in `octo-coordinator-types`, the epoch sources lived in
//! `octo-network`, and the finality vocabulary lived in `octo-reputation`. Each
//! of those is a legitimate owner of something *else*, and none of them is the
//! owner of time. The result was that a consumer asking "what is an epoch
//! reading" had to know which crate it happened to live in this year.
//!
//! Calendar arithmetic joined later, for the same reason: two crates each
//! carried a byte-equivalent copy of the same day-count rule. It is here
//! because it is a *rule*, not because it is a format — see [`calendar`].
//!
//! # The placement rules this crate follows
//!
//! These are the criteria the split was made on, stated so the next move is
//! decidable rather than a matter of taste:
//!
//! 1. **One home per concept.** When two crates could own a concept, the lower
//!    one owns it. A clock that both the coordinator substrate and the network
//!    layer need belongs below both.
//! 2. **Types, rules and vocabularies move down; policy values stay put.**
//!    `MIN_FINALITY_BLOCKS = 12` stays in `octo-reputation` because RFC-0955
//!    owns it, and the one-hour epoch floor stays with the RFC that mandates
//!    it. What moves is the *shape* those values are expressed in — the depth
//!    type, the finalized-head observation, the epoch numbering rule.
//! 3. **This crate may not depend on anything above it.** That is what forced
//!    [`ScopeId`](octo_scope::ScopeId) into its own crate below: a clock keyed
//!    by scope cannot depend on a coordinator crate that needs the clock.
//! 4. **No parallel abstractions.** A crate that hand-rolled its own clock
//!    consumes this one. Two clock traits in one tree is one too many, and the
//!    second one is always the one that drifts.
//!
//! # Layer discipline
//!
//! Layer B: types, a registry, and pure validation. The built-in sources take a
//! caller-supplied observation function rather than reading a clock, so this
//! crate performs no I/O and owns no clock of its own.
//!
//! # What is deliberately not here
//!
//! No finality gadget. Accountable finality requires slashable stake and a
//! validator set; this crate has neither, and finality is incompatible with
//! dynamic availability anyway. It holds the *vocabulary* a consumer needs to
//! say what it observed and how deep it is — not a claim that anything is
//! final.

/// The clock as a toolbox — an open [`clock::ClockId`], a
/// [`clock::ClockRegistry`], and built-in sources that each declare honestly
/// what they cannot do.
pub mod clock;

/// Epoch sources over agreed state, and the epoch-numbering rule the tree's
/// epoch-consuming types require. The minimum epoch length is the **caller's**
/// policy, not this crate's.
pub mod epoch;

/// Finality vocabulary — an observation of a chain's finalized head, and the
/// depth comparison. The depth itself is the **caller's** policy, not this
/// crate's.
pub mod finality;

/// Wall-clock observation — what time this node thinks it is. Distinct from
/// the epoch sources: this one is local and never agreed.
pub mod wall;

/// Calendar arithmetic over Unix time — the day-count to year/month/day rule.
/// Formatting stays with the caller; see the module doc.
pub mod calendar;
