---
name: 0957-a2-d8-row-still-asserts-the-retention-a2-43-retracts
description: "RFC-0957-a2's A2.43 row retracts the premise that R3's retired epochs are retained in the identity's DID document as verification methods carrying a revoked_at, but the D8 decision row in the same document still asserts that premise as fact and reasons from it to the conclusion that a retired key ceasing to be honoured is not a mechanism this tree lacks. The retraction and the live decision table contradict each other inside an Accepted RFC. The publication route exists through `IDENTITY_PUBLISH_METHOD` and `RegisterHandler::handle_publication`, but no non-test caller constructs a derived method and the resolver node's `write_coordinator` defaults to `None`, so no running node retains a retired epoch and the retention D8 rests on has no running writer, and D8's exposure is worse than A2.42 described it: the revoker's key travels in the record and is never rotated out, and the retention that would have recorded a retirement has no carrier."
metadata:
  node_type: mission
  type: documentation
  created: 2026-12-10T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-a2
    - RFC-0979
---

# Mission `0957-a2-d8-row-still-asserts-the-retention-a2-43-retracts` v1.0

## Status

**Closed 2026-12-18.** RFC-0957-a2 A2.44 corrects the D8 decision row so it
agrees with A2.43 and RFC-0979 v0.23: the row records that `check_key_binding`
refuses a revoked method, that the publication route exists through
`IDENTITY_PUBLISH_METHOD` and `RegisterHandler::handle_publication`, and that
no non-test caller constructs a derived method while the resolver node's
`write_coordinator` defaults to `None`, so no running node retains a retired
epoch. The structural half of A2.42 is preserved unchanged, the Status date
matches the newest version-history row, and the mission's acceptance criteria
are met.

## RFC

RFC-0957-a2 (Economics): Revocation Authority and Revocation Convergence

## Dependencies

Missions that must be completed before this one:

- None. RFC-0979's Q5, Q6 and Q10 are the measurements this mission's
  correction cites, and they are already recorded in that RFC.

## Acceptance Criteria

- [x] The D8 decision row in `rfcs/accepted/economics/0957-a2-revocation-authority-and-convergence.md` no longer asserts R3's retired-epoch retention as an existing mechanism, and states what the tree actually has: `check_key_binding` refuses a revoked method, the publication route exists through `IDENTITY_PUBLISH_METHOD` and `RegisterHandler::handle_publication`, and no non-test caller constructs a derived method while the resolver node's `write_coordinator` defaults to `None`, so no running node retains a retired epoch.
- [x] The row's conclusion is corrected rather than deleted: "a retired key stops being honoured" is a mechanism this tree has once a method is published, but no running node publishes one, so R3's retention has no carrier today, and D8's exposure is worse than A2.42 described it.
- [x] The A2.43 version-history row and the D8 row no longer contradict each other, and a reader arriving at D8 alone is not misled.
- [x] The structural half of A2.42 is preserved unchanged: `RevocationRecord::check` requires the record's DID to be the one its own key derives, so the revoker is the root key.
- [x] RFC-0957-a2's Status date matches the date of its newest version-history row.
- [x] No claim in the amended row asserts a tree fact that RFC-0979's claim gate does not currently confirm.

### Type Coverage

This mission amends prose in an Accepted RFC's adversary analysis. It defines no
RFC type and defers none.

| RFC Type | Implemented By |
| -------- | -------------- |
| —        | —              |

### Implementation Guide

None. The change is a correction to one decision row and one Status line.

## Claimant

Unclaimed

## Pull Request

#

## Notes

**Why this is a mission and not an inline fix.** RFC-0979's review round that
found it graded it **Drift** — a substantive-class falsehood located outside the
RFC under review, in a dependent document. The round's verdict is evidence about
RFC-0979, and a dependent document misstating it is evidence about that
document. Drift is flagged, not edited by the round that found it.

**The finding, as measured.** A2.43 retracts A2.42's premise. The D8 row at
`rfcs/accepted/economics/0957-a2-revocation-authority-and-convergence.md:835`
still asserts that premise as fact and reasons from it. The diff that added
A2.43 touched the Status version and the new history row only.

**What is true, and must survive the correction.** `check_key_binding` does
refuse a revoked verification method, a key absent from the document, and an
identity with no document. `RevocationRecord::check` requires the record's DID
to be the one its own key derives, which makes the revoker the root key. Both
halves of A2.42 that do not depend on retention stand.

**One wording caution.** A2.43 says flatly that no non-test code in the tree
publishes a verification method. RFC-0979's Q5 now records two non-test
write-side `DidDocument` producers (`RegisterRequest::document()` with an empty
method list and `PublishMethodRequest::document()` with one caller-supplied
method), the publication route through `IDENTITY_PUBLISH_METHOD` with no
non-test caller constructing a derived method or an operator-supplied write
coordinator, and two producers outside the workspace at
`experiments/octo-auth-spike/src/bin/ext_wallet.rs` and
`experiments/octo-auth-spike/src/lib.rs` (gitignored and untracked). The
operative conclusion is unaffected — no running node publishes a method or
retains a retired epoch — but a correction to an Accepted RFC should state the
qualification the Accepted RFC it cites keeps.

**Not in scope.** Amending RFC-0957-a2's authority rules, resolving RFC-0979's
Q1, Q4, Q7 or Q8, or changing what D8 concludes about revocation. This mission
corrects one row's factual premise and nothing else.
