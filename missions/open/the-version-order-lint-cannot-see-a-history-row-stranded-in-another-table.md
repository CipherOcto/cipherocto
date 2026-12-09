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

## Resolution record

Recorded 2026-12-14. The mission stays open: its lifecycle is human-initiated.

### The chosen detection

Implemented in `scripts/lint-version-history-order.py` as `stranded_rows`,
reported by the same run and therefore by the same CI step — `.github/workflows/lint.yml`
invokes the script with no arguments. It carries its own baseline.

A row is reported as stranded when **all** of these hold:

1. it lies outside the line span `history_table` reads, so the existing bound is
   unchanged and is still the only definition of the history table;
2. its first cell is a version;
3. its second cell is an ISO date;
4. its version is **greater than every version the document's own history
   records** — a stranded row is history the history table does not have;
5. and at least one witness says the first cell is a version rather than an
   ordinal: the containing table's header row has a version as its own first
   cell, **or** the version's leading component equals the leading component of
   the history's highest version.

The two witnesses are a union. Each alone reports nothing on the corpus, so the
union does too; each alone catches all four stranded rows in RFC-0977's pre-fix
state.

### Why the candidates lose, each measured

- **Shape alone** — 1462 rows outside a history table carry a version cell and an
  ISO date cell. Not zero.
- **Candidate 1, the appendix-region bound** — measures **0** on the corpus and
  fires on the pre-fix state, so it does not lose on precision. It loses on
  coverage: the identical stranded row is invisible to it under
  `## Comparison With The Prior Model` and under
  `## Design Alternatives Considered`, and visible to the chosen rule under all
  three headings. It encodes where RFC-0977's stray rows happened to land, not
  what makes a row history — which is the shape of the defect this mission was
  opened for.
- **Candidate 2, the Status version must appear in the history** —
  `scripts/lint_status_vh_sync.sh` reports `COVERAGE=34%`: 159 of 260 files
  carry no Status version and 12 carry dated rows with no version column. A gate
  that cannot read two-thirds of the corpus cannot fail there, and it would
  duplicate a check that already runs.
- **Candidate 3, the mixed table** — 195 tables in the corpus hold at least one
  shaped row and at least one unshaped row. Not zero.

### The gate can fail

RFC-0977's pre-fix state is commit `e9d49daaf^`, copied into a fixture root:

```bash
git show e9d49daaf^:rfcs/accepted/networking/0977-the-propagation-model.md \
  > /tmp/fixture-0977/rfcs/accepted/networking/0977-the-propagation-model.md
python3 scripts/lint-version-history-order.py --root /tmp/fixture-0977
```

```text
scanned: 1 RFC file(s); 1 carry a Version History
non-monotonic Version History table(s): 0
baselined: 0 of 0 finding(s); stale baseline entries: 0
stranded history row(s) outside a history table: 1
baselined: 0 of 1 finding(s); stale baseline entries: 0

NEW history row(s) stranded outside a Version History table:
  rfcs/accepted/networking/0977-the-propagation-model.md
      line 1550: v0.14
      line 1551: v0.15
      line 1552: v0.17
      line 1553: v0.16
```

Exit status 1. The four rows are the stranded ones, and `0.17` before `0.16` is
the disorder the order check exists to catch — while that same run reports
`non-monotonic Version History table(s): 0`, which is the blind spot itself.

### The corpus reports nothing, and the order check is unchanged

```text
scanned: 260 RFC file(s); 205 carry a Version History
non-monotonic Version History table(s): 6
baselined: 6 of 6 finding(s); stale baseline entries: 0
stranded history row(s) outside a history table: 0
baselined: 0 of 0 finding(s); stale baseline entries: 0
```

Exit status 0, identical to the pre-change run of the same script on the same
corpus. No stranded baseline file is committed: a missing baseline reads as
empty, so the first stranded row in any RFC fails the run.

### Each part of the rule is load-bearing

| Mutation                             | Pre-fix fixture | Corpus |
| ------------------------------------ | --------------- | ------ |
| none (as implemented)                | 4 rows, exit 1  | 0      |
| `stranded_rows` disabled             | 0 rows, exit 0  | 0      |
| condition 4 dropped                  | 4 rows, exit 1  | 22     |
| both witnesses dropped               | 7 rows, exit 1  | 3      |
| version-keyed-header witness dropped | 4 rows, exit 1  | 0      |
| continuity witness dropped           | 4 rows, exit 1  | 0      |

The disabled row is the status quo: the fixture exits 0, which is the defect.
The two dropped-witness rows are the review-round table in RFC-0977 — `| 1 |`,
`| 2 |`, `| 3 |` dated 2026-11-29 under a `| Round | Date | Outcome |` header.

### Behaviour pinned on synthetic documents

| Case                                                              | Result   |
| ----------------------------------------------------------------- | -------- |
| stranded row under a prose header, numbering continues            | reported |
| stranded row under a version-keyed header, across a major version | reported |
| stranded row inside a blockquoted table, numbering continues      | reported |
| stranded row under a prose header **and** across a major version  | silent   |
| review-round table under a `Round` header                         | silent   |
| a row inside the history table                                    | silent   |
| a row whose second cell is not an ISO date                        | silent   |

### What it does not catch

The fourth row of that table is the price of zero false positives: a stranded
row that both sits under a non-version header and crosses a major version
boundary (`0.9` to `1.0`) is not reported. It is stated rather than hidden, and
the blockquote case is covered because the check strips blockquote markers —
measured as making no difference to the corpus today.

### Not done here

`lint-markdown-tables`' blind spot on blockquoted tables is unchanged. This
mission does not own that lint.
