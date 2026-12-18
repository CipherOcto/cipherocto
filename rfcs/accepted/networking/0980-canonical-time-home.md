# RFC-0980 (Networking): Canonical Time Home

## Status

Accepted (v0.12, 2026-12-18)

## Authors

- @mmacedoeu

## Maintainers

- @mmacedoeu

## Summary

Defines `octo-time` as the single canonical home for the tree's wall-clock,
epoch, finality and calendar vocabulary, states the four placement criteria the
split was made on, specifies the `WallClock` contract including why it carries
a refusing form, and records the three rules `scripts/lint-parallel-clock.py`
enforces.

## Dependencies

**Requires:** None. `octo-time` is substrate: it depends on nothing above it,
which is one of the placement criteria this RFC states.

**Optional:** None.

## Design Goals

| Goal                                    | Target                                                     | Metric                                                                                               |
| --------------------------------------- | ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| G1 One answer                           | A reader asking "what is a clock here" finds one crate     | The tree declares zero wall-clock traits outside `octo-time`                                         |
| G2 Refusal in the contract              | An unusable clock is distinguishable from zero             | `WallClock::try_unix_millis` returns `None` when the host clock is pre-epoch; `unix_nanos` saturates |
| G3 Gate checkable against this document | Every `scripts/lint-parallel-clock.py` rule is stated here | 3 of 3 gate rules stated; the gate baseline is empty                                                 |
| G4 Policy stays with its owner          | No policy constant is declared in `octo-time`              | 0 policy constants in `crates/octo-time`                                                             |

## Motivation

Clock, epoch and finality were spread across three crates: the clock registry
lived in `octo-coordinator-types`, the epoch sources in `octo-network`, and the
finality vocabulary in `octo-reputation`. Each is a legitimate owner of
something else, and none of them is the owner of time. A consumer asking "what
is an epoch reading" had to know which crate it happened to live in that year.

The tree additionally carried three hand-rolled wall-clock traits — in
`octo-cap-macaroon`, `octo-protocol` and `octo-governance` — plus a re-export
path through `quota-router-storage`, and 38 named helpers that each read the
operating system clock themselves. The three traits shared the same single-method wall-clock
shape (their names and units differed) and each drifted independently. The second one is always the one
that drifts.

All of that is now replaced by `octo_time::wall`, and more than thirty crates
depend on `octo-time`. The design is real but was **unowned**: the placement
criteria lived in the crate's own doc comment, the `WallClock` contract in the
same place, and the enforced rules in a linter's docstring and comments. Eight
RFCs were
individually amended to name `octo_time::wall`, which is the signature of a
concept with no owning document — each amendment had to re-point its own
reader, because there was nothing to point at.

A linter that enforces rules no specification states is the same shape as a
gate that cannot fail: the rule exists, but a reader cannot check a change
against an authority. This RFC is that authority.

## Roles and Authorities

This RFC defines substrate vocabulary, not an actor with state; the roles below
are authorities over the vocabulary and its policy values.

### Role/Authority Coverage Table

| Role                | Identifier                        | Authority Scope                                                                    | Lifecycle                                                         | Source/Ref                      |
| ------------------- | --------------------------------- | ---------------------------------------------------------------------------------- | ----------------------------------------------------------------- | ------------------------------- |
| Canonical time home | `octo-time`                       | read/write the clock, epoch, finality and calendar **vocabulary**; holds no policy | stateless crate (pure types and traits; no persistent role state) | `crates/octo-time`              |
| Owning RFC          | RFC number of the policy document | write the **policy values** expressed in that vocabulary                           | RFC lifecycle                                                     | `docs/BLUEPRINT.md` RFC Process |
| Consuming crate     | crate name                        | read the vocabulary; convert at its own boundary where its wire shape differs      | stateless caller of the contract                                  | `crates/*/Cargo.toml`           |

### Decision Ownership

| Decision                                        | Owner                          |
| ----------------------------------------------- | ------------------------------ |
| The shape of a wall-clock observation           | `octo-time`                    |
| The shape of an epoch reading and its numbering | `octo-time`                    |
| The shape of a finalized-head observation       | `octo-time`                    |
| The minimum finality depth                      | The RFC that mandates it       |
| The minimum epoch length                        | The RFC that mandates it       |
| Whether a zero timestamp counts as fresh        | The consuming crate's own gate |

The last row is the one that produced the refusing form. It is a consumer's
policy, but the _ability to refuse_ is substrate, and that is why it lives here.

**Out-of-scope roles.** This RFC grants no authority to a human or automated
actor: `octo-time` holds vocabulary only, and policy values remain with the RFCs
that own them. No role holds a write or admin power over another crate's
decisions.

## Specification

### The four placement criteria

These are the criteria the split was made on, stated so the next move is
decidable:

1. **One home per concept.** When two crates could own a concept, the lower one
   owns it. A clock that both the coordinator substrate and the network layer
   need belongs below both.

2. **Types, rules and vocabularies move down; policy values stay put.** What
   moves is the _shape_ a value is expressed in — the depth type, the
   finalized-head observation, the epoch numbering rule. A specific constant
   stays with the RFC that mandates it.

3. **The canonical home may not depend on anything above it.** This is what
   forces a scope-keyed clock's identifier into a crate below it: a clock keyed
   by scope cannot depend on a coordinator crate that needs the clock.

4. **No parallel abstractions.** A crate that hand-rolled its own clock
   consumes this one.

### Wall-clock observation

`WallClock` is the trait. It carries three methods, and the second exists for a
security reason rather than for convenience.

```rust
pub trait WallClock: Send + Sync {
    fn unix_millis(&self) -> u64;
    fn try_unix_millis(&self) -> Option<u64>;
    fn unix_nanos(&self) -> u64;
}
```

