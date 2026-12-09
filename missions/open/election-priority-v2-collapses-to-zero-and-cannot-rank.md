---
name: election-priority-v2-collapses-to-zero-and-cannot-rank
description: "election_priority_v2, the canonical election priority adapter per RFC-0968 §10, returns 0 for every realistic candidate and 1 only for a candidate staking at least MAX_ELECTION_STAKE with a perfect score. Measured: a candidate at the DAO stake threshold of 1000 with score 1.0 gets priority 0, and 1000 honest candidates spanning stakes 1000 to 37963 produce exactly one distinct priority value. The integer division by MAX_ELECTION_STAKE × SCALE_Q (1e15) truncates every realistic numerator to zero, so the function cannot rank candidates at all. Its own test documents the zero and passes. The test named differential_byte_identical_to_legacy... does not compare any ordering, and the module claims it proves byte-identical ordering."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0968
    - RFC-0855p-b
---

# Mission `election-priority-v2-collapses-to-zero-and-cannot-rank` v1.0

## Status

Open, with the collapse resolved. Found while surveying what reputation
machinery already exists before building per-scope elections on the coordinator
substrate — S2 depends on this adapter being a usable priority.

**Resolved.** The divisor is removed and `priority = stake_saturated × eff_q`.
The plutocratic bound amendment 13 intends is carried by the saturation rather
than by the division, so any stake at or above `MAX_ELECTION_STAKE` still
yields the same priority at a given effective score. Two vectors now pin the
resolution: distinct stakes below the cap rank distinctly, and a thousand
candidates produce a thousand distinct priorities. The mis-named differential
test is renamed to say what it tests, and the module doc no longer claims a
byte-identical ordering proof that does not exist.

