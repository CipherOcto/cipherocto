# RFC-0980 (Networking): Canonical Time Home

## Status

Planned

## Summary

Defines `octo-time` as the single canonical home for the tree's wall-clock,
epoch and finality vocabulary, and states the placement criteria and the
`WallClock` contract that the crate already implements.

## Why Needed

The tree carried three hand-rolled `Clock` traits, a re-export path through
`quota-router-storage`, and 38 named helpers that each read the operating
system clock themselves. Each was a second answer to the question of what
time it is, and each drifted on its own. All of them are now replaced by
`octo_time::wall`, and more than thirty crates depend on `octo-time`.

The design is real but **unowned**. Three things state it today, and none of
them is a normative document:

- the placement criteria live in the `octo-time` crate's own doc comment;
- the `WallClock` contract and the reason for each method live in the same
  doc comment;
- the rules that `scripts/lint-parallel-clock.py` enforces live in that
  linter's docstring.

Seven RFCs were individually amended to name `octo_time::wall`. That is the
signature of a concept with no owning document: each amendment had to
re-point its own reader, because there was nothing to point at.

A linter that enforces rules no specification states is the same shape as a
gate that cannot fail — the rule exists, but a reader cannot check a change
against an authority. This RFC is the authority.

## Scope

- The four placement criteria: one home per concept and the lower crate
  owns it; types, rules and vocabularies move down while policy values stay
  with the owning RFC; the canonical home may not depend on anything above
  it; no parallel abstractions.
- The `WallClock` contract: `unix_millis`, `try_unix_millis` and
  `unix_nanos`, including why the refusing form exists. `try_unix_millis`
  is not a convenience — a consumer whose freshness gate treats a zero
  timestamp as fresh for any snapshot cannot let a frozen or pre-epoch
  clock be smoothed into a zero, so the refusal belongs in the canonical
  home rather than being re-derived by each consumer that needs it.
- The epoch and finality vocabulary the crate owns.
- The three rules `lint-parallel-clock.py` enforces, and the exemptions it
  grants: test scope, and a helper that delegates to the canonical clock.
- Explicitly out of scope: inline operating-system reads, elapsed-duration
  measurement, and RNG seeding. These were measured before the gate was
  written and are not one population with the named helpers.

## Dependencies

None. `octo-time` is substrate: it depends on nothing above it, which is
one of the placement criteria this RFC states.

## Related RFCs

- RFC-0862
- RFC-0850p-a
- RFC-0957
- RFC-0957-A1
- RFC-0959-A1
- RFC-0969
- RFC-0970
- RFC-0974

---

**Note:** This RFC is planned but not yet written. It is a placeholder that
records an ownership gap found while folding the named wall-clock helpers
onto the canonical clock.