`unix_millis` is fail-soft: a host clock set before the Unix epoch yields `0`
rather than aborting the process. That is **not a refusal path for time
caveats**: a consumer that compares `unix_millis()` against a `Before` or
`NotAfter` deadline admits the caveat at zero, because zero is earlier than
every deadline; the tree's `BeforeEvaluator` and the `NotAfter` form of
`TimeBounds::admit` admit at zero, while `NotBefore` and `Range` refuse a zero
reading when their lower bound is positive. A consumer that evaluates time
caveats MUST reject a zero reading
itself, or require the refusing form, before treating the value as a valid
instant.

`try_unix_millis` is the **refusing** form, and it exists because a consumer
must distinguish "the clock says 1970" from "the clock cannot answer".
`octo-reputation`'s freshness gate treats a zero timestamp as fresh for any
snapshot, and a time caveat that compares zero against a deadline admits it,
so under a frozen or pre-epoch clock either gate is a security bypass.
Smoothing that case to zero would silently re-open it. The refusal therefore
belongs in the canonical home, not re-derived by each consumer that needs it.

`unix_nanos` answers the same question at a finer unit, for the two named
helpers that read sub-millisecond time: `octo-adapter-whatsapp`'s `now_wall_ns`
and `octo-matrix-onboard`'s `format_rfc3339_now`. It **saturates** rather than
wrapping: a wrapped nanosecond value would read as a small number, which is a
timestamp before the epoch, which is the same class of defect as the zero
above.

A clock that always knows the time — a pinned or manually driven one — always
answers `Some` from `try_unix_millis`. Only a clock that cannot answer reports
`None`.

### Epoch and finality vocabulary

`octo-time` holds the **vocabulary** a consumer needs to say what it observed
and how deep it is. It holds no finality gadget: accountable finality requires
slashable stake and a validator set, this crate has neither, and finality is
incompatible with dynamic availability anyway.

### Calendar arithmetic

`octo_time::calendar` owns one rule: converting a count of days since
1970-01-01 to a proleptic Gregorian `(year, month, day)`.

It owns that rule and **not** the formatting around it. Whether a zero epoch
renders as `<unknown>`, whether the parameter is `u64` or `i64`, and how many
fractional digits are emitted are each crate's presentation policy, and
criterion 2 keeps policy with its owner.

This boundary is the reason the consolidation was safe. The two crates that
carried a byte-equivalent copy of this rule also made **different** formatting
choices on purpose — one takes `u64` and renders zero as `<unknown>`, the other
takes `i64` and renders both zero and negatives as `<unknown>`. Centralising the
arithmetic left both behaviours untouched; reconciling the formatting would
have changed behaviour neither caller asked to change.

### What is deliberately not gated

`scripts/lint-parallel-clock.py` reports three things:

Before the three rules run, comments and literal contents are stripped from
each file while keeping line count: line comments and nested block comments
are removed, raw string literals (`r"..."`, `r#"..."#` and the `br`/`cr` forms)
and ordinary string literals are blanked including multi-line bodies, and the
contents of char literals are replaced by spaces while the quote characters of
ordinary strings and char literals stay, so a brace, parenthesis or semicolon
inside a comment or literal is not counted as code and a lifetime such as
`'a` stays intact.

1. a trait (including an `unsafe trait`) outside `octo-time` that declares a
   parameterless method (including `async`, `const` and `unsafe` methods, an
   optional same-line attribute and an optional balanced generic parameter
   list whose angles may nest and contain `->` bounds or const-generic brace
   expressions) taking a receiver of the form `self`, `mut self`, `&self`,
   `&mut self`, `&'a self` or `&'a mut self` (with an optional trailing
   comma) whose name matches the time-query list (`now`, `now_unix`,
   `now_unix_ms`, `now_unix_secs`, `unix_millis`, `unix_secs`, `unix_ms`,
   `try_unix_millis`, `unix_nanos` or `current_unix*`) and whose return type
   is `u64`, `i64`, `u32`, `i32` or `Option<u64>` (spaces and a generic
   parameter list are permitted). The method header is joined across lines
   through its first top-level `{` or `;` and may start on the line that opens
   the trait body, whether that is the declaration line or a later line
   (including a later line that holds both the method header and the closing
   brace); every method header on such a line is matched, not only the first,
   and the trait body is tracked by brace depth from its declaration, so a `}`
   that closes a default method body does not end the trait; a one-line
   `trait T { fn now(&self) -> u64; }` is not detected and does not leave the
   trait open for later lines;
2. a re-export of a canonical clock type from another crate by a `pub use`
   statement — with any visibility restriction such as `pub(crate) use`,
   whether `pub` and `use` are on one line or split across two, joined across
   lines through its top-level `;` — whose path does not name `octo_time`; a
   direct `pub use octo_time::wall::WallClock;` is not a finding;
3. a free function or impl method (including `async`, `const`, `unsafe` and
   `extern` functions whether or not an ABI string is written, an optional
   visibility qualifier such as `pub` or `pub(crate)`, an optional same-line
   attribute and an optional balanced generic parameter list whose angles may
   nest and contain `->` bounds or const-generic brace expressions) whose name
   matches the time-query helper list (`now`, `now_*`, `*_now`, `*unix_now*`,
   `current_unix*`, `unix_millis`, `epoch_millis`, `now_ms`, `unix_secs_now`
   or `format_rfc3339_now`) and whose following lines — stopping at a `}` at
   the declaration's indentation or after 39 lines — contain
   `SystemTime::now()`. The declaration head is scanned across lines to its
   first top-level `{` or `;` and the balanced generic parameter list is
   removed from the joined head, so a wrapped generic list or receiver is
   still matched; the declaration head is not searched, while text after the
   opening brace on that line is body and is searched unless the body is a
   one-line body. A body-less declaration (for example a trait method ending
   in `;`) has no following body to scan, and a head that reaches neither
   before the end of the file is treated as body-less. A body that opens and
   closes on its opening line (a top-level `{` whose matching `}` is on the
   same line) does not spill into the next function, so a one-line helper is
   not detected.

