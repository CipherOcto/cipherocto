# RFC-0980 (Networking): Canonical Time Home

## Status

Draft (v0.2, 2026-12-08)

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

None. `octo-time` is substrate: it depends on nothing above it, which is one of
the placement criteria this RFC states.

## Design Goals

- A reader asking "what is a clock here" gets one answer, not a crate name.
- The next move is decidable from stated criteria rather than taste.
- The clock's refusal semantics are part of the contract, not an accident of a
  consumer's local workaround.
- The gate's rules are checkable against this document rather than against a
  linter's docstring.

## Motivation

Clock, epoch and finality were spread across three crates: the clock registry
lived in `octo-coordinator-types`, the epoch sources in `octo-network`, and the
finality vocabulary in `octo-reputation`. Each is a legitimate owner of
something else, and none of them is the owner of time. A consumer asking "what
is an epoch reading" had to know which crate it happened to live in that year.

The tree additionally carried three hand-rolled wall-clock traits — in
`octo-cap-macaroon`, `octo-protocol` and `octo-governance` — plus a re-export
path through `quota-router-storage`, and 38 named helpers that each read the
operating system clock themselves. Each of the three traits was identical to
the others and each drifted independently. The second one is always the one
that drifts.

All of that is now replaced by `octo_time::wall`, and more than thirty crates
depend on `octo-time`. The design is real but was **unowned**: the placement
criteria lived in the crate's own doc comment, the `WallClock` contract in the
same place, and the enforced rules in a linter's docstring. Eight RFCs were
individually amended to name `octo_time::wall`, which is the signature of a
concept with no owning document — each amendment had to re-point its own
reader, because there was nothing to point at.

A linter that enforces rules no specification states is the same shape as a
gate that cannot fail: the rule exists, but a reader cannot check a change
against an authority. This RFC is that authority.

## Roles and Authorities

| Role             | Authority                                                           |
| ---------------- | ------------------------------------------------------------------- |
| `octo-time`      | Owns the clock, epoch and finality **vocabulary**. Holds no policy. |
| Owning RFCs      | Own the **policy values** expressed in that vocabulary.             |
| Consuming crates | Convert at their own boundary where their wire shape differs.       |

### Role/Authority Coverage Table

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

`unix_millis` is fail-soft: a host clock set before the Unix epoch yields `0`.
That is what a caveat evaluator wants, because a misconfigured host clock
should make a token refuse, not abort the process.

`try_unix_millis` is the **refusing** form, and it exists because one consumer
must distinguish "the clock says 1970" from "the clock cannot answer".
`octo-reputation`'s freshness gate treats a zero timestamp as fresh for any
snapshot, so under a frozen or pre-epoch clock that gate is a security bypass.
Smoothing that case to zero would silently re-open it. The refusal therefore
belongs in the canonical home, not re-derived by each consumer that needs it.

`unix_nanos` answers the same question at a finer unit, for the one helper that
reads sub-millisecond time. It **saturates** rather than wrapping: a wrapped
nanosecond value would read as a small number, which is a timestamp before the
epoch, which is the same class of defect as the zero above.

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

`scripts/lint-parallel-clock.py` reports three things: a trait that reads
wall-clock time declared outside `octo-time`; a re-export of the canonical
clock types from another crate; and a **named** helper whose body reads the
operating system clock.

It deliberately does not report a bare `SystemTime::now()` call. The tree has
hundreds, and they are not one population: some measure an elapsed duration,
some seed an RNG, some are inline reads in an adapter or a rate limiter. A gate
over all of them would either over-report or need an exemption list longer than
the rule. The **name** is what makes a helper a finding — an inline read has no
name to answer to, a helper does.

A helper that **delegates** to the canonical clock is not a finding: it reads
the operating system in exactly one place, which is the whole point.

## Implicit Assumptions Audit

| #   | Assumption                                | Status        | Note                                                                                     |
| --- | ----------------------------------------- | ------------- | ---------------------------------------------------------------------------------------- |
| 1   | A host clock can be before the Unix epoch | ACCEPTED RISK | BIOS reset, sandbox frozen clock, restored pre-1970 image. Handled by the refusing form. |
| 2   | Consumers want fail-soft by default       | CONFIRMED     | A caveat evaluator must refuse, not abort.                                               |
| 3   | One consumer needs sub-millisecond time   | CONFIRMED     | One named helper; `unix_nanos` exists for it.                                            |
| 4   | A wall clock is not a finality source     | CONFIRMED     | Wall time is local and never agreed.                                                     |
| 5   | Policy values stay with their owning RFC  | CONFIRMED     | Criterion 2.                                                                             |

