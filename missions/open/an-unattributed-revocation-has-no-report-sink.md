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

- **Every caller of `revocation_event` discards the attribution.**
  `crates/octo-ident-storage/src/holder_registry.rs:511` is `is_revoked`, which
  calls `revocation_event` and keeps only `.is_some()` — so the attribution is
  computed and thrown away on the hot path, and the signature verification behind
  it runs on every revocation check for nothing. The only other caller in the tree
  is a test (`crates/octo-ident-storage/tests/revocation_proofs.rs:920`). The two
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

**The discarded attribution is also a cost question, not only a reporting gap.**
Because `is_revoked` computes the attribution and drops it, every revocation
check pays for rebuilding the record and verifying the signature. This mission
should say whether the report path reuses that computation or whether the two
should be separated — an attribution that is computed, discarded, and then
recomputed to report is wasted work on the path that decides whether a capability
is live.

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

**1a. The discarded attribution was paid on the SERVE path, not only on a check
(the finding as first recorded).**
The mission says `is_revoked` "keeps only `.is_some()`". True, and the
consequence is larger than stated: `lookup_active`
(`crates/octo-ident-storage/src/holder_registry.rs:397-425`) answers revocation
by calling `is_revoked` at `:412`, and `is_revoked` at `:530` calls
`revocation_event`. **So every capability lookup that hits a revoked capability
rebuilds the record, checks the row's key against its content address, and
verifies the Ed25519 signature — then discards all of it.** The cost is not on a
diagnostic path; it is on the path that decides whether a capability is live.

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

**4. The bound cannot be settled independently of AC13.** D6 records that nothing
bounds distinct capabilities revoked, and the mission's item 3 wants a bound "in
total". A total bound on reports is only meaningful alongside a bound on rows:
with rows unbounded, a per-row report fires without limit and a total bound means
dropping reports. **So this mission's bound and
`nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`'s
admission bound are one decision with two consumers**, and the trigger question
(per read, once per row, or once per row per epoch) is downstream of it.

**5. The cheapest correct shape, which the cost finding points at.** If the report
fires once per row rather than per read, the attribution should be computed
**once, when the row is first seen**, and the per-read path should read the
verdict rather than recompute it. That removes the signature verification from
the hot path entirely — it becomes a one-off cost per row — and it makes the
trigger self-enforcing. But a stored verdict is state, and a stored verdict is
exactly what makes a "the reader's own record says so" claim checkable, which is
the property RFC-0978's R24 reasoning relies on elsewhere. **So the design
question is not only where the report goes but whether a verdict is cached, and
a cached verdict needs an invalidation rule.**

## What this mission must do

1. Specify the report's **destination** — what the operator reads, and through
   what channel.
2. Specify the **trigger**: per read, once per row, or once per row per epoch.
3. Specify the **bound**, in total and not only per row, so an attacker who can
   get rows written cannot make a peer's report channel grow without limit. This
   is the same shape as RFC-0978's requirement that the naming of a hole be
   bounded in total.
4. Define what "MUST NOT serve the capability as though the revocation were
   ordinary" means in terms of the existing serve path.

## Acceptance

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
