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
2026-12-06.

**The three decisions are made and implemented (2026-12-06).** The destination,
the trigger and the bound are settled below and landed in
`crates/octo-ident-storage/src/unattributed_report.rs`, the registry, and the
composition root. What keeps this mission open is **not** the three gaps it was
created for — it is one residual the implementation could not close, recorded in
§What remains open rather than assumed away.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-ident-storage/src/unattributed_report.rs` and
its call sites at `8bd26ef43`. The Status above is accurate; this note records
the proof for a reader who trusts the filename.

**Claims that no longer hold.**

- "R19 … names no destination, no trigger and no bound." All three exist:
  the destination is the fixed `tracing` target
  `octo_ident_storage::unattributed_revocation`
  (`crates/octo-ident-storage/src/unattributed_report.rs:64`, `tracing::warn!`
  at `:163`, `:176`, `:210`, `:222`); the trigger is
  `UnattributedReporter::record` (`:152`) and `record_duplicate` (`:199`), called
  from `crates/octo-ident-storage/src/holder_registry.rs`; the bound is
  `UnattributedReportSummary` (`:106`) and `summary` (`:235`).
- "a peer holding a revocation it cannot attribute" has nowhere to report. The
  composition root wires it:
  `crates/octo-network/src/sync/composition.rs`.

**What genuinely remains open — as the file says, and it is not the three gaps
it was created for.**

- A caller that drives the adapter directly bypasses the applied-rows observer
  (`ReplicatingNode::session().adapter()` is reachable).
- The classification sweep is `O(rows)` per apply and nothing bounds rows, which
  is RFC-0957-A2's AC11 — a cost criterion, not a coverage one. The file assigns
  it to
  `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`.
- The channel's state is per process, so a restart re-reports rows already
  reported.

**Not verified.** I did not run the gates listed in the file's "The gates that
landed" table, so their mutation-check status is read from the file.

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

**2. `LookupAnswer` had no field to carry the attribution, so R19's "MUST NOT
serve the capability as though the revocation were ordinary" could not be
expressed when this was written.** `LookupAnswer`
(`crates/octo-cap-macaroon/src/holder_registry.rs:88-93`) **carried** exactly
two fields: `record: Option<HolderRecord>` and `staleness: Staleness`. A
revoked capability answered `LookupAnswer::with(None, staleness)` — **the same
shape as "no record exists"** (`:416`). A caller could not distinguish "this
capability is revoked and I can name the revoker" from "revoked and I cannot"
from "there is no such capability". **SUPERSEDED by §4 below, which added
`revoked: bool`; the attribution is still deliberately absent from the answer.**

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

## The three decisions, and what each one denies

Each decision below states what it **denies**, because a bound that does not say
what it costs is a guess.

### 1. Destination — `tracing`, and deliberately not a table

The operator channel is **`tracing`**: one `warn!` event per sighting under the
fixed target `octo_ident_storage::unattributed_revocation`, carrying only
fixed-width fields (the capability's 32-byte digest as 64 hex characters, and an
attribution reason truncated to 160 characters).

`octo-ident-storage` already declared `tracing` and used it nowhere, so this is
**not** a new dependency edge — the manifest entry now carries a rationale
comment saying what it is for.

**The destination is not a table in the registry's file, and that is a
correctness requirement rather than a preference.** That file is the one the row
channel replicates: a report table written there would travel to every peer, and
a writer that can get rows written could then grow every peer's report channel
without limit — the exact attack the bound exists to stop. **A sink that
replicates is not a sink.**

**What it denies:** nothing about the revocation. A subscriber that is not
configured receives nothing, which is why the channel's summary is also readable
programmatically through `StoolapHolderRegistry::unattributed_report_summary`.

### 2. Trigger — once per row, at first sight, per process

Not per read. The read path answers revocation from **presence alone**
(RFC-0977's Rule F6), and putting an attribution check there would put a
signature verification back on the path that decides whether a capability is
live — the cost item 1 of this mission removed.

First sight is recorded in the channel's own state, so a second sighting of one
capability emits nothing. Two call sites exist outside tests, and both were
needed:

- **`StoolapHolderRegistry::revoke()`**, after the write — this covers the
  F2.1 reuse path, where the bytes left in place are a row this method did not
  author.
- **the composition root**, at open, in **both** constructors — this covers the
  rows that arrived over the row channel, which the substrate applies without
  passing through `revoke()`. A composed node whose sweep fails is **refused**
  (`CompositionError::UnattributedReport`), because R19's report is the whole of
  the remaining defence and a node that cannot produce it must not serve.

### 3. Bound — by aggregation, not by refusal

At most **64 distinct** unattributed capabilities are reported individually.
Past that, per-row events stop, the sighting is **counted**, and one further
event announces that the channel is full. So the channel emits at most 65 events
however many rows an attacker gets written, and holds at most 64 digests.

**What it denies:** the operator learns the _count_ of the rows past the cap and
not their identities. **It denies no revocation, no attribution and no row** — a
report may be dropped; a revocation may not.

**This is why AC11 does not wait on the sibling mission.** The sibling's growth
bound can only be an **admission** control, which denies a genuine revocation
when it fires. This bound needs no such trade: it bounds what a node **emits**,
and bounding an emission costs evidence, never a revocation. The two bounds are
independent, and this one is enforceable today.

### 4. "MUST NOT serve the capability as though the revocation were ordinary"

`LookupAnswer` now carries `revoked: bool` (Layer B). A revoked capability
answers `LookupAnswer::revoked(staleness)` — the same absence of a record, and a
statement that the absence is a revocation rather than a capability that was
never minted. The field carries **presence only**: no signature is verified on
the read path, so the distinction costs one row lookup the read already
performed. _Who_ revoked stays a separate question with a separate caller, and
an unattributed row is reported rather than served.

## What remains open

**The mid-process coverage gap is CLOSED (2026-12-06), and what remains is
cost — not coverage.** The composition root now registers an applied-rows
observer on the session, so a row that arrives **while the node is running** is
classified as soon as the apply that carried it returns. The seam is
`octo_sync::observer::AppliedRowsObserver`: `octo-sync` is Layer B and knows
nothing about revocations, so the trait is generic and the composition root — the
one place that holds both — supplies the implementation. An observer that fails
makes the apply call fail and the rows stay applied, because a node that cannot
discharge an obligation about what it holds must not look as though it did.

Every path a composed node comes to hold a row by now notifies:

| Path                                   | Notified by                         |
| -------------------------------------- | ----------------------------------- |
| a row written locally                  | the `revoke()` hook                 |
| rows already held at open              | the sweep in both constructors      |
| rows applied from a peer while running | the session's applied-rows observer |

**Two residuals remain, and neither is a coverage gap inside the root's
contract.**

1. **A caller that drives the adapter directly bypasses the observer** —
   `ReplicatingNode::session().adapter()` is reachable, and an
   `apply_wal_entry_from` or a snapshot install issued through it does not pass
   through the session. This is the same shape as the integrity key: reaching
   past the root is outside its contract, and the module doc says so. No
   non-test caller does it, and the bound snapshot form refuses.
2. **The sweep is `O(rows)` per apply, and nothing bounds rows.** A peer that
   sends many small chunks makes a composed node re-classify its whole table each
   time — an amplification the emission bound does not address. It cannot be
   fixed here: the session deliberately does not parse an entry's bytes, so it
   cannot say which rows an entry carried, and a verdict cache would have to be
   unbounded to help. **This is D6's consequence, and it belongs to
   `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
   or to a substrate that reports which rows an entry carried.**

