---
name: lint-rfc-anchors-cannot-verify-a-reference-with-a-lowercase-word
description: "The anchor linter's capture regex terminates at a space followed by a lowercase letter, so every reference containing a lowercase connector is truncated to its first word and then skipped as a single-token rule id. Measured across the corpus: 17155 multi-word section references exist and 31853 references are never captured at all. A second defect compounds it: a bare numbered reference such as RFC-0858 section 4.1 does not resolve against a full heading, so cross-document numbered references are unverifiable in both directions. The gate cannot fail for either class, and it reported clean on every run that found real dangling references by hand."
metadata:
  node_type: mission
  type: tooling
  created: 2026-12-11T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
---

# Mission `lint-rfc-anchors-cannot-verify-a-reference-with-a-lowercase-word` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-18 by @mmacedoeu. Implemented 2026-12-18.

## RFC

None. This is a defect in `scripts/lint-rfc-anchors.py`, not in an RFC's
normative surface. It is filed against the tooling that the RFC corpus's
cross-reference discipline depends on.

## Dependencies

Missions that must be completed before this one:

- None.

## Acceptance Criteria

- [x] The capture regex in `scripts/lint-rfc-anchors.py` captures a reference
      containing a lowercase connector. A named-file reach test MUST plant a
      dangling multi-word reference in a scratch document and observe the
      linter report it, then remove the plant. A gate that cannot fail is not a
      gate. `scripts/test-lint-rfc-anchors-reach.py` plants a dangling
      multi-word reference whose name contains a lowercase connector, asserts
      the output names `missions/m.md:` and the anchor, removes the plant and
      asserts clean; it is wired into `.github/workflows/lint.yml` and
      `scripts/run-local-checks.sh`.
- [x] The widened capture does not reclassify a reference the linter already
      verifies. The existing baseline is compared before and after, and the
      diff contains only entries the widening explains. The baseline moved
      from 1535 to 1253 entries; 806 lines changed, explained by
      multi-word names now captured (previously truncated to a single token)
      and by line shifts in the 26 RFCs whose version rows were rewritten in
      the same batch.
- [x] A bare numbered reference resolves against a numbered heading, or the
      linter states that it cannot and scopes itself to the references it can
      verify. Silently skipping is not an option: a class of reference the
      linter cannot check MUST be reported as unchecked rather than as clean.
      `NUMBERED_ANCHOR` matches against `heading_names`, so `§4.1` resolves
      when the line cites a project RFC; a numeric anchor on a line citing no
      project RFC is counted unchecked, and the reach test pins both outcomes
      plus failure against an absent heading.
- [x] The linter's summary distinguishes **verified**, **unresolved** and
      **unchecked** reference counts. Collapsing the last two into a pass is
      the defect this mission exists to remove. Every run prints
      `references: verified=… unresolved=… unchecked=…`; unchecked includes
      single-token anchors, unscoped numeric anchors, stray `§` marks and
      anchors no extractor matched.
- [x] A floor assertion exists: the count of references the linter claims to
      have verified MUST be at least the number it verifies today, and MUST
      NOT be satisfied by counting unchecked references as verified.
      `VERIFIED_FLOOR = 14961` (named 8824 + numeric 6137 before widening) is
      enforced on the repository corpus only; fixture corpora set `--root` and
      are exempt. A verified count below the floor returns 1 and says unchecked
      references are not counted.

### Type Coverage

This mission changes a lint script. It defines no RFC type and defers none.

| RFC Type | Implemented By |
| -------- | -------------- |
| —        | —              |

### Implementation Guide

The truncation is in the regex's terminator: it stops at a space followed by a
lowercase letter. Widening it means deciding where a section reference ends,
which is the hard part and the reason this was not a one-line fix. A reference
ends at a lowercase connector **only** when a capitalized word follows it, so
`§Extension over enumeration` is a reference and `§R5 needs a strength` is not.
A closed connector set (`of`, `the`, `and`, `to`, `over`, `not`, `a`, `in`,
`for`, `is`, `by`, `on`, `with`, `as`, `from`, `or`, `at`, `an`) keeps the
capture from swallowing prose.

The measured blast radius is large enough that the widening will surface a new
finding set across the corpus. That set is **debt to record, not a reason to
leave the gate broken**: the baseline exists for exactly this, and it is keyed
on name and site so a new occurrence is not hidden by an old entry.

## Claimant

@mmacedoeu (claimed 2026-12-18)

## Pull Request

#

## Notes

**How this was found.** RFC-0984's anchor-linter run reported clean, and an
audit of every `§` reference in that RFC against real headings found two
dangling references and one naming a section that does not exist. All three were
fixed by hand. The same audit run against RFC-0979, RFC-0984, RFC-0985 and the
configuration-carrier research report reports zero dangling references, which
is the audit this mission would make mechanical.

**What is measured, and what is not.** Two numbers are solid: the corpus
contains 17155 multi-word `§` references, and 31853 references are never
captured by the linter's regex. A count of _dangling_ references among those is
**not** claimed here. An earlier attempt at that count produced a figure that
turned out to be an artifact of an over-greedy reference grammar that swallowed
trailing prose, and it was discarded rather than reported. Producing a
trustworthy dangling count is part of this mission, not a premise of it.

**The second defect is independent.** `known` is built from full heading text,
so a bare `§4.1` does not resolve against a heading that reads
`4.1 Key Derivation Function`. Cross-document numbered references — the most
common reference form in the RFC corpus — are therefore unverifiable even when
the capture reaches them. Fixing the capture alone would leave the gate still
unable to fail for this class.

**Implementation record.** `CONNECTORS` is a closed set (`of`, `the`, `and`,
`to`, `over`, `not`, `a`, `in`, `for`, `is`, `by`, `on`, `with`, `as`, `from`,
`or`, `at`, `an`); a lowercase word stays in a name only as a connector or
directly after one. A short identifier-like token (`A5`, `R5`, `F7`, `W7`)
followed by a connector stays single-token and unchecked, so prose such as
`§A5 is the rule` is not swallowed. Two declared limits: `§C1 and §C2` still
captures only the second anchor because the identifier lookahead sees `C1 and`
and ends the first token; a stray `§` is counted unchecked but is not a
finding. Current corpus run:
`references: verified=15498 unresolved=1297 unchecked=15033`, 1253 findings,
all baselined; `python3 scripts/test-lint-rfc-anchors-reach.py` passes and
`python3 scripts/measure_anchor_lint.py` reports 0 cases that would turn CI
red.
