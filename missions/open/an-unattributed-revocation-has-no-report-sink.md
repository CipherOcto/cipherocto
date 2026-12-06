---
name: an-unattributed-revocation-has-no-report-sink
description: "RFC-0957-A2's R19 requires a peer holding a revocation it cannot attribute to report it to the operator, but names no destination, no trigger and no bound. Because a revocation row cannot be removed and a revocation cannot be revoked, an unattributed row is a permanent denial with no evidence — so the reporting obligation is the whole of the remaining defence. With D6 recording that nothing bounds distinct capabilities revoked, the obligation is unbounded in both rows and reports. Created by RFC-0957-A2's Condition 2a."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
---

# Mission `an-unattributed-revocation-has-no-report-sink` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2a** when that RFC was accepted on
2026-12-06. AC11 is unchecked and cannot be checked until this mission specifies
the sink, the trigger and the bound.

## The gap

RFC-0957-A2's R19 requires a peer that holds a revocation it cannot attribute to
**report it to the operator**, and MUST NOT serve the capability as though the
revocation were ordinary.

The obligation exists because nothing else is left. A revocation row cannot be
removed (R13a) and a revocation cannot be revoked (D8), so an unattributed row is
a **permanent** denial with no evidence — the reporting obligation is the whole of
the remaining defence, and it is not optional.

**But R19 names no destination, does not say whether the report fires per read or
once per row, and bounds nothing.** Three gaps follow:

- **No caller of `revocation_event` exists outside tests, so the attribution is
  never computed outside tests.** `is_revoked` no longer calls it — it answers
  from **presence alone**, as RFC-0977's Rule F6 requires — and every remaining
  call site in the tree is a test
  (`crates/octo-ident-storage/tests/revocation_proofs.rs` and
  `tests/read_predicate_and_attribution_are_separate.rs`). **So R19's report has
  no possible trigger today, and not merely no destination**: nothing outside a
  test ever learns that a row is unattributed. The two
  other `revocation_event` implementations in the tree
  (`crates/quota-router-core/src/ingress/capability_verifier.rs:261` and
  `crates/quota-router-core/src/ingress/authenticator.rs:463`) are **test doubles
  that return `Ok(None)`**, so they neither consume nor exercise it.
- "MUST NOT serve the capability as though the revocation were ordinary" is
  undefined — the only serve semantics in the tree is `lookup_active` refusing.
- With D6 recording that nothing bounds the number of **distinct** capabilities
  revoked, "report every unattributed revocation" is unbounded in both rows and
  reports.

**A MUST with no destination is not a defence, and RFC-0957-A2 does not claim it
is one.** AC11 records that the sink, the trigger and the bound are part of the
criterion, not an implementation detail.

**The cost question this paragraph asked is settled, and its premise is
withdrawn.** `is_revoked` no longer computes an attribution, so no revocation
check pays for a discarded verification. What the mission must say instead is the
opposite of what this paragraph assumed: because the read predicate and the
attribution path are deliberately separate, **the report path cannot reuse a
computation the serve path no longer performs**. Reporting an unattributed row
means making a **new** call to `revocation_event`, on a path chosen for it.

## Scoped against the tree — the cost is on the serve path, and the answer type has no room for it

**1. The discarded attribution was paid on the SERVE path, and that is now FIXED
(2026-12-06).** `is_revoked` answered `self.revocation_event(..)?.is_some()`,
which rebuilt the record, checked the row's key against its content address and
verified the Ed25519 signature — then discarded all of it. `lookup_active`
answers revocation through `is_revoked`, so **every capability lookup that hit a
revoked capability paid a signature verification for a verdict that does not
depend on it.** `is_revoked` now answers from **presence alone**
(`SELECT 1 FROM revocation_events WHERE cap_root_hash = ?`), which is what
RFC-0977's Rule F6 says — a capability is revoked **iff** a row exists — and
what its §Algorithms note states outright: _"`is_revoked` says so **without
verifying anything**."_ The attribution path still verifies, and
`tests/read_predicate_and_attribution_are_separate.rs` pins the separation from
both sides so a future "simplification" back into `revocation_event` fails.
**This removes the cost finding; it does not discharge R19**, which still needs
a destination, a trigger and a bound.

**1a. SUPERSEDED by item 1 — the finding as first recorded, in the past tense.**
`lookup_active` (`crates/octo-ident-storage/src/holder_registry.rs:397-425`)
answers revocation by calling `is_revoked` at `:412`, and `is_revoked` **used to**
call `revocation_event` — so every capability lookup that hit a revoked
capability rebuilt the record, checked the row's key against its content address,
and verified the Ed25519 signature, then discarded all of it. The cost was on the
path that decides whether a capability is live, not on a diagnostic path.
**None of that is true of the tree today**, and the line reference this finding
gave (`:530`) no longer names the call it described: `is_revoked` is now at
`:579` and answers from presence alone. The finding is kept because the
correction is the record; it is not a live item.

