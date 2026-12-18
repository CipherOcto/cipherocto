---
name: the-status-sync-gate-cannot-read-bold-status-lines-and-widening-it-is-not-safe-yet
description: "lint_status_vh_sync.sh reads only a ## Status block. 43 files carry a bold **Status:** line and 5 of them name a version there while the block names none, so those documents are unverifiable by the gate. Widening it was implemented, measured and reverted: it raised coverage from 89 to 94 comparable files and produced two findings, one of which is a false positive caused by another document's version named in prose."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-08T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0980
---

# Mission `the-status-sync-gate-cannot-read-bold-status-lines-and-widening-it-is-not-safe-yet`

## Status

**Closed 2026-12-18 — option 1 applied and mutation-checked.**

`scripts/lint_status_vh_sync.sh` now accepts a bold `**Status:**` line only when
it is unambiguous: no `RFC-NNNN` reference on the line and exactly one version
token on the line. `rfcs/draft/process/0003-deterministic-execution-standard.md`
is admitted (CHECKED 97 to 98 on the corpus); RFC-0862p-a's multi-document line
and the other multi-token or RFC-referencing lines stay `NO_STATUS_VERSION`
rather than being guessed. The rule is mutation-checked by
`status_vh/bold-status-unambiguous` in `scripts/mutation-verify-doc-guards.sh`,
which asserts a clean bold line is compared, the RFC-0862p-a shape is declined
without a false positive, and a planted mismatch reports
`OUT_OF_SYNC_STATUS_OLDER`. RFC-0206-v34's non-monotonic Version History is
recorded as knowingly non-monotonic in the document and in
`scripts/lint-version-history-order-baseline.txt`.

## The finding

`scripts/lint_status_vh_sync.sh` extracts a document's version from a
`## Status` block. RFC-0862 states its status as a bold `**Status:**` line with
no heading, so the gate reports `NO_STATUS_VERSION` for it and compares
nothing.

## A correction to an earlier claim

An earlier commit message stated that "159 of the 260 files it scans are in
that state". **That figure was wrong**, and the difference matters:

- 43 files carry a bold `**Status:**` line, not 159.
- Only **5** of those name a version there while the `## Status` block names
  none. Those 5 are the real coverage gap.
- The remaining `NO_STATUS_VERSION` population is mostly documents whose
  Status line genuinely names no version (`Accepted`, `Draft`), so there is
  nothing to compare. The gate is right to skip them.

A second suspected gap was also disproved by running the gate rather than
reading it. `Accepted (v23)` and `Accepted (v31)` are **integer** versions, and
the gate's token regex `v[0-9]+(?:\.[0-9]+)*` reads them correctly — verified by
running the gate on `rfcs/accepted/economics/0903-B1-schema-amendments.md`
alone, which reported `CHECKED=1 IN_SYNC=1`. The dotted-only pattern that
suggested a blind spot was in a throwaway probe script, not in the gate.

## What widening it actually does

A bold-Status fallback was implemented and run over the whole corpus:

| Measure           | Before | After |
| ----------------- | ------ | ----- |
| CHECKED           | 89     | 94    |
| NO_STATUS_VERSION | 160    | 155   |
| Findings          | 0      | 2     |

So it buys 5 newly comparable documents and costs 2 findings. It was reverted
because one of those 2 is a **false positive the widening itself created**.

## Why it was reverted

**`rfcs/draft/networking/0862p-a-writer-election-bootstrap.md` — false
positive.** Its Status line reads:

> `Draft (2026-09-18)` — patch-split stub created per RFC-0011-h
> §Substrate-Faithful disambiguator convention; **v1.4.0** amendment content
> remains merged in base RFC-0862

The `v1.4.0` belongs to the **base** RFC-0862, named in prose. The document's
own version is `0.1.0`, its only Version History row. The gate's existing
exclusion drops a token immediately preceded by an RFC number (`RFC-0012-v2`),
which does not cover a version mentioned in a sentence _about_ another
document. The gate would therefore fail on a document that is correct.

**`rfcs/accepted/process/0206-v34-value-transfer-canonicalization.md` — real
ambiguity, not a gate bug.** Its Version History is jumbled:

```
v3.4  2026-08-24
v3.5  2026-08-22
v3.4  2026-08-22
v3.1  2026-08-22
v3.2  2026-08-22
v3.3  2026-08-22
v3.0  2026-08-22
v3.3  2026-08-22
```

The `v3.5` row is dated **earlier** than the `v3.4` row above it, and `v3.3`
appears twice. Which row is authoritative is a judgement about that document's
history, not something a regex can decide.

## The decision to make

Widening is not blocked on effort, it is blocked on a rule. A regex cannot
tell "this document's version" from "a version this document mentions in
prose", and the corpus does both. Options:

1. **Require the document to state its version unambiguously.** A bold Status
   line whose only version token is the document's own — no second token, no
   RFC reference in the same sentence — is accepted. This is narrow and
   probably admits only RFC-0862 among the 5.
2. **Treat a bold Status line as comparable only when the Version History's
   latest row agrees.** Circular — it would make the gate agree with whatever
   the table says, which is the thing it exists to check.
3. **Leave the gate narrow and record the gap.** The gate already reports its
   own coverage (`COVERAGE=34%`), so the limit is visible rather than hidden.

Option 1 is the honest one. It needs a rule for "unambiguous", and that rule
should be mutation-checked in both directions.

## Acceptance criteria

- [x] A rule distinguishes a document's own version from a version mentioned
      in prose about another document: no `RFC-NNNN` reference and exactly one
      version token line.
- [x] The rule is mutation-checked by `status_vh/bold-status-unambiguous`: it
      fails on a planted Status/VH mismatch and declines the `0862p-a` shape.
- [x] `0206-v34`'s Version History ordering is recorded as knowingly
      non-monotonic in the document and in the ordering baseline.
- [x] `CHECKED` rises (97 to 98 on the current corpus) and the gate stays green.

## Notes

The useful outcome here is the measurement, not the patch. Two claims that
looked like gate defects turned out to be artifacts of a throwaway probe
script, and one real widening turned out to introduce a false positive. All
three were settled by running the gate rather than reasoning about it.