The gate scans Rust files under `crates/` outside `crates/octo-time` and skips
files whose path contains a `tests` component; Rule 3 also skips lines inside
`#[cfg(test)] mod` blocks (whether the attribute is on its own line or on the
`mod` line, and whether the opening brace is on the `mod` line or a later
line), while Rules 1 and 2 still scan them. It deliberately
does not report a bare `SystemTime::now()` call. The tree has hundreds, and
they are not one population: some measure an elapsed duration, some seed an
RNG, some are inline reads in an adapter or a rate limiter. A gate over all of
them would either over-report or need an exemption list longer than the rule.
A **time-answering name** is what makes a helper a finding — an inline read has
no name to answer to, and a helper named for another purpose is not matched by
the guard.

A helper that **delegates** to the canonical clock is not a finding: it reads
the operating system in exactly one place, which is the whole point.

### Lifecycle Requirements

No stateful actors in this RFC. The RFC defines vocabulary, traits and pure
functions; no actor has a lifecycle to track.

### Determinism Requirements

`octo_time::calendar` and the epoch and finality numbering and comparison
rules are pure and deterministic over their inputs. `SystemClock` reads the host
clock and is non-deterministic across nodes; the contract makes no consensus
claim, and wall time is never a finality source. No consensus or proof
operation depends on `SystemClock`.

### RFC-0008 Execution Class Mapping

| Operation                            | Class | Rationale                                                         |
| ------------------------------------ | ----- | ----------------------------------------------------------------- |
| Wall-clock observation (`WallClock`) | C     | Local host read; not consensus or proof material                  |
| Calendar day-count conversion        | C     | Pure local arithmetic                                             |
| Epoch and finality vocabulary        | C     | Types and pure comparisons; policy values are owned by other RFCs |

### Error Handling

`unix_millis` returns `0` when the host clock is before the Unix epoch and
never aborts. `try_unix_millis` returns `None` when the clock cannot answer; a
clock that always knows the time always returns `Some`. `unix_nanos` saturates
at `u64::MAX` rather than wrapping. Consumers that cannot treat `0` as a valid
instant MUST reject it or call `try_unix_millis` before comparing.

## Performance Targets

| Metric              | Target                    | Notes                     |
| ------------------- | ------------------------- | ------------------------- |
| Wall-clock read     | O(1), one host clock call | No allocation             |
| Calendar conversion | O(1) pure arithmetic      | No lookup tables          |
| Consensus overhead  | none                      | Wall time is never agreed |

## Implicit Assumptions Audit

| Assumption                                            | Where Relied Upon                                                                 | Blast Radius if False                                                                            | Mitigation / Status                                                                                                                                                                |
| ----------------------------------------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A host clock can be before the Unix epoch             | `WallClock::unix_millis`, `SystemClock`, every time gate                          | A zero timestamp passes a comparison; a freshness gate or `Before`/`NotAfter` caveat is bypassed | **ACCEPTED RISK** — handled by `try_unix_millis` and the consumer zero rejection; closure deadline: 2027-03-31, by which every time gate must reject zero or use the refusing form |
| Consumers can distinguish an unusable clock from zero | `WallClock` contract; `octo-reputation` freshness gate                            | A frozen clock passes a freshness gate                                                           | **CONFIRMED** — `try_unix_millis` returns `None` when the clock cannot answer                                                                                                      |
| Two named helpers need sub-millisecond time           | `octo-adapter-whatsapp` `now_wall_ns`, `octo-matrix-onboard` `format_rfc3339_now` | A millisecond-only clock forces a parallel OS read                                               | **CONFIRMED** — `unix_nanos` exists and saturates                                                                                                                                  |
| A wall clock is not a finality source                 | Security Considerations; epoch and finality vocabulary                            | Wall time is substituted for agreed state                                                        | **CONFIRMED** — wall time is local and never agreed                                                                                                                                |
| Policy values stay with their owning RFC              | Criterion 2; `epoch.rs` and `finality.rs`                                         | Policy constants drift into substrate                                                            | **CONFIRMED** — no policy constant is declared in `octo-time`                                                                                                                      |

## Security Considerations

The load-bearing security property is the one that produced `try_unix_millis`:
**a consumer whose gate treats a zero timestamp as fresh cannot be given a
fail-soft clock and no way to refuse.** If the canonical clock only offered
`unix_millis`, such a consumer would have to either accept a bypass or
re-implement the refusal locally — which is exactly the parallel-abstraction
defect this RFC exists to prevent.

The same is true of a time caveat whose comparison admits zero: fail-soft
`unix_millis` does not refuse at zero, so the consumer must reject zero or use
`try_unix_millis` before comparing.

`unix_nanos` saturating rather than wrapping closes the same hole at a
different unit.

## Adversary Analysis

### Decision Table

