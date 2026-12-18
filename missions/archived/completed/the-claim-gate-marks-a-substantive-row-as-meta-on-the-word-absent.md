---
name: the-claim-gate-marks-a-substantive-row-as-meta-on-the-word-absent
description: "CLOSED — fixed in scripts/lint-rfc-0979-claims.py. Every META_SIGNATURES and SWEEP_SIGNATURES entry now matches a phrase that states the claim (for example 'missing required section', 'sections are absent', 'BLUEPRINT requires', 'author field'), not a bare word such as absent, blueprint, template, checklist, conformance, promotion, prose, wording, author or formatting. A Substantive row using those words ordinarily is counted. A named-file reach test in scripts/test-lint-rfc-0979-claims-reach.py plants both a Substantive HIGH row containing 'absent' and a genuine meta HIGH row claiming a missing required section, proving the classification is counted in one direction and still reachable in the other. Original finding: scripts/lint-rfc-0979-claims.py's META_SIGNATURES carried a bare \\babsent\\b pattern, so any findings row whose prose contained the word 'absent' was graded meta and excluded from the severity counts — including a genuine HIGH Substantive row. The same over-broad shape appeared in \\bblueprint\\b, \\btemplate\\b and \\bchecklist\\b. Found while grading round 1 of the RFC-0983/0984/0985/0979 review, where C-8's wording 'are absent from RFC-0858 §4.1's table' silently demoted a HIGH row out of the counted set."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-11T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0979
---

# Mission `the-claim-gate-marks-a-substantive-row-as-meta-on-the-word-absent` v1.0

## Status

**Closed 2026-12-18.** Fixed by re-deriving the META and SWEEP signatures as
phrases that state the claim rather than bare vocabulary, and by reading the
severity only from a findings table's `Severity` column. The reach test
`scripts/test-lint-rfc-0979-claims-reach.py` proves a Substantive HIGH row
containing `absent` is counted and a genuine meta HIGH row is still excluded.

## The defect

`scripts/lint-rfc-0979-claims.py:169-190` defines `META_SIGNATURES`, and the
third entry is:

```python
(r"\babsent\b", "absent section"),
```

It is applied by `classify()` (`:722-730`) to the **whole row text**, not to a
cell, so any findings row whose prose happens to contain the word `absent` is
classified meta. `severity_floor()` (`:762-769`) then excludes it from the
counted set and **fails the gate**:

```
FAIL: severity-floor: ...: a HIGH row is meta (absent section): | C-8 | Substantive | HIGH | ...
```

## Why it matters

BLUEPRINT's floor is that _"Sweep and Meta are never CRITICAL and never HIGH"_.
That floor is load-bearing: it stops a round inflating its own severity by
reclassifying housekeeping. But a signature that matches on an ordinary English
word makes the floor fire on a **genuine HIGH Substantive finding**, and the
consequence is worse than a false alarm:

- The row is moved out of `counted`, so a summary reading
  `0 CRITICAL and 7 HIGH counted` **under-reports** the round's real HIGH count.
- A reviewer who does not read the exclusion line believes the round is less
  severe than it is.
- The natural response is to reword the finding until the gate stops complaining,
  which means the artifact's wording is being chosen by a regex rather than by
  what the finding says.

The last one is what happened here: C-8's text was rewritten twice to avoid
`conformance` and then `absent`, ending at _"are not in RFC-0858 §4.1's table"_ —
which reads fine, but only because a regex stopped objecting.

## The sibling signatures

The same over-broad shape is present in the neighbouring entries:

| Pattern         | Label                 | What else it matches                                              |
| --------------- | --------------------- | ----------------------------------------------------------------- |
| `\babsent\b`    | absent section        | "an absent record", "absent from the table", "the absent field"   |
| `\bblueprint\b` | BLUEPRINT conformance | a finding that cites BLUEPRINT as the authority for a requirement |
| `\btemplate\b`  | template conformance  | "the template's field", "a template row"                          |
| `\bchecklist\b` | checklist conformance | a finding that names the Consistency Checklist it violates        |

The last three are less likely to fire but share the defect: they match a word,
not a claim that the row is about process conformance.

## What a fix has to decide

The signature should match a **claim that a row is about process conformance**,
not a word that appears in one. Narrowing `\babsent\b` to
`\bsections? (?:is|are) absent\b` — already present as the entry above it —
would cover the intended case. Whether the other three need the same treatment is
the decision this mission owns.

## Acceptance criteria

- [x] A HIGH Substantive row containing the word `absent` is counted, not excluded.
- [x] A HIGH row that genuinely claims a missing required section is still excluded
      and still fails.
- [x] A named-file reach test proves the meta classifier still fires on a real meta
      row, so a `0` cannot mean the classifier stopped matching.
- [x] The four signatures are re-derived from the claims they are meant to catch
      rather than from vocabulary.

## Notes

Same guard-precision family as
`a-counts-table-headed-with-a-bare-severity-word-fails-the-severity-floor`,
`lint-rfc-anchors-cannot-verify-a-reference-with-a-lowercase-word` and the
`lint-rfc-type-refs.py` fenced-code-block scope. Two of those under-match; this
one over-matches, and over-matching on a severity floor is the more dangerous
direction because it silently lowers a reported count.

Found while grading `docs/reviews/2026-12-11-new-drafts-adversarial-review-r1.md`.
The artifact's wording was corrected; the gate was not.
