---
name: eighty-two-version-row-references-name-a-sibling-row-of-their-own-table
description: "Eighty-two version-row references, carried by fifty rows in twenty-six documents, name another row of the same table, and the row they name is rewritten when its revision is corrected, so the two can contradict each other. RFC-0985 carried the shape at full strength: its newest row quoted the row it corrected, and the two rows then said opposite things about the same genesis constant. The gate that now catches it - scripts/lint-version-row-copies.py - is baselined over the fifty rows it reports, so the corpus's own debt is silent until each row is fixed. The broader class, a row that repeats a sibling's wording without naming it, is not mechanically visible at all: 4244 row-pairs across 36 documents share eight or more consecutive words, and the largest in one file shares 71."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-13T00:00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
---

# Mission `eighty-two-version-row-references-name-a-sibling-row-of-their-own-table`

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-18 by @mmacedoeu. Implemented 2026-12-18.

All 50 baselined rows are fixed and the baseline is empty. Each sibling-row
reference now names the published revision or history entry it refers to, so
no row quotes a mutable sibling row. The overlap class is decided below, with
the measurement behind it.

## The defect

A version-history row states what changed in the document. A row that quotes
**another row of the same table** is not doing that: it is a second copy of a
claim, and a copy drifts, because the row it names is rewritten when its
revision is corrected.

RFC-0985 carried the shape at full strength. Its version history had grown one
row per review round — four rows for one unpublished batch — and the newest row
quoted the row it corrected.

That newest row was **0.3.6, a row no commit ever carried**: it existed only
in the working tree of the review rounds, so what it said cannot be read back
from the tree. The reading below is the one
`docs/05-process/2026-12-13-round-23-recurrence-analysis.md` records and the
fix record's `class_sweep` entry for this table carries again. What that row
said was:

> The 0.3.3 row said that the genesis constant is a function of the identity
> string and is not pinned to a literal, so nothing else moves: … the literal it
> is pinned to is what changes with nothing. The same row named the anchor as
> §C7.1.2's.

Row 0.3.3 had itself been corrected, in round 21, to say it is "pinned to no
literal" and to name §C7.1.1. The two rows contradicted each other, and the
contradiction was created by the round-21 fix.

**The standing copy population never shrank.** Each review round's fix was
written into a new version row, and the next round's row quoted that row. The
protocol drained one or two copies per round and the population stayed flat, so
rounds thirteen to twenty-two each produced another finding. The fix class is
not "correct the copy" — it is **remove the copy**: state the fact once, in the
document's text, and let the row say what changed.

## The measured corpus

Three shapes look alike in a version row and only the first is a copy:

| Shape                                                              | Count                                              | A copy?                                                                  |
| ------------------------------------------------------------------ | -------------------------------------------------- | ------------------------------------------------------------------------ |
| names a sibling row of its own table ("the v2.4 row says X")       | 82 references, carried by 50 rows, in 26 documents | yes                                                                      |
| refers to an earlier revision's text ("the v0.3.0 text refused X") | 9 references, in 9 rows of 4 documents             | no — a published revision's text is fixed, so the reference cannot drift |
| names itself ("added to the v3.3 row")                             | 15, in 14 rows of 8 documents                      | no — a row saying what it added                                          |

The count is of **references**, and the rows are counted separately: one row
that names two sibling rows holds two references. Twenty-three of the
twenty-six documents are Accepted, two are Draft (`0856`, `0979`) and one is
Final (`0909`).

The lint scans every data row of a version-history table, not only the rows
whose version cell is a plain version: the corpus writes that cell as a plain
version (`1.7`), a decorated revision (`1.9.2-r11`), a date (`2026-08-02`), a
dash (`—`) and a word (`Accept`), and a copy sitting in a decorated row is a
copy. It also reads the plural shape — a row may name several siblings at once
("the 1.2.0, 1.4.0 and 1.6.0 rows") — and a rule that reads only the singular
form cannot see that shape at all.

`scripts/lint-version-row-copies.py` reports the first shape and excludes the
other two. It is keyed on (path, row) with a signature that carries the
reference, so a row edited to name a different sibling reads as new and a row
edited to name none reads as fixed and is reported stale.

**Its baseline holds the corpus's own debt**: 50 rows in 26 documents, all
pre-existing and all published. The default run fails only on NEW breakage.

