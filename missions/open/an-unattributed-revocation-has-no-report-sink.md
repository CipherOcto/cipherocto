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

- Nothing in the tree consumes an attribution for reporting; `attribution()`
  returns a value and nothing acts on it.
- "MUST NOT serve the capability as though the revocation were ordinary" is
  undefined — the only serve semantics in the tree is `lookup_active` refusing.
- With D6 recording that nothing bounds the number of **distinct** capabilities
  revoked, "report every unattributed revocation" is unbounded in both rows and
  reports.

**A MUST with no destination is not a defence, and RFC-0957-A2 does not claim it
is one.** AC11 records that the sink, the trigger and the bound are part of the
criterion, not an implementation detail.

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