**Still open.** Cross-replica determinism. The priority still reaches its
fixed-point form through `f64` — `Dfp::to_f64()`, a float multiply and divide,
then `as u128`. IEEE-754 double arithmetic is correctly rounded and Rust does
not contract to FMA or use x87 extended precision on this tree's targets, so
the result is deterministic in practice; but a consensus input is entitled to
more than "in practice", and `Dfp` exposes no integer conversion that would let
the path avoid `f64` entirely. Closing it needs a `Dfp` integer conversion in
`determin`, which is a Layer A frozen crate.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-reputation/src/election.rs` at `8bd26ef43`.
The title's defect is fixed; the Status above already says so, and this note
records the proof so a reader does not have to take it on trust.

**Claims that no longer hold.**

- "The integer division by `MAX_ELECTION_STAKE × SCALE_Q` (1e15) truncates every
  realistic numerator to zero." The divisor is gone:
  `crates/octo-reputation/src/election.rs:174-183` computes
  `const SCALE_Q: u128 = 1_000_000_000`, `stake_saturated = stake.min(MAX_ELECTION_STAKE)`,
  `eff_q = (effective_score * SCALE_Q as f64) as u128` and
  `priority = stake_saturated.saturating_mul(eff_q)`.
- "a candidate at the DAO stake threshold of 1000 with score 1.0 gets priority 0"
  and "1000 honest candidates … produce exactly one distinct priority value."
  Two vectors pin the opposite: `distinct_stakes_below_the_cap_rank_distinctly`
  (`:353`) and `a_thousand_candidates_do_not_collapse_to_one_priority` (`:377`),
  plus `priority_saturates_above_max_election_stake` (`:399`).
- "The test named `differential_byte_identical_to_legacy...` does not compare any
  ordering." It is renamed, and the comment at `:436-441` states that no
  differential ordering proof against the legacy formula exists.
- "the module claims it proves byte-identical ordering." The module doc at
  `:23` records that an earlier revision claimed it and no longer does.

**What genuinely remains open — as the Status says.** Cross-replica determinism.
The value still reaches fixed-point through `f64` (`Dfp::to_f64()`, a float
multiply, then `as u128`), documented at
`crates/octo-reputation/src/election.rs:129-137`. Closing it needs a `Dfp`
integer conversion in `determin`, a frozen Layer A crate.

**Not verified.** I did not run the tests, so the two vectors are verified by
reading their assertions, not by execution.

## The finding

`election_priority_v2` in `crates/octo-reputation/src/election.rs` is described
by its own module docs as "the canonical priority adapter for the marketplace
read-side", superseding the legacy `stake / (1 + count)` formula. Its result is
`ElectionPriority::Eligible { priority: u128 }`.

The priority it returns is **zero for every realistic candidate**.

The formula is:

```text
priority = (stake_saturated × eff_q) / (MAX_ELECTION_STAKE × SCALE_Q)
```

with `MAX_ELECTION_STAKE = 1_000_000` and `SCALE_Q = 1_000_000_000`, so the
denominator is `1e15`. The numerator for a candidate at the DAO candidacy
threshold (`DAO_STAKE_THRESHOLD = 1_000`) with a **perfect** score and full
sample confidence is `1_000 × 1e9 = 1e12`. In integer division, `1e12 / 1e15`
is `0`.

Measured, by running the function across realistic inputs:

| stake     | score | samples | priority |
| --------- | ----- | ------- | -------- |
| 1,000     | 0.1   | 1000    | 0        |
| 1,000     | 1.0   | 1000    | 0        |
| 10,000    | 1.0   | 1000    | 0        |
| 100,000   | 1.0   | 1000    | 0        |
| 999,999   | 1.0   | 1000    | 0        |
| 1,000,000 | 1.0   | 1000    | 1        |
| 1,000,000 | 0.5   | 1000    | 0        |

Across 1000 honest candidates with stakes spanning 1,000 to 37,963 and score
0.5, the function produced **one distinct priority value**: `{0}`.

So the priority is effectively a two-valued function — "did this candidate stake
at least `MAX_ELECTION_STAKE` **and** hold a perfect score" — and it cannot
order two ordinary candidates against each other. Any caller that sorts by
priority gets an unordered set, and the tie is then resolved by whatever the
caller happens to do next, which is not a property the adapter controls.

### The tests pass while documenting the zero

`high_confidence_score_above_floor_eligible` asserts a candidate is `Eligible`
and says so in its own comment:

> Result = 5e14 / 1e15 = 0 in integer division (the formula normalizes priority
> into the [0, MAX_ELECTION_STAKE) range). The eligibility floor check at
> MIN_ELECTION_SCORE (= 0.05) is satisfied, so the candidate is `Eligible` even
> when the integer priority is 0.

The test is correct about what the code does. That is the problem: a test named
for eligibility is passing on a function whose ranking output is constant.

### The differential test does not test what its name says

The module documentation claims:

> A 1000-candidate differential test against the legacy formula proves
> byte-identical ordering for honest + slash-farmed sets.

The test is `differential_byte_identical_to_legacy_stake_divided_by_one_plus_count`.
Its body builds 1000 candidates and calls `apply_per_controller_cap`, then
asserts `accepted == 1`, `refused_due_to_cap == 999` and `filtered.len() == 1`.
It never calls `election_priority_v2`, never computes the legacy formula, and
never compares an ordering. It tests the per-controller cap, which is a
different function. The name claims a proof of byte-identical ordering that the
body does not attempt.

### The determinism claim is made on f64 arithmetic

The module states the priority is "fixed-point at 9 fractional digits,
deterministic across replicas" and that "all three priority impls produce
byte-identical ordering on identical inputs". The implementation reaches that
fixed-point value through `f64`:

```rust
let score_clamped = candidate.score_ewma.to_f64().clamp(-1.0, 1.0);
let confidence = (candidate.samples as f64) / (MIN_CONFIDENCE_SAMPLES as f64);
let effective_score = score_clamped * confidence_capped;
let eff_q = (effective_score * SCALE_Q as f64) as u128;
```

The input is a `Dfp` — the tree's deterministic fixed-point type, chosen
precisely so that election arithmetic does not depend on float behaviour — and
the function converts it to `f64`, multiplies and divides in floating point, and
casts back. Float arithmetic is not guaranteed identical across targets or
compilers, so the "byte-identical across replicas" claim is not established by
this code path even setting the truncation aside. The tree's standing rule is
that floats do not belong in state-machine guards, and an election priority is
a guard input.

## Why it matters

This adapter is the substrate's existing answer to "how does reputation weight
an election", and S2's per-scope elections need exactly that. Building on it
would inherit a function that cannot rank, so every election would be decided by
whatever tie-break the caller improvised — which is not consensus-safe and not
what any RFC describes.

It also matters that the failure is invisible. The function returns
`Eligible { priority: 0 }`, which type-checks, which is `Ok`, and which no
existing test objects to. A caller that sorts by priority and takes the first
element gets a deterministic-looking answer that depends on its input order.

## Scope

1. Decide what `election_priority_v2` is for. If it is a **ranking**, the
   normalization must preserve resolution — for example by returning the
   numerator-scale fixed-point value and letting the caller compare, rather than
   dividing down to a value that truncates to zero. If it is an **eligibility
   gate**, it should stop returning a `priority` field that callers will sort
   by.
2. Fix or remove the denominator. A divisor of `1e15` against numerators of
   `1e12` is a scale error, not a design choice: the comment's stated intent —
   "normalizes priority into the [0, MAX_ELECTION_STAKE) range" — describes a
   target the arithmetic does not reach for any stake below the saturation cap.
3. Decide whether the fixed-point path must avoid `f64` entirely, given the
   cross-replica determinism claim. `Dfp` is the tree's answer to this and it is
   the input type already.
4. Rename or rewrite
   `differential_byte_identical_to_legacy_stake_divided_by_one_plus_count` so
   that it either compares orderings against the legacy formula or stops
   claiming to.
5. Add a vector that pins the **resolution** of the priority: two candidates
   with different stakes below the cap must produce different priorities, or the
   function must not present itself as a ranking.

## Acceptance criteria

- Two candidates with different stakes below `MAX_ELECTION_STAKE` and equal
  scores produce different priorities, or `election_priority_v2` no longer
  returns a rankable priority.
- A candidate at `DAO_STAKE_THRESHOLD` with a perfect score and full confidence
  does not rank identically to one with a tenth of that stake.
- The determinism claim is either backed by arithmetic that does not depend on
  `f64` behaviour, or the claim is withdrawn.
- No test name claims a property its body does not test.
- A test pins the resolution of the priority, not only eligibility.

## Why this is filed rather than attempted

Item 1 is a specification question about what RFC-0968 §10 intends this
adapter to be, and the two answers lead to different APIs — one returns a
comparable ranking, the other returns a gate with no priority at all. Item 3 is
a cross-replica determinism question that touches the `Dfp` contract. Both
belong in RFC-0968, and the coordinator substrate should not build per-scope
elections on a priority function whose intended semantics are undecided.