| Decision                   | Who benefits from breaking it                                          | Cost to them       | Gain if successful                                                 | Defense                                                                                                   | Cost to legitimate operation                           | False-positive rate        | Residual risk                                                                                                                          |
| -------------------------- | ---------------------------------------------------------------------- | ------------------ | ------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ | -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| Fail-soft `unix_millis`    | An attacker who controls the host clock or relies on a zero comparison | Needs host control | A `Before` or `NotAfter` caveat or a freshness gate admits at zero | No process abort; the value is zero, and the refusing form plus consumer zero rejection is the mitigation | One branch or `try_unix_millis` call at the comparison | n/a — no automatic finding | Open for a consumer that compares zero without rejecting it                                                                            |
| Refusing `try_unix_millis` | An attacker who can freeze or rewind a host clock                      | Needs host control | Defeats a freshness gate treating zero as fresh                    | The consumer distinguishes unusable from zero and refuses                                                 | A `match` on `Option<u64>` per gate                    | n/a — contract method      | The consumer must actually use the refusing form; two tree helpers do (`octo-reputation` migrations and `octo-matrix-onboard` logging) |
| Saturating `unix_nanos`    | Same                                                                   | Needs host control | A wrapped value reads as a pre-epoch timestamp                     | Saturation, not wrap                                                                                      | None; the method returns a `u64` as before             | n/a — arithmetic contract  | Low                                                                                                                                    |

### Severity Classification

The zero-timestamp bypass is **CRITICAL** in the consumer where it applies,
because it defeats a freshness control or a time caveat. The fail-soft form
alone does not mitigate it: the refusal at the substrate is `try_unix_millis`,
and whether a given consumer is safe depends on whether it rejects zero or
uses the refusing form.

## Compatibility

The tree is pre-production, so the clock move was a clean break: the three
hand-rolled traits and the re-export path were deleted in the same change, with
no compatibility window and no re-export shim. Consumers convert at their own
boundary where their wire shape differs — a seconds-shaped wire field stays
seconds.

## Alternatives Considered

**Leave the clock in `octo-coordinator-types`.** Rejected: `octo-coordinator-types` is shared Layer B substrate that `octo-network` depends on, not a layer above it; the clock, epoch and finality vocabulary is substrate both layers need, and keeping it in a crate lifted from one caller would tie it to that caller's surface. It belongs in a lower crate that depends on nothing above it (criteria 1 and 3).

**Keep the traits and deprecate two of them.** Rejected: a deprecation window
is a deployment answer to a question this tree does not have, and three
single-method wall-clock traits that each drift is the defect, not the
starting point.

**Gate every `SystemTime::now()` call.** Rejected on measurement: the calls are
not one population, and a rule covering all of them would need an exemption
list longer than the rule.

## Test Vectors

Canonical cases live in the `crates/octo-time/src/*.rs` unit tests:

- `calendar.rs`: `epoch_is_1970_01_01`, `day_before_epoch_is_1969_12_31`, `leap_day_is_a_real_day`.
- `wall.rs`: `fixed_clock_returns_pinned_value`, `a_clock_that_always_knows_the_time_always_answers_some`, `nanos_are_millis_scaled_and_saturating`.
- `epoch.rs`: `the_reserved_epoch_is_zero_and_the_first_epoch_is_one`, `an_absent_agreed_time_is_refused_not_zero`, `neither_source_ever_reports_epoch_zero`.
- `finality.rs`: `an_anchor_buried_exactly_at_the_depth_is_final`, `a_zero_depth_is_always_reached`.
- `scripts/lint-parallel-clock.py`: the gate reports a trait, a re-export path and a named helper, skips a bare `SystemTime::now()` call, and the tree run exits clean with an empty baseline.

## Implementation Phases

### Phase 1: Vocabulary and contract

- [x] `WallClock` trait with fail-soft, refusing and saturating forms
- [x] Epoch and finality vocabulary moved below their consumers
- [x] Calendar day-count rule added

### Phase 2: Consolidation and gate

- [x] Three hand-rolled traits, the re-export path and 38 named helpers folded onto `octo-time`
- [x] `scripts/lint-parallel-clock.py` with an empty baseline

## Key Files to Modify

| File                               | Change                                             |
| ---------------------------------- | -------------------------------------------------- |
| `crates/octo-time/src/wall.rs`     | the `WallClock` contract                           |
| `crates/octo-time/src/lib.rs`      | the placement criteria                             |
| `crates/octo-time/src/calendar.rs` | the day-count to year/month/day rule               |
| `crates/octo-time/src/clock.rs`    | the epoch clock registry and reading validation    |
| `crates/octo-time/src/epoch.rs`    | the epoch sources and numbering rule               |
| `crates/octo-time/src/finality.rs` | the finalized-head vocabulary and depth comparison |
| `scripts/lint-parallel-clock.py`   | the three enforced rules                           |

## Future Work

None. Both items this RFC registered are closed in this revision:

- **F1 — `octo-adapter-whatsapp` named a wall-clock read `now_mono_ns` — closed.**
  The helper and the `EventEnvelope`/`InboundEvent` field `ts_mono_ns` are
  renamed to `now_wall_ns` and `ts_wall_ns` across `octo-adapter-whatsapp` and
  `octo-whatsapp`, including the serialized field name and the SQL columns. The
  persister and the query subsystem fallbacks now read the canonical wall clock
  (`SystemClock::unix_nanos`) instead of a monotonic counter or a process-local
  counter, so no name in either crate claims monotonicity for a wall-clock
  value. Consumers sort by `ts_unix_ms` and need an epoch timestamp, not
  monotonicity.
- **F2 — the status/version-history sync gate could not read bold Status lines
  — closed.** `scripts/lint_status_vh_sync.sh` accepts a bold `**Status:**` line
  only when it is unambiguous: no `RFC-NNNN` reference on the line and exactly
  one version token on the line, otherwise the document stays
  `NO_STATUS_VERSION` rather than being guessed. The rule is mutation-checked by
  `status_vh/bold-status-unambiguous`; RFC-0862p-a's multi-document line is
  declined and RFC-0206-v34's Version History is recorded as knowingly
  non-monotonic in `scripts/lint-version-history-order-baseline.txt` and in the
  document.