## Security Considerations

The load-bearing security property is the one that produced `try_unix_millis`:
**a consumer whose gate treats a zero timestamp as fresh cannot be given a
fail-soft clock and no way to refuse.** If the canonical clock only offered
`unix_millis`, such a consumer would have to either accept a bypass or
re-implement the refusal locally — which is exactly the parallel-abstraction
defect this RFC exists to prevent.

`unix_nanos` saturating rather than wrapping closes the same hole at a
different unit.

## Adversary Analysis

### Decision Table

| Decision                   | Who benefits from breaking it                     | Cost to them       | Gain if successful                              | Defense                                                      | Residual risk                                                                    |
| -------------------------- | ------------------------------------------------- | ------------------ | ----------------------------------------------- | ------------------------------------------------------------ | -------------------------------------------------------------------------------- |
| Fail-soft `unix_millis`    | None directly                                     | n/a                | n/a                                             | A misconfigured clock makes a token refuse rather than abort | Low; refusal is the safe direction                                               |
| Refusing `try_unix_millis` | An attacker who can freeze or rewind a host clock | Needs host control | Defeats a freshness gate treating zero as fresh | The consumer distinguishes unusable from zero and refuses    | The consumer must actually use the refusing form; the tree has one such consumer |
| Saturating `unix_nanos`    | Same                                              | Needs host control | A wrapped value reads as a pre-epoch timestamp  | Saturation, not wrap                                         | Low                                                                              |

### Severity Classification

The zero-timestamp bypass is **CRITICAL** in the consumer where it applies,
because it defeats a freshness control. It is mitigated at the substrate by
`try_unix_millis`; whether a given consumer is safe depends on whether it uses
the refusing form.

## Compatibility

The tree is pre-production, so the clock move was a clean break: the three
hand-rolled traits and the re-export path were deleted in the same change, with
no compatibility window and no re-export shim. Consumers convert at their own
boundary where their wire shape differs — a seconds-shaped wire field stays
seconds.

## Alternatives Considered

**Leave the clock in `octo-coordinator-types`.** Rejected: the coordinator
substrate is above the network layer, and a clock both layers need belongs
below both (criterion 1).

**Keep the traits and deprecate two of them.** Rejected: a deprecation window
is a deployment answer to a question this tree does not have, and three
identical traits that each drift is the defect, not the starting point.

**Gate every `SystemTime::now()` call.** Rejected on measurement: the calls are
not one population, and a rule covering all of them would need an exemption
list longer than the rule.

## Key Files to Modify

- `crates/octo-time/src/wall.rs` — the `WallClock` contract.
- `crates/octo-time/src/lib.rs` — the placement criteria.
- `crates/octo-time/src/calendar.rs` — the day-count to year/month/day rule.
- `scripts/lint-parallel-clock.py` — the three enforced rules.

## Future Work

| #   | Item                                                                    | Status |
| --- | ----------------------------------------------------------------------- | ------ |
| F1  | `octo-adapter-whatsapp` names a wall-clock read `now_mono_ns`           | Open   |
| F2  | Whether the status/version-history sync gate can read bold Status lines | Open   |

F1 is a naming defect, not a substrate defect: the read is already canonical,
but the name claims monotonicity. F2 is a gate-coverage question, recorded as a
mission because a measured widening introduced a false positive.

## Rationale

The criteria are stated before the contract because the contract is a
consequence of them. Criterion 2 is what keeps a minimum-finality constant and
an epoch-length floor out of this crate; criterion 3 is what forced the scope
identifier into a crate below this one; criterion 4 is what the gate enforces.

The refusing form is specified rather than left to consumers because the defect
it prevents — a freshness gate defeated by a zero timestamp — was found in a
consumer and is not visible from inside that consumer alone.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                   |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-12-08 | Draft. Promoted from Planned: states the four placement criteria, the `WallClock` contract including the refusing form and saturating nanos, the epoch and finality vocabulary boundary, and the three rules the parallel-clock gate enforces. Records that the design was previously unowned.                            |
| 0.2     | 2026-12-08 | Adds `octo_time::calendar` to the specification, and the boundary that makes it safe: the crate owns the day-count rule, the caller owns the formatting. Two crates carried a byte-equivalent copy of the rule with deliberately different formatting policies, and centralising the rule left both behaviours untouched. |

## Related RFCs

- RFC-0862
- RFC-0850p-a
- RFC-0957
- RFC-0957-A1
- RFC-0959-A1
- RFC-0969
- RFC-0970
- RFC-0974
