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

Closed. The two duplicated copies are **gone**: `epoch_days_to_ymd` now has one
home in `octo_time::calendar` (commit `c9d3df899`). Both remaining questions
are decided on evidence and recorded below; neither left a defect open.

## Correction — what has landed since this was filed (2026-12-09)

Verified by grepping `crates/` for `epoch_days_to_ymd` at `8bd26ef43`.

**Claims that no longer hold.**

- "Two crates each carry a byte-equivalent copy … as `epoch_days_to_ymd`."
  There is one definition: `crates/octo-time/src/calendar.rs:33`. The two former
  owners now import it — `crates/octo-matrix-onboard/src/logging.rs:27` and
  `crates/octo-whatsapp-onboard-core/src/time.rs:11`. The commit named in the
  Status exists: `c9d3df899` "Give calendar arithmetic one home in octo-time".

**What genuinely remains open — and the title now overstates it.**

- The **third** site is still hand-rolled and unshared:
  `crates/octo-whatsapp-onboard-core/src/multi_account.rs:726-740` still carries
  the month-length table (`month_days` at `:729`) and its own leap rule
  (`is_leap_year` at `:740`) for the y/m/d → seconds direction.
  `octo_time::calendar` deliberately exports only the forward direction
  (`crates/octo-time/src/calendar.rs` has a single `pub fn`), so the inverse has
  no canonical home. The title's "three places" is therefore **one place**
  today, and that one is a different algorithm, not a copy.

**Not verified.** Whether leaving the third site was the recorded decision the
Status refers to — I found no decision record for it in this file or in
`crates/octo-time/src/calendar.rs`. I did not run any test.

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

## The decision, now made

`octo-time` owns the **arithmetic**, not the **formatting**.

The placement criteria settle it without argument, and the resolution is
narrower than either side of the argument above: the day-count to
year/month/day rule is a _rule_, and rules move down to the canonical home;
whether a zero renders as `<unknown>`, and whether the parameter is `u64` or
`i64`, is _presentation policy_, and criterion 2 keeps policy with its owner.

So `epoch_days_to_ymd` moved to `octo_time::calendar` and both copies were
deleted, while each crate kept its own RFC 3339 wrapper. The two wrappers made
different choices on purpose — `octo-whatsapp-onboard-core` takes `u64` and
renders zero as `<unknown>`, `octo-matrix-onboard` takes `i64` and renders both
zero and negatives as `<unknown>` — and forcing them to agree would have
changed a behaviour neither caller asked to change.

The "against" argument is answered rather than ignored: centralising the
arithmetic does not reintroduce `chrono`, and it does not move a formatting
concern into the substrate crate, because formatting stayed behind.

## A separate observation on the inverse

`parse_iso8601_to_unix` validates `mo` in `1..=12` and `d` in `1..=31`, so it
accepts an impossible date such as `2026-02-31` and returns a plausible-looking
timestamp rather than `None`. Its doc comment says discovery is best-effort and
the caller falls back to `0`, so this is deliberate leniency rather than a bug —
but it is worth an explicit decision if the function is ever reused outside
best-effort discovery.

This site is still hand-rolled and still has a home of its own. It is the
remaining half of the original finding.

## Both remaining questions, now decided

**The leniency is intended and safe today.** Measured, not assumed:

- It has **one** production caller, `multi_account.rs:261`, in legacy-account
  discovery, and that caller does `.unwrap_or(0)`.
- The gap is narrower than first recorded. The existing tests already reject
  `2026-13-01` (bad month) and `2026-01-32` (bad day), so only **in-range but
  calendar-impossible** dates slip through — `2026-02-31`, not `2026-13-01`.
- The only consequence of a wrong value is a wrong `linked_at` on a discovered
  legacy entry, which is a display and ordering field.

Tightening it would turn a currently-parsed legacy date into `0` instead of a
plausible-but-wrong timestamp. That is arguably more honest, but it changes
behaviour for existing data with no reported defect, so it is not done here.

**The inverse direction stays where it is.** Unlike `epoch_days_to_ymd`, it has
no duplicate — one implementation, one caller. Moving it down would be
speculative consolidation, which is the refactor-in-search-of-a-defect this
mission was created to avoid. Its accepted input format and its leniency are
also _policy_, and criterion 2 keeps policy with its owner.

## Acceptance criteria

- [x] A decision is recorded on whether `octo-time` owns calendar conversion,
      with the reason.
- [x] One implementation, the two copies deleted, and both crates' tests still
      pinning the same known values.
- [x] The boundary is stated: arithmetic is canonical, formatting is the
      caller's policy.
- [x] `parse_iso8601_to_unix`'s leniency on impossible dates is confirmed as
      intended, with its measured scope.
- [x] Whether the inverse direction should also move down is decided: it does
      not, because it has no duplicate and its policy stays with its owner.

## Notes

This is the same class of defect as the clock duplication, in the same domain,
found by looking for it after consolidating the clock rather than by being
asked. The clock case had drifted and was worth fixing immediately. This one
had not — but the ownership question was still worth settling, because a
function with two homes has no owner, and the first change to one copy is the
last moment the two agree.

Three of the tests now in `octo_time::calendar` are new rather than carried
over: a day before the epoch, a leap day, and a century non-leap year. The two
crates' copies tested only the epoch and one known date, so neither would have
caught a month-length table that forgets leap years.
