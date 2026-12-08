---
name: the-tree-hand-rolls-proleptic-gregorian-calendar-math-in-three-places
description: "Two crates each carry a byte-equivalent copy of Hinnant's civil-from-days algorithm as epoch_days_to_ymd, and a third site hand-rolls the inverse direction with a month-length table. The copies have not drifted, so there is no live defect. Recorded because it is the same shape as the clock duplication RFC-0980 addresses, in the same domain, and the question of whether octo-time should own calendar conversion has not been decided."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-08T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0980
---

# Mission `the-tree-hand-rolls-proleptic-gregorian-calendar-math-in-three-places`

## Status

Open. No live defect: the duplicated copies are behaviourally identical today.
This is a design question, not a bug fix.

## The finding

Three sites convert between Unix time and proleptic Gregorian calendar dates,
all hand-rolled, none sharing code.

| Site                                              | Direction        | Algorithm                                   |
| ------------------------------------------------- | ---------------- | ------------------------------------------- |
| `octo-matrix-onboard/src/logging.rs`              | days to y/m/d    | Hinnant civil-from-days                     |
| `octo-whatsapp-onboard-core/src/time.rs`          | days to y/m/d    | Hinnant civil-from-days                     |
| `octo-whatsapp-onboard-core/src/multi_account.rs` | y/m/d to seconds | Hand-rolled, month-length table + leap rule |

The first two are the **same function**, `epoch_days_to_ymd`, with the same
constants (`z = days_since_epoch + 719_468`, era `146_097`, `doe / 1460`,
`doe / 36_524`, `doe / 146_096`). They differ only in where the `u32` cast is
applied — `d` is cast at the binding in one and at the return tuple in the
other. Read side by side they are behaviourally identical.

The third is a **different algorithm** for the opposite direction, so it is not
a copy — but it is a second answer to "how does this tree do calendar math",
written independently.

## Why it has not drifted

Both copies are pinned by tests to the same known values, and both treat a zero
input as `<unknown>`. The drift that the three hand-rolled clock traits
suffered has not happened here, and nothing in the tree currently forces them
apart.

That is the reason this is a mission rather than a fix. A duplication with no
observed drift is a design question, and changing it without deciding the
ownership question would be a refactor in search of a defect.

## The decision to make

Whether `octo-time` should own calendar conversion.

**For:** RFC-0980 now owns the tree's time vocabulary, and calendar conversion
is time vocabulary. Two copies of one algorithm in two crates is the shape the
placement criteria exist to prevent. The conversion is pure — no I/O, no clock
— so it does not violate that crate's stated discipline.

**Against:** both crates deliberately avoid a direct `chrono` dependency, and
RFC-0850p-a records that choice as the reason the helper was hand-rolled in the
first place. Centralising the arithmetic does not reintroduce `chrono`, but it
does move a formatting concern into a substrate crate whose stated scope is
"types, a registry, and pure validation".

## A separate observation on the inverse

`parse_iso8601_to_unix` validates `mo` in `1..=12` and `d` in `1..=31`, so it
accepts an impossible date such as `2026-02-31` and returns a plausible-looking
timestamp rather than `None`. Its doc comment says discovery is best-effort and
the caller falls back to `0`, so this is deliberate leniency rather than a bug —
but it is worth an explicit decision if the function is ever reused outside
best-effort discovery.

## Acceptance criteria

- [ ] A decision is recorded on whether `octo-time` owns calendar conversion,
      with the reason.
- [ ] If yes: one implementation, the two copies deleted, and both crates'
      tests still pinning the same known values.
- [ ] If no: the duplication is recorded as knowingly accepted, and the two
      copies' tests are noted as the thing that keeps them from drifting.
- [ ] `parse_iso8601_to_unix`'s leniency on impossible dates is confirmed as
      intended or tightened.

## Notes

This is the same class of defect as the clock duplication, in the same domain,
found by looking for it after consolidating the clock rather than by being
asked. The clock case had drifted and was worth fixing immediately. This one
has not, and is recorded instead.
