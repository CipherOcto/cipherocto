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

Claimed 2026-12-18 by @mmacedoeu.

## RFC

None. This is a defect in `scripts/lint-rfc-anchors.py`, not in an RFC's
normative surface. It is filed against the tooling that the RFC corpus's
cross-reference discipline depends on.

## Dependencies

Missions that must be completed before this one:

- None.

## Acceptance Criteria

- [ ] The capture regex in `scripts/lint-rfc-anchors.py` captures a reference
      containing a lowercase connector. A named-file reach test MUST plant a
      dangling multi-word reference in a scratch document and observe the
      linter report it, then remove the plant. A gate that cannot fail is not a
      gate.
- [ ] The widened capture does not reclassify a reference the linter already
      verifies. The existing baseline is compared before and after, and the
      diff contains only entries the widening explains.
- [ ] A bare numbered reference resolves against a numbered heading, or the
      linter states that it cannot and scopes itself to the references it can
      verify. Silently skipping is not an option: a class of reference the
      linter cannot check MUST be reported as unchecked rather than as clean.
- [ ] The linter's summary distinguishes **verified**, **unresolved** and
      **unchecked** reference counts. Collapsing the last two into a pass is
      the defect this mission exists to remove.
- [ ] A floor assertion exists: the count of references the linter claims to
      have verified MUST be at least the number it verifies today, and MUST
      NOT be satisfied by counting unchecked references as verified.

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
