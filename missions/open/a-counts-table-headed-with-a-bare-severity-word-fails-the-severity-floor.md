---
name: a-counts-table-headed-with-a-bare-severity-word-fails-the-severity-floor
description: "scripts/lint-rfc-0979-claims.py's SEVERITY_CELL matches any table cell holding a bare severity word, so a review artifact's counts table headed | HIGH | MEDIUM | is read as two unanchored findings rows and fails the severity floor. The gate's own docstring says requiring the severity to stand alone in a cell separates a findings table from a changelog that mentions one — but a counts table also has the severity standing alone in a cell, in its header. Found while writing the round-1 artifact for RFC-0983/0984/0985/0979, whose counts table used bare severity words as column headers."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-11T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0979
---

# Mission `a-counts-table-headed-with-a-bare-severity-word-fails-the-severity-floor` v1.0

## The defect

`scripts/lint-rfc-0979-claims.py:208`:

```python
SEVERITY_CELL = re.compile(r"\|\s*(CRITICAL|HIGH|MEDIUM|LOW|INFO)\s*\|")
```

`classify()` (`:722-730`) applies it to **every** line in every finding source
that starts with `|`. It cannot tell a header row from a data row, so a table
headed

```markdown
| RFC | Substantive | HIGH | MEDIUM | Drift | Meta | Sweep | Verdict |
```

produces two matches — `| HIGH |` and `| MEDIUM |` — and the first is graded as
an unanchored HIGH findings row, which fails the severity floor.

## Why it matters

The gate's intent, from its own comment at `:204-207`:

> _the RFC's own version-history rows describe review rounds and legitimately say
> "two HIGH findings", and the gate graded those rows as findings. Requiring the
> severity to stand alone in a cell is what separates a findings table from a
> changelog that mentions one._

The rule works for the changelog case it was written for. It does not work for a
**counts table**, whose headers are severity words by construction. A reviewer
writing a summary table in the ordinary way trips a gate that then reports a
defect in the review rather than in the RFC.

The failure is silent in the useful direction and loud in the wrong one: the gate
reports `FAIL: severity-floor: ... a HIGH row names no symbol and no section`,
naming a table header as though it were a finding. A reviewer reading that can
reasonably conclude the artifact is malformed when it is not.

## The workaround used, and why it is not a fix

The round-1 artifact's counts table headers were changed to
`HIGH count` / `MEDIUM count`. That stops the match and reads fine. It is a
workaround, not a fix: the next reviewer writing a counts table will use bare
severity headers again, because that is the natural way to head one.

## What a fix has to decide

The extractor needs to distinguish a findings table from a counts table. Options,
none chosen here:

1. **Skip separator-adjacent header rows.** A markdown table's header row is the
   line immediately before the `| --- |` separator. Excluding it removes the
   false positive without touching the rule's intent. This is the smallest change
   and is probably right, but it is a behaviour change to a gate whose exit code
   other checks depend on.
2. **Require a data row to have more cells than a severity word.** A real
   findings row carries a finding and an anchor; a counts row carries integers.
3. **Restrict the scan to tables whose header names a severity column** — which is
   what the counts table does too, so this does not separate them.

## Acceptance criteria

- [ ] A counts table headed with bare severity words does not fail the severity
      floor.
- [ ] A genuine unanchored HIGH findings row still fails it.
- [ ] The gate's exit code is unchanged for every case that passed before.
- [ ] A named-file reach test proves the extractor still finds a real HIGH row, so
      a `0` cannot mean the extractor stopped matching.

## Notes

This is the **over-matching** mirror of the two under-matching guard gaps already
filed: `lint-rfc-anchors-cannot-verify-a-reference-with-a-lowercase-word` and the
`lint-rfc-type-refs.py` fenced-code-block scope. The house rule is that a guard
asserts a floor and a named-file reach test; this one over-matches, so its floor
is not the problem — its precision is.

Found while writing
`docs/reviews/2026-12-11-new-drafts-adversarial-review-r1.md`. The artifact was
corrected; the gate was not.