## Rationale

The criteria are stated before the contract because the contract is a
consequence of them. Criterion 2 is what keeps a minimum-finality constant and
an epoch-length floor out of this crate; criterion 3 is what forced the scope
identifier into a crate below this one; criterion 4 is what the gate enforces.

The refusing form is specified rather than left to consumers because the defect
it prevents — a freshness gate defeated by a zero timestamp — was found in a
consumer and is not visible from inside that consumer alone.

## Round-1 Findings and Disposition

The first independent lens on the standalone draft returned **FAIL**:
CRITICAL=0, HIGH=1, MEDIUM=3, LOW=4 (4 Substantive). Every finding is
dispositioned here.

| Finding                                                                                                                      | Severity | Disposition                                                                                                                                                                           |
| ---------------------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Fail-soft `unix_millis` was said to make a caveat evaluator refuse, but `BeforeEvaluator` and `TimeBounds::admit` admit zero | HIGH     | **Fixed** — the contract states fail-soft zero is fail-open for `Before`/`NotAfter` and requires consumer zero rejection or the refusing form                                         |
| Alternatives Considered said `octo-coordinator-types` is above the network layer, inverted from its Layer B dependency       | MEDIUM   | **Fixed** — the entry states the shared Layer B substrate and criteria 1 and 3                                                                                                        |
| "One helper" / "one consumer" for sub-millisecond time ignored the two current `unix_nanos` callers                          | MEDIUM   | **Fixed** — both named helpers are named and Implicit Assumptions row 3 is corrected                                                                                                  |
| The linter's Rule 2 and its test/canonical-crate exemptions were overstated/omitted                                          | MEDIUM   | **Fixed** — Rule 2's canonical-source exemption and the `octo-time`, `tests` and `#[cfg(test)]` exclusions are stated                                                                 |
| Functional template sections and measurable Design Goals were missing                                                        | LOW      | **Fixed** — Design Goals table, Lifecycle, Determinism, Execution Class Mapping, Error Handling, Performance Targets, Test Vectors, Implementation Phases and Related Use Cases added |
| Role/Authority table lacked stable identifiers, scopes, lifecycles and source refs                                           | LOW      | **Fixed** — converted to the five-column Role/Authority Coverage Table                                                                                                                |
| Key Files omitted `clock.rs`, `epoch.rs`, `finality.rs`; Related RFCs omitted RFC-0858 and RFC-0955-R1                       | LOW      | **Fixed** — files and policy-owning RFCs added, Related RFCs use the title form                                                                                                       |
| "Each of the three traits was identical" was literally inaccurate (names and units differed)                                 | LOW      | **Fixed** — says they shared the same single-method wall-clock shape                                                                                                                  |

## Round-2 Findings and Disposition

The second independent lens on v0.3 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=3, LOW=7 (3 Substantive). Every finding is dispositioned here.

| Finding                                                                                                          | Severity | Disposition                                                                                                |
| ---------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------- |
| The linter description gave intent for Rules 1 and 3, omitting the name-list and return-type guards              | MEDIUM   | **Fixed** — Rules 1 and 3 state their name lists, integer return type and `SystemTime::now()` body guard   |
| The Adversary table said the tree has one consumer of the refusing form, but two helpers call `try_unix_millis`  | MEDIUM   | **Fixed** — both `octo-reputation` migrations and `octo-matrix-onboard` logging are named                  |
| `TimeBounds::admit` was said to admit at zero without the variant qualifier                                      | MEDIUM   | **Fixed** — admits at zero for `NotAfter`; `NotBefore` and `Range` refuse zero with a positive lower bound |
| Dependencies lacked the template's Requires/Optional form                                                        | LOW      | **Fixed** — both headings are present                                                                      |
| Key Files was a bullet list instead of the template's File/Change table                                          | LOW      | **Fixed** — converted to the table                                                                         |
| Roles did not state the out-of-scope roles required by the template                                              | LOW      | **Fixed** — an out-of-scope roles paragraph is added                                                       |
| The ACCEPTED RISK closure deadline was a condition, not a date                                                   | LOW      | **Fixed** — closure deadline 2027-03-31                                                                    |
| Motivation said the linter rules were only in a docstring, while Rule 3 is documented in comments                | LOW      | **Fixed** — says docstring and comments                                                                    |
| Test Vectors wording read as though the clean run reports findings                                               | LOW      | **Fixed** — separates the rule capability from the clean tree run                                          |
| Drift outside the RFC: `wall.rs` says one `unix_nanos` helper and the linter docstring says it reports two rules | LOW      | **Recorded** — extended the record's out-of-scope Drift entries                                            |

## Round-3 Findings and Disposition

The third independent lens on v0.4 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=3, LOW=1 (3 Substantive). Every finding is dispositioned here.

| Finding                                                                                                               | Severity | Disposition                                                                                                                                                |
| --------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rule 1 stated `Option<u64>` as a matched return type, but the regex's trailing `\b` made that alternative unmatchable | MEDIUM   | **Fixed** — the linter return-type regex matches `Option<u64>`, and Rule 1 now states the scan edges (a one-line trait declaration is not detected)        |
| CLAUDE.md and the fix record described the `#[cfg(test)]` exemption as scan-wide and as Rule 2's                      | MEDIUM   | **Fixed** — the protocol rule and record say Rule 3 skips `#[cfg(test)] mod` bodies while Rules 1 and 2 still scan them; the linter docstring is corrected |
| The CLAUDE.md round-one rule quoted `TimeBounds::admit` unqualified, contradicting the round-two rule                 | MEDIUM   | **Fixed** — the round-one rule names the `NotAfter` form and says `NotBefore` and `Range` refuse zero with a positive lower bound                          |
| Rule 1 and Rule 3 guard descriptions omitted scanner edge behavior                                                    | LOW      | **Fixed** — §What is deliberately not gated states the single-line trait gap, the impl-method match, the declaration-line gap and the 39-line body window  |

