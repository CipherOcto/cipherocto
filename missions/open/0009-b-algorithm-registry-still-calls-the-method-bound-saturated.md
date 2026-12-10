---
name: 0009-b-algorithm-registry-still-calls-the-method-bound-saturated
description: "A claimed mission asserts the superseded saturation framing as a tree state: that the verification-method bound is now exactly saturated with zero headroom and that two methods is the whole design, with no distinction between the dual-format design's intent and what the tree actually writes. RFC-0979's Q6 was corrected to state that the saturation is the constant's doc-comment rationale rather than a measured state, and that no non-test code writes any verification method, so an identity in the tree today uses none of the bound and has two free slots. The mission is claimed, so this is flagged rather than edited."
metadata:
  node_type: mission
  type: documentation
  created: 2026-12-10T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0979
---

# Mission `0009-b-algorithm-registry-still-calls-the-method-bound-saturated` v1.0

## Status

Open

## RFC

RFC-0979 (Networking): Operational Key Derivation From a Root Identity Key

## Dependencies

Missions that must be completed before this one:

- None. The correction this mission carries is already in RFC-0979's Q6.

## Acceptance Criteria

- [ ] `missions/claimed/0009-b-algorithm-registry.md` no longer asserts that the verification-method bound is "exactly saturated with zero headroom" as a statement about the tree.
- [ ] The phrase "two methods is the whole design" is either restated as the dual-format design's intent or removed.
- [ ] The mission distinguishes intent from state, as RFC-0979's Q6 does: the design is intended to occupy both slots, and no non-test code writes any verification method today.
- [ ] No change is made to the mission's claim status, claimant, or normative surface by this mission's own author.

### Type Coverage

This mission corrects derived prose in a claimed mission. It defines no RFC type
and defers none.

| RFC Type | Implemented By |
| -------- | -------------- |
| —        | —              |

### Implementation Guide

None.

## Claimant

Unclaimed

## Pull Request

#

## Notes

**Why this is flagged rather than fixed.** `missions/claimed/0009-b-algorithm-registry.md`
is **claimed**. Editing another claim's normative surface is not an agent's
call: the correct action is to measure and record, which is what this mission
does. Whoever holds the claim, or a maintainer, decides whether to fold the
correction in.

**Measured, so the correction does not have to be re-derived.**

- `MAX_VERIFICATION_METHODS = 2` (`crates/octo-ident/src/rich_document.rs`).
- The constant's doc comment states the saturation as the dual-format design's
  rationale, and was reworded in RFC-0979's round-5 response to say so
  explicitly.
- No non-test code in the tree writes any verification method. RFC-0979's claim
  gate asserts this mechanically as `no-non-test-method-publisher`, with a
  named reach file so the zero is not vacuous.
- `DidDocument` keeps the root `public_key` in its own field
  (`crates/octo-ident/src/registry.rs`), so both slots are available to
  operational methods.

**Not in scope.** Changing what mission `0009-b` concludes about the algorithm
registry, or its claim. This mission corrects one factual framing.