The channel's state is per process, so a restart re-reports rows that were
already reported — bounded, because the cap still holds, but not deduplicated
across restarts.

## Acceptance

- **A path outside tests calls `revocation_event` and reports an `Unattributed`
  row** — the trigger exists, and not only the sink. **Met:** `revoke()` and
  both composition-root constructors.
- An unattributed revocation reaches the operator through a named channel.
  **Met:** the `tracing` target
  `octo_ident_storage::unattributed_revocation`.
- The trigger is specified and matches the implementation. **Met:** once per row
  at first sight, per process.
- The report channel is bounded in total, and a test shows it cannot grow without
  limit. **Met:** `the_report_channel_is_bounded_in_total`, and the unit gate
  `the_channel_stops_reporting_at_the_cap_and_counts_the_rest`.
- AC11 is checked. **Not yet, and the reason is now cost rather than
  coverage.** Every path a composed node holds a row by notifies, so the report
  fires; but RFC-0957-A2's AC11 names the report's **bounded cost** as part of
  the criterion, and the classification pass is `O(rows)` per apply while D6 is
  open. A criterion is checked when the mechanism is complete, and a cost that
  is unbounded is not complete.

## The gates that landed

Each was mutation-checked and observed to fail without the code it pins.

| Gate                                                               | What it pins                                            |
| ------------------------------------------------------------------ | ------------------------------------------------------- |
| `an_unattributed_row_is_reported_once_by_the_sweep`                | the trigger is once per row, not per sweep              |
| `an_attributed_row_is_not_reported`                                | the channel carries unattributed rows only              |
| `the_report_channel_is_bounded_in_total`                           | the cap, and that the overflow is **counted**           |
| `a_row_that_cannot_be_read_is_reported_rather_than_skipped`        | a sweep that skips rows cannot claim coverage           |
| `a_revoked_capability_is_distinguishable_from_an_absent_one`       | R19's serve half                                        |
| `a_revoke_that_reuses_an_unattributed_row_reports_it`              | the F2.1 reuse path is reported                         |
| `a_composed_node_reports_an_unattributed_revocation_it_holds`      | the root sweeps rows the substrate applied              |
| `an_unsynced_node_reports_an_unattributed_revocation_it_holds`     | R19 does not depend on replicating                      |
| `a_row_that_arrives_while_the_node_runs_is_reported`               | the mid-process gap is closed end to end                |
| `a_sweep_handle_shares_the_registrys_channel`                      | the handle is the same channel, not a second reading    |
| `an_applied_rows_observer_is_notified_only_when_rows_were_applied` | an apply that changed nothing notifies nothing          |
| `an_observer_that_fails_surfaces_on_the_apply`                     | a failed observation is loud, and the rows stay applied |

## References

- RFC-0957-A2 §3.5 (R19, R20), §4 (D2, D6, D8), §5 (AC11), §10 Condition 2a
- The sibling mission
  `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
  owns the growth bound this mission's report bound must be consistent with