## Round-4 Findings and Disposition

The fourth independent lens on v0.5 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=4 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                               | Severity | Disposition                                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The one-line trait and one-line helper "not detected" edges were false: trait state leaked into following lines and a helper body scan spilled into the next function | MEDIUM   | **Fixed** — the linter clears an open trait on a one-line trait, skips a one-line body and a body-less declaration, and the RFC states the non-detection and non-spill |
| Receiver and qualifier wording was incomplete: `&self` omitted by-value `self`; `unsafe trait`, `const`, `async` and `unsafe` functions                               | LOW      | **Fixed** — the regexes cover those qualifiers and the RFC and docstring say `self` or `&self` and name the covered qualifiers                                         |
| The linter docstring and comment said "an integer" and omitted `Option<u64>`                                                                                          | LOW      | **Fixed** — both list `u64`, `i64`, `u32`, `i32` or `Option<u64>`                                                                                                      |
| A record claim quoted Rule 2's guard for a Rule 1 claim and the old return-type comment for the `Option<u64>` claim                                                   | LOW      | **Fixed** — the record quotes the Rule 1 loop guard and the updated return-type comment                                                                                |
| The record's closure result said one non-member location while `non_members` lists two                                                                                | LOW      | **Fixed** — the result names the CLAUDE.md review rules and the linter script                                                                                          |

## Round-5 Findings and Disposition

The fifth independent lens on v0.6 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=8 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                        | Severity | Disposition                                                                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rule 1 closed the trait at the first line that is only `}`, so a trait with a multi-line default method before the clock method was not scanned                | MEDIUM   | **Fixed** — the trait body is tracked by brace depth from its declaration, so a `}` closing a default method body does not end the trait                         |
| `_declaration_kind` was not comment or string aware and fell back to a body after 40 lines, so a `(` in a comment or a distant `;` misclassified a declaration | LOW      | **Fixed** — declaration heads are scanned on comment- and literal-stripped lines to the first top-level `{` or `;`, and reaching neither is treated as body-less |
| The one-line-body skip fired on any `}` after the first `{` on the line, including a comment or const-generic expression                                       | LOW      | **Fixed** — a one-line body is a top-level `{` whose matching `}` is on the same line, after comments and literals are stripped                                  |
| The one-line-trait reset fired on any `}` on the declaration line, including a comment or const-generic expression                                             | LOW      | **Fixed** — a one-line trait is a declaration line with a top-level `{` that closes on the same line                                                             |
| Free functions declared `extern "C"` or `unsafe extern "C"` were not matched by the helper guard                                                               | LOW      | **Fixed** — `HELPER_FN` accepts an optional `extern "C"` qualifier before `fn`, and optional generic parameter lists                                             |
| Rule 2 matched `pub use` on a single line and missed a multi-line re-export tree                                                                               | LOW      | **Fixed** — a `pub use` statement is joined across lines through its top-level `;` before matching                                                               |
| Rule 1 matched a method signature on one line with a receiver of only `&?self`, missing multi-line headers and `fn now<'a>(&'a self) -> u64`                   | LOW      | **Fixed** — the method header is joined across lines through its first top-level `{` or `;`; receiver, generic and trailing-comma forms are matched              |
| Two record claims quoted the guard for only one conjunct of a two-conjunct claim                                                                               | LOW      | **Fixed** — the record quotes the specific guard for each claim and splits the guard claims apart                                                                |
| The CLAUDE.md round-four rule omitted `TIME_METHOD` from the qualifier list even though it admits `async`, `const` and `unsafe` methods                        | LOW      | **Fixed** — the rule names `TIME_METHOD` beside `TRAIT_DECL` and `HELPER_FN` and states the method and receiver qualifiers                                       |

## Round-6 Findings and Disposition