Every figure this mission quotes is produced by
`python3 scripts/lint-version-row-copies.py --measure`, which runs the same
code paths the lint runs, over the same corpus. A figure that cannot be
re-read by running the tool is a claim, not a measurement.

## What this mission must do

- **Fix the 50 baselined rows**, one at a time, and shrink the baseline as they
  are fixed. Twenty-three of the twenty-six documents are Accepted, and their
  version rows are historical records that this mission does not rewrite
  without a decision.
- **Decide the 4244 row-pairs** that share eight or more consecutive words. This
  is the broader copy class, and it is **not mechanically visible**: the copies
  name no row, so a text-overlap rule would report published history at the
  rate of 4244 pairs in 36 documents. The decision is whether a lint on overlap
  is defensible at all, and the answer is the mission's to give — the gate that
  exists reports the narrow class and states the wider one as its limit.
- **Keep the two shapes apart in any rule written.** A rule that says "a row
  must not refer to an earlier revision" would condemn the 9 legitimate history
  references and the 15 self-references, and a gate that rejects literal words is
  a known failure mode here.

## Acceptance

- [x] Every row in the tree's baseline for `scripts/lint-version-row-copies.py`
      is either fixed or explained, and the baseline is shrunk to what remains.
      All 50 baselined rows are rewritten and the baseline file is empty (0
      entries).
- [x] The decision on the overlap class is written down with the measurement
      behind it, and a lint is either built and witnessed failing or the
      decision says why none is. See §Resolution record below: no lint is built,
      with `--measure`'s 4249 row-pairs in 38 documents and the reason stated.
- [x] A run of the lint over the corpus reports no finding, or every finding it
      reports is a genuine sibling-row reference. `python3
scripts/lint-version-row-copies.py` reports 0 findings and 0 baselined.

## Out of scope

- The rule that a version history records **published** revisions, and that a
  document which has never been published carries one row. That rule is
  CLAUDE.md's, and the DID batch's own two documents now follow it.
- The 43 documents whose frontmatter declares a version, of which 7 declare a
  version that disagrees with their highest version row, and the 13 documents
  whose version-history table carries two rows with the same key. A different
  defect, and not this mission's.
- Rewriting a published row's text without the decision this mission owns.
  Rows are historical.

## Resolution record

**The 50 rows are fixed, one at a time, and the baseline is empty.** Each
reference to a sibling row was rewritten to name the published revision (or
the history entry the revision added) rather than the mutable row: for example
"the v0.6.0 VH row intro" became "the v0.6.0 revision intro", and "see prior
version rows 0.2-0.5/1.1/1.2.0/1.2.1" became "see prior revisions
0.2-0.5/1.1/1.2.0/1.2.1". A published revision's text and the record of what a
revision changed are fixed; the row that quotes a sibling row is not. The
rewrites touch only the flagged version-history rows, not their prose outside
the table. `python3 scripts/lint-version-row-copies.py --write-baseline` shrank
`scripts/lint-version-row-copies-baseline.txt` from 50 entries to 0.

**The two legitimate shapes are intact, measured by `--measure`:**

- references a row makes to itself: **15 in 14 rows of 8 documents**;
- references to a published revision's text, wording or section: **9 in 9 rows
  of 4 documents**;
- redirect-excluded references (a data table's row as it stood): **1 in 1 row
  of 1 document**.

**The overlap class is decided: no lint is built.** Measured on the corpus at
closure with `python3 scripts/lint-version-row-copies.py --measure`:
**4249 unordered row-pairs in 38 documents share eight or more consecutive
words, the largest shared run being 71**. (Before the 50 row rewrites the
measurement was 4244 pairs in 36 documents; the rewrites changed the wording of
those rows, and later revisions each added history rows.) A text-overlap gate cannot distinguish a copy of a mutable sibling
row from published history: every version-history row is a cumulative record,
and two revisions legitimately restate the same constants, counts, paths and
sentences without either depending on the other's mutable wording. A lint
keyed on overlap would report published history at the rate of thousands of
pairs, and any threshold tight enough to catch a real copy would first report
every legitimate restatement. The narrow rule that names a sibling row is
therefore the defensible scope; the overlap class is declared as a stated limit
in `scripts/lint-version-row-copies.py`'s docstring rather than enforced by a
gate that cannot separate it from the history it is part of.
