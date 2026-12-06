---
name: the-version-order-lint-cannot-see-a-history-row-stranded-in-another-table
description: "RFC-0977's version rows for v0.14 through v0.17 had been appended to Appendix B's comparison table instead of its Version History table, so the history ended at v0.13 and the version-order lint reported the document clean. The lint's parser bounds a history table at the first non-pipe line after the heading, so a row stranded in a later table is invisible to it. A probe over the corpus finds 753 rows that have the shape of a history row outside a history table, so the shape alone cannot gate this; the detection needs a decision this mission owns. Found while correcting RFC-0977's stale count of RFC-0978's requirements."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
---

# Mission `the-version-order-lint-cannot-see-a-history-row-stranded-in-another-table` v1.0

## Status

Open. Created 2026-12-06, from correcting RFC-0977 after RFC-0978's own ledgers
were found to contradict its vectors. The stranded rows are **fixed in
RFC-0977**; what is open is the gate that could not see them.

## The defect

`scripts/lint-version-history-order.py` reads a document's history with
`history_rows`: it finds the first Version History heading, collects rows whose
first cell is a version, and **stops at the first line that is neither blank nor
a pipe row**. That bound exists for a good reason — the docstring records that a
later table was once read as history running to `| 91 |` — and it has a cost: a
history row appended to a **different** table is outside the bound and is never
read.

RFC-0977 is the worked example. Its rows for v0.14, v0.15, v0.16 and v0.17 sat in
Appendix B's three-column comparison table ("What changed from v0.2, and why"),
after the real history had ended at v0.13. Three things followed, and only one of
them was visible:

- the history was **incomplete**: a reader of §Version History saw a document
  that stopped at v0.13 while its Status said v0.16 and its header said v0.17;
- the order was **wrong**: the rows ran 0.14, 0.15, 0.17, 0.16, so the row a
  reader reached last was not the newest revision — exactly the defect the lint
  was written to catch;
- the lint **passed**, because it never saw the four rows.

`scripts/lint_status_vh_sync.sh` did catch the symptom — it reported RFC-0977 as
`OUT_OF_SYNC_STATUS_NEWER (Status=v0.16, VH latest=v0.13)` — so the pair of gates
is not wholly blind. But the order lint, which is the gate whose whole purpose is
the row order, reported a clean document.

**The gate is sound on rows it can read, and that is worth recording.** On the
same day this mission was written, a new row was inserted one position too early
in RFC-0977's history — the rows ran `0.17, 0.19, 0.18` — and
`lint-version-history-order.py` reported it as a **NEW** non-monotonic table and
failed. That is the defect the lint exists for, caught on the first run after the
stranded rows were moved into the table. So the blind spot is exactly the one
described here and not a general weakness: a row the parser reads is checked, and
a row it does not read is not.

## Why this is not a one-line fix

The obvious gate is "a version-shaped row with a date in its second cell, outside
a history table". A probe over `rfcs/` finds **753** such rows across the corpus,
in per-file tables, review-round tables and migration tables. A lint on shape
alone would report every one of them, and a baseline over 753 entries would hide
the next real one as surely as the table bound hides it today.

So the detection needs a decision, and this mission owns it. The candidates, none
of which is settled here:

1. **Bound the check to the appendix region.** A row whose first cell is a
   version and whose second cell is an ISO date, appearing in a table whose
   heading is an appendix or a comparison, is a stranded history row. Narrow,
   and it names the shape RFC-0977 actually had.
2. **Check that the Status version appears in the history.** If the version a
   document's Status names has no row in §Version History, report it. This is
   `lint_status_vh_sync.sh`'s comparison turned around, and it needs no shape
   heuristic at all.
3. **Warn on a table whose rows mix a comparison table's columns with a history
   row's.** The RFC-0977 table is detectable because its first six rows are
   prose comparisons and its last four are version/date/changes.

## A second instance of the same shape, in another lint

The same failure mode — **a check that reads one region of a document and
reports the document clean** — turned up in `lint-markdown-tables` on the same
day. RFC-0978's requirement rows for **R29 and R30** were the only two rows in
the requirement table without its third cell, and the lint passed, because those
rows sit inside a **blockquote** and the lint does not read blockquoted tables.
The rows are fixed (RFC-0978 v1.3.3); the blind spot is not.

This mission does not own that lint, and the two detections may share nothing
but the shape of the defect. It is recorded here so that whoever picks this up
sees both instances: a gate whose region is narrower than the thing it claims to
check is a gate that cannot fail on the part it does not read.

## What this mission must do

- **Choose the detection** from the candidates above or from a better one, and
  say in the mission why the others lose.
- **Make it a gate that can fail.** A new check must be shown to fail on
  RFC-0977's pre-fix state — reconstruct that state in a fixture or a scratch
  copy, run the check, and record the failure. A check that has never been
  observed to fail is not a check.
- **Keep the false-positive rate at zero on the current corpus.** The probe's
  753 shape candidates are the evidence that a shape-only rule fails this test;
  whatever is chosen must report nothing on the corpus as it stands, or its
  findings must each be a real stranded row.
- **Do not widen the lint's table bound.** The bound is load-bearing; changing it
  is how a later table becomes history.

## Acceptance

- The chosen detection is implemented and wired into the battery the tree runs.
- Its failure on RFC-0977's pre-fix state is recorded in this mission, with the
  command and the output.
- A run over the current corpus reports no finding, or every finding it reports
  is a genuine stranded history row that is then fixed or explained.
- `lint-version-history-order.py`'s own behaviour on a stranded row is unchanged
  unless the chosen detection lives inside it, in which case the docstring says
  what changed and why.

## Out of scope

- The ten other `lint_status_vh_sync.sh` drift findings in the corpus
  (RFC-0205, RFC-0206, RFC-0855p-\*, RFC-0947, RFC-0965 and others). They are a
  different defect — a Status that disagrees with a history that is itself
  complete — and none of them is a stranded row.
- Rewriting any version-history row. Rows are historical; a stranded row is
  moved, not edited.