The sixth independent lens on v0.7 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=2, LOW=5 (2 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                                                | Severity | Disposition                                                                                                                                                                  |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `_code_lines` did not handle raw string literals with embedded quotes or multi-line string bodies, contradicting the claim that literal contents are stripped                          | MEDIUM   | **Fixed** — `_code_lines` tracks raw-string hash delimiters (`r`, `br`, `cr`) and ordinary multi-line strings across lines so braces and clock text inside them are blanked  |
| Generic parameter list matching used a flat `<[^>]*>`, so nested generics and `->` or const-generic bounds were missed though the documents claimed an optional generic parameter list | MEDIUM   | **Fixed** — `_drop_generics` balances angles, skips `->` and const-generic brace expressions before the guards match, and the documents say balanced generic parameter lists |
| Rule 3's `#[cfg(test)] mod` skip required the attribute on its own line, so a same-line `#[cfg(test)] mod` block was flagged                                                           | LOW      | **Fixed** — the skip accepts the attribute on the `mod` line and the RFC and docstring state both forms                                                                      |
| Angle-bracket handling miscounted shifts and comparisons, and `_signature` stopped at a `}` inside brackets or angle lists                                                             | LOW      | **Fixed** — angle tracking runs only at paren/bracket depth zero, ignores `<<` shifts and skips const-generic brace expressions; `_signature` scans the full joined head     |
| Rule 2 missed `pub(crate) use`, `HELPER_FN` missed same-line attributes and bare `extern fn`                                                                                           | LOW      | **Fixed** — Rule 2 accepts visibility restrictions, and the guards accept same-line attributes and `extern` with or without an ABI string                                    |
| Record claims still paired two guarded behaviors with one `authority_quote`, and the acceptance test repeated a receiver and omitted `&'a mut self`                                    | LOW      | **Fixed** — the claims are split into one guard each and the receiver list is corrected                                                                                      |
| `closure.derivation_output` omitted `scripts/lint-parallel-clock.py` although `non_members` and the derivation name it                                                                 | LOW      | **Fixed** — the script is listed in `derivation_output` as a non-member location                                                                                             |

## Round-7 Findings and Disposition

The seventh independent lens on v0.8 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=4 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                                                                   | Severity | Disposition                                                                                                                                                                                    |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rule 3 missed valid generic helpers carrying visibility or `extern`, and generic parameter lists wrapped across lines, contradicting the stated Rule 3 guard                                              | MEDIUM   | **Fixed** — Rule 3 matches against the joined declaration head after `_drop_generics`, which now admits visibility and `extern` qualifiers, so a wrapped generic list is stripped and reported |
| A trait whose opening brace is on a later line and whose method header starts on that brace line was not scanned                                                                                          | LOW      | **Fixed** — the later-brace branch checks the remainder after the opening brace the same way the declaration branch does                                                                       |
| A `#[cfg(test)] mod` with the opening brace on the line after `mod` was not skipped                                                                                                                       | LOW      | **Fixed** — `_mod_body_line` finds the opening brace on the `mod` line or a later line, and the skip covers all three layouts                                                                  |
| An escaped quote char literal (`'\''`) kept an extra quote in the stripped output                                                                                                                         | LOW      | **Fixed** — the escape scan starts after the escaped character, so the closing quote is found at `i + 3` or later                                                                              |
| The record claims for Rule 3's name list and body guard, Rule 2's join and canonical check, TimeBounds variants, and earlier guard bundles named more than one guard despite the one-guard-per-claim rule | LOW      | **Fixed** — each bundled claim is split into one claim per guard with its own authority quote                                                                                                  |

## Round-8 Findings and Disposition

The eighth independent lens on v0.9 returned **PASS**: CRITICAL=0, HIGH=0,
MEDIUM=0, LOW=7 (0 Substantive). The feasible LOW findings are dispositioned
here.

| Finding                                                                                                                                             | Severity | Disposition                                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Several record claims still bundled guards or behaviors while quoting one, and two summary sentences overclaimed that every claim quotes one guard  | LOW      | **Fixed** — the cited claims are split into one claim per guard with matching quotes, and the record acceptance and version rows say the flagged claims are split      |
| The char-literal stripping claim was false for long escaped char literals (`'\u{1_0_F_F_F_F}'`) because the escape scan stopped after 12 characters | LOW      | **Fixed** — the escape scan runs to the closing quote with no character cap                                                                                            |
| Rule 3 did not search text after `{` on its opening line, while the prose said only the declaration head is not searched                            | LOW      | **Fixed** — text after the opening brace on that line is searched when the body is not a one-line body, and the RFC and docstring state it                             |
| A trait whose opening brace is on a later line and whose method and closing brace share that line was not scanned although the prose is unqualified | LOW      | **Fixed** — the later-brace branch checks the remainder after the opening brace before resetting on a same-line close, and the RFC states the later-line one-line form |
| Rule 2 did not join a `pub`/`use` prefix split across two lines although the prose says the statement is joined across lines                        | LOW      | **Fixed** — `_is_pub_use_start` accepts `pub` on the line before `use`, and the RFC and docstring state both forms                                                     |
| The record stated CLAUDE.md as 25944 bytes and 393 lines after later edits changed it to 26265 bytes and 394 lines                                  | LOW      | **Fixed** — the measurement is re-run after the final edit and recorded                                                                                                |
| The Round-7 disposition cited record line numbers that no longer locate the claims after the splits                                                 | LOW      | **Fixed** — the Round-7 row names the claims by their guards instead of by record line numbers                                                                         |

## Round-9 Findings and Disposition

The ninth independent lens on v0.10 returned **PASS**: CRITICAL=0, HIGH=0,
MEDIUM=0, LOW=5 (0 Substantive). The feasible LOW findings are dispositioned
here.

| Finding                                                                                                                                                                               | Severity | Disposition                                                                                                                                           |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Three record claims still bundled behaviors (the Rule 3 head/opening-line/window claim, the CLAUDE.md combined-and-escaped rule claim, and the CLAUDE.md procedure-and-pointer claim) | LOW      | **Fixed** — each is split into one claim per guard with matching quotes                                                                               |
| Rule 1 matched only the first method header on a trait opening-brace line; a preceding method on that line hid a later clock method                                                   | LOW      | **Fixed** — `_trait_clock_method` considers every `fn` at depth zero, and the RFC and docstring state that every method header on the line is matched |
| The fix-protocol rule "a scan window is not bounded by an arbitrary constant" was overbroad for a linter with documented bounded windows                                              | LOW      | **Fixed** — the rule names the char-literal escape scan and says it has no arbitrary length cap                                                       |
| The record's one-line-helper claim said "same declaration line" while the linter tests the opening-brace line                                                                         | LOW      | **Fixed** — the claim and measurement say opening line                                                                                                |
| CLAUDE.md said a two-guard claim is split per guard while fix-protocol allowed quoting both                                                                                           | LOW      | **Fixed** — fix-protocol now requires splitting a two-guard claim into one claim per guard, matching CLAUDE.md                                        |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-12-08 | Draft. Promoted from Planned: states the four placement criteria, the `WallClock` contract including the refusing form and saturating nanos, the epoch and finality vocabulary boundary, and the three rules the parallel-clock gate enforces. Records that the design was previously unowned.                                                                                                                                                                                                                                                      |
| 0.2     | 2026-12-08 | Adds `octo_time::calendar` to the specification, and the boundary that makes it safe: the crate owns the day-count rule, the caller owns the formatting. Two crates carried a byte-equivalent copy of the rule with deliberately different formatting policies, and centralising the rule left both behaviours untouched.                                                                                                                                                                                                                           |
| 0.3     | 2026-12-17 | **Round-1 FAIL**, 1 HIGH and 3 MEDIUM. Fail-soft zero is stated as fail-open for time caveats with the consumer rejection required; the Layer B dependency direction in Alternatives is corrected; both `unix_nanos` helpers are named; the linter's Rule 2 and test/crate exemptions are stated; template sections, role schema, key files and related RFCs completed.                                                                                                                                                                             |
| 0.4     | 2026-12-17 | **Round-2 FAIL**, 3 MEDIUM. Rule 1 and Rule 3 state their name and return-type guards; the Adversary table names both `try_unix_millis` consumers; `TimeBounds::admit` is qualified by its variants; Dependencies, Key Files, out-of-scope roles and the ACCEPTED RISK deadline use the template forms; Test Vectors wording and the linter docstring reference are corrected.                                                                                                                                                                      |
| 0.5     | 2026-12-17 | **Round-3 FAIL**, 3 MEDIUM. Rule 1's `Option<u64>` alternative matches after the linter regex boundary is fixed, and Rules 1 and 3 state their scanner edge behavior; the `#[cfg(test)]` exemption is stated as Rule 3 only; the `TimeBounds::admit` protocol rule is qualified by variant; the linter docstring is corrected.                                                                                                                                                                                                                      |
| 0.6     | 2026-12-17 | **Round-4 FAIL**, 1 MEDIUM. One-line trait and helper declarations are genuinely not detected and no longer leak state or spill into following code; the stated guards name `self` or `&self`, `unsafe trait`, and `async`, `const` and `unsafe` functions; the linter docstring and comment list `Option<u64>`; record claims quote their own guards and the closure result matches its two non-members.                                                                                                                                           |
| 0.7     | 2026-12-17 | **Round-5 FAIL**, 1 MEDIUM. Rule 1 tracks the trait body by brace depth; comment and literal stripping runs before all three rules; declaration heads and method headers are joined across lines; one-line-body and one-line-trait checks use top-level braces; Rule 2 joins multi-line `pub use` statements; `extern "C"`, generic parameter lists, `&'a self`, `&mut self`, `mut self` and trailing commas are matched; record guard claims are split; the CLAUDE.md round-four rule includes `TIME_METHOD`.                                      |
| 0.8     | 2026-12-17 | **Round-6 FAIL**, 2 MEDIUM. `_code_lines` blanks raw and multi-line string literals; balanced generic lists with nested angles, `->` bounds and const-generic braces are removed before the guards match; angle tracking ignores shifts and const-generic braces; `_signature` joins the full head; same-line `cfg(test) mod` blocks are skipped; visibility-restricted re-exports, same-line attributes and bare `extern` functions are matched; the flagged record claims are split per guard and the closure derivation output names the script. |
| 0.9     | 2026-12-17 | **Round-7 FAIL**, 1 MEDIUM. Rule 3 joins the declaration head and removes balanced generics from a head carrying visibility or `extern`; a method starting on a later trait-brace line is scanned; a `cfg(test) mod` whose brace is on a later line is skipped; escaped quote char literals strip cleanly; the flagged bundled record claims are split per guard.                                                                                                                                                                                   |
| 0.10    | 2026-12-17 | **Round-8 PASS**, 0 Substantive, 7 LOW fixed. Record claims cited by the lens are split per guard; long escaped char literals strip cleanly; Rule 3 searches text after the opening brace on its line; a later-brace one-line trait method is scanned; Rule 2 joins a `pub`/`use` prefix split across lines; the CLAUDE.md measurement and the Round-7 record references are corrected.                                                                                                                                                             |
| 0.11    | 2026-12-17 | **Round-9 PASS**, 0 Substantive, 5 LOW fixed. Rule 1 matches every method header on a trait opening-brace line; the char-literal escape rule is scoped to the literal scanner; residual bundled record claims are split; the one-line-helper claim and the two-guard protocol wording are corrected.                                                                                                                                                                                                                                                |
| 0.12    | 2026-12-18 | **F1 and F2 are closed.** `octo-adapter-whatsapp`'s `now_mono_ns` and `ts_mono_ns` are renamed to `now_wall_ns` and `ts_wall_ns` across both crates, with the wall-clock fallbacks reading the canonical `SystemClock::unix_nanos`; the status/version-history gate accepts an unambiguous bold `**Status:**` line under a mutation-checked rule, declines the ambiguous RFC-0862p-a line, and RFC-0206-v34's non-monotonic history is recorded. §Future Work states None.                                                                          |

## Related RFCs

- RFC-0858: Onion Relay Routing (ORR)
- RFC-0862: Writer Election + Bootstrap Integration
- RFC-0850p-a: WhatsApp Auth Onboarding CLI
- RFC-0957: Capability Token Format (Macaroon v1)
- RFC-0957-A1: Holder Registry + Catalog Storage (Amendment)
- RFC-0959-A1: Market Delivery Envelope (Amendment)
- RFC-0969: Dual-Pipeline Authorization — Legacy Bearer + Capability
- RFC-0970: Forwarding-Hop Authorization Envelope
- RFC-0974: ZK Capability Platform — Relation Survey and Macaroon Extension-Surface Amendment
- RFC-0955-R1: Reputation Anchoring Amendment

## Related Use Cases

No use-case document is tied to this substrate RFC; it owns vocabulary rather
than a user-facing workflow.