**2. `LookupAnswer` has no field to carry the attribution, so R19's "MUST NOT
serve the capability as though the revocation were ordinary" cannot be expressed
today.** `LookupAnswer` (`crates/octo-cap-macaroon/src/holder_registry.rs:88-93`)
carries exactly two fields: `record: Option<HolderRecord>` and
`staleness: Staleness`. A revoked capability answers
`LookupAnswer::with(None, staleness)` — **the same shape as "no record exists"**
(`:416`). A caller cannot distinguish "this capability is revoked and I can name
the revoker" from "revoked and I cannot" from "there is no such capability",
because the type does not carry the distinction. Item 4 of this mission is
therefore **a type change to a Layer B struct**, not a serve-path tweak.

**3. There is no sink of any kind in `octo-ident-storage`, so the destination is
not merely unnamed — nothing exists to name.** A grep for `tracing::`, `audit`,
`report` or `sink` across `crates/octo-ident-storage/src/` returns only prose in
comments. The crate has no operator channel, no event log and no audit trail.
Whatever R19's destination is, it must be built, and `octo-ident-storage` has no
dependency that could carry one. **So the destination is an architecture
decision — which crate owns an operator channel, and at which layer — and not a
choice among options that exist.**

> **Corrected 2026-12-06 — the last two sentences are false, and the correction
> narrows the decision.** `octo-ident-storage` **does** declare a dependency
> that could carry an operator channel: `tracing.workspace = true`, at
> `Cargo.toml:63`. The crate declares it and **uses it nowhere** — zero
> references in the whole crate, no feature gate that could use one — so the
> finding's own grep was right that nothing emits, and wrong that nothing could.
> **So the destination is not "an architecture decision among options that do not
> exist"**: the emitting dependency is already declared at Layer C, and what is
> missing is a decision to use it and a bound on what it may carry. The bound
> remains the hard part and is still item 3's — it cannot be settled
> independently of the sibling mission's admission bound. The unused declaration
> is a defect in its own right and is filed as
> `three-crates-declare-tracing-and-use-it-nowhere`.

**4. The bound cannot be settled independently of AC13.** D6 records that nothing
bounds distinct capabilities revoked, and the mission's item 3 wants a bound "in
total". A total bound on reports is only meaningful alongside a bound on rows:
with rows unbounded, a per-row report fires without limit and a total bound means
dropping reports. **So this mission's bound and
`nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`'s
admission bound are one decision with two consumers**, and the trigger question
(per read, once per row, or once per row per epoch) is downstream of it.

**5. The cheapest correct shape, and the reason it is no longer a
hot-path argument.** If the report fires once per row rather than per read, the
attribution should be computed **once, when the row is first seen**, and the
per-read path should read the verdict rather than recompute it. That makes the
trigger self-enforcing. **It no longer removes a signature verification from the
hot path, because the hot path does not verify**: `is_revoked` answers from
presence alone. So the argument for caching is the trigger and the bound, not
the cost. But a stored verdict is state, and a stored verdict is
exactly what makes a "the reader's own record says so" claim checkable, which is
the property RFC-0978's R24 reasoning relies on elsewhere. **So the design
question is not only where the report goes but whether a verdict is cached, and
a cached verdict needs an invalidation rule.**

## What this mission must do

1. Specify the report's **destination** — what the operator reads, and through
   what channel.
   1a. Specify the **call site**: what calls `revocation_event` and acts on an
   `Unattributed` answer. **Nothing outside a test does today**, so the report
   needs a path that exists before it can have a destination.
2. Specify the **trigger**: per read, once per row, or once per row per epoch.
3. Specify the **bound**, in total and not only per row, so an attacker who can
   get rows written cannot make a peer's report channel grow without limit. This
   is the same shape as RFC-0978's requirement that the naming of a hole be
   bounded in total.
4. Define what "MUST NOT serve the capability as though the revocation were
   ordinary" means in terms of the existing serve path.

## Acceptance

- **A path outside tests calls `revocation_event` and reports an `Unattributed`
  row** — the trigger exists, and not only the sink.
- An unattributed revocation reaches the operator through a named channel.
- The trigger is specified and matches the implementation.
- The report channel is bounded in total, and a test shows it cannot grow without
  limit.
- AC11 is checked.

## References

- RFC-0957-A2 §3.5 (R19, R20), §4 (D2, D6, D8), §5 (AC11), §10 Condition 2a
- The sibling mission
  `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
  owns the growth bound this mission's report bound must be consistent with
