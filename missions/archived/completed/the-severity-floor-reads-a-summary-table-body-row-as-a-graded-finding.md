---
name: the-severity-floor-reads-a-summary-table-body-row-as-a-graded-finding
description: "CLOSED — fixed in scripts/lint-rfc-0979-claims.py. The severity floor now parses markdown tables and grades only body rows of a table whose header carries a Severity column, reading the severity from that cell. Header rows, counts tables, lens-verdict tables and deduplication tables are not findings, so a summary body row holding a bare severity word neither fails the floor nor inflates the count. A named-file reach test in scripts/test-lint-rfc-0979-claims-reach.py plants a deduplication body row and a counts header and asserts neither is graded; when the round-1 and round-2 review artifacts are present it measures 0 CRITICAL and 10 HIGH counted, not 18, and reports the measurement as null when they are absent. Original finding: scripts/lint-rfc-0979-claims.py's SEVERITY_CELL matched a bare severity word in ANY table row, not only a header, so a deduplication table that recorded 'lens B graded this MEDIUM, lens D graded it HIGH' was read as an unanchored HIGH findings row and failed the severity floor. The filed header-row mission covered the counts-table-header case but not this one. Found while writing the round-2 artifact."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-11T00:00:00.000Z
  v: "1.0"
  normative_surface: none
  depends_on:
    - RFC-0979
---

# Mission `the-severity-floor-reads-a-summary-table-body-row-as-a-graded-finding` v1.0

## Status

**Closed 2026-12-18.** Fixed by parsing markdown tables in
`scripts/lint-rfc-0979-claims.py`: only body rows of a table whose header names
a `Severity` column are graded, and the severity is read from that column. Both
the header variant and the summary-body-row variant are covered by the reach
test `scripts/test-lint-rfc-0979-claims-reach.py`.

## The defect

`scripts/lint-rfc-0979-claims.py:208`:

```python
SEVERITY_CELL = re.compile(r"\|\s*(CRITICAL|HIGH|MEDIUM|LOW|INFO)\s*\|")
```

`classify()` (`:722-730`) applies it to **every** line in every finding source
that starts with `|`. It cannot tell a header row from a data row, and it cannot
tell a findings row from a summary row.

The mission
`a-counts-table-headed-with-a-bare-severity-word-fails-the-severity-floor`
already covers the **header** case: a counts table headed `| HIGH | MEDIUM |`.
This mission covers the **body-row** case, which that mission does not: a table
whose data cells hold a bare severity word because the table is _about_
severities.

The round-2 artifact's deduplication table is exactly that. It records where two
lenses graded the same finding differently:

```markdown
| Merged ID  | Lens B      | Lens D    | Severity taken | Note                                          |
| ---------- | ----------- | --------- | -------------- | --------------------------------------------- |
| R2-0985-06 | S-07 MEDIUM | M-02 HIGH | **HIGH**       | Lens D graded the duplicate subsection higher |
```

The `| M-02 HIGH |` cell matches `SEVERITY_CELL`. The gate grades the row as an
unanchored HIGH findings row and fails the severity floor.

## Why it matters

Measured on the round-2 artifact:

| Quantity     | Real value                           | Gate's value |
| ------------ | ------------------------------------ | ------------ |
| Graded rows  | 46 (34 Substantive + 12 non-counted) | **89**       |
| HIGH counted | 10                                   | **18**       |

The gate over-counts by 8 HIGH rows and 43 rows in total, because it reads the
lens-verdict table and the deduplication table as findings tables.

This is worse than the under-matching direction. An under-matching guard reports
a number smaller than the truth and is caught by a floor assertion. This
over-matching guard reports a number **80% larger** than the truth, which is
quotable: a reader citing the gate's output would state a round produced 18 HIGH
findings when it produced 10.

## The relationship to the two filed missions

Three variants of the same `SEVERITY_CELL` over-match now exist:

1. **Counts-table header** — filed as
   `a-counts-table-headed-with-a-bare-severity-word-fails-the-severity-floor`.
2. **Summary-table body row** — this mission.
3. **`META_SIGNATURES` bare word** — filed as
   `the-claim-gate-marks-a-substantive-row-as-meta-on-the-word-absent`, which is
   a different mechanism (signature matching, not severity-cell matching) but the
   same family and the same direction.

A fourth, measured by the round-2 conformance lens but not yet filed, is that
`META_SIGNATURES` and the sweep signatures carry at least twelve words beyond
the four the filed mission names — `\bconformance\b`, `\bcompliance\b`,
`\bpromotion\b`, `\bprocess defect\b`, `\bprose\b`, `\bwording\b`, `\bauthor\b`,
`\bformat(?:ting|ted)?\b`, `\bfile:line\b`, `\bline[- ]number\b` — and that
**eight of nine** ordinary phrasings of a genuine HIGH Substantive row fail the
gate. That is a separate mission; this one is scoped to the severity cell.

## What a fix has to decide

The extractor needs to know which table it is reading. Options, none chosen
here:

1. **Require an anchor in the same row.** A real findings row names a symbol or
   a §section — that is what the gate already asserts when it reports "names no
   symbol and no section". Applying that requirement _before_ grading the row
   would drop both summary-table variants without touching the rule's intent.
   Smallest change; also fixes the header case.
2. **Scope the scan to tables whose header carries an ID column.** A findings
   table has one; a counts or dedup table does not.
3. **Skip separator-adjacent header rows only.** Fixes the header case, does not
   fix this one.

Option 1 is the one that covers both filed variants at once, but it changes
which rows the gate grades, and other checks may depend on that.

## Acceptance criteria

- [x] A summary table whose body rows carry bare severity words does not fail
      the severity floor.
- [x] A genuine unanchored HIGH findings row still fails it.
- [x] A counts table headed with bare severity words does not fail it (the
      already-filed header case, closed by the same change or by a separate one).
- [x] The gate's exit code is unchanged for every case that passed before.
- [x] A named-file reach test proves the extractor still finds a real HIGH row,
      so a `0` cannot mean the extractor stopped matching.
- [x] A named-file reach test proves the extractor's count on the round-2
      artifact is 10 HIGH, not 18, so the fix is measured against a known
      artifact rather than asserted.

## Notes

The house rule is that a guard asserts a floor and a named-file reach test.
This guard's floor is fine — it is its precision that is wrong, in the
direction that inflates a quotable number.

The round-2 artifact was **not** reworded to make the gate pass. Round 1's
artifact had its counts-table headers renamed to `HIGH count` / `MEDIUM count`
for that purpose, and the filed mission records that the practice must stop.
Rewording a findings artifact until a regex goes quiet is not verification.

Found while writing `docs/reviews/2026-12-11-new-drafts-adversarial-review-r2.md`.
The artifact records the gate's behaviour on itself; the gate was not changed.
