---
title: Round-2 recurrence analysis — the loop is not converging, and why
date: 2026-12-11
branch: next
round: 2
---

# Round-2 recurrence analysis

**Date:** 2026-12-11
**Question:** are round 2's Substantive findings recurring ones, or new ones?
**Answer: recurring, and structurally so. The loop is not converging.**

## The numbers

| Round | Deduplicated Substantive | HIGH |
| --- | --- | --- |
| 1 | 30 | 8 |
| 2 | **34** | **10** |

Round 2 found **more** Substantive findings than round 1. A converging loop
shrinks. This one grew.

## Closure of round 1, measured across the four lenses

| Status | Count | Findings |
| --- | --- | --- |
| Closed | 24 | C-2, C-3, C-5, C-6, C-7, C-8, C-9, M-1, M-3, M-4, M-7, M-9, M-11, M-13, M-14, M-16, M-17, M-18, M-20, M-21, M-22, D-5, D-6, D-7 |
| **Partial** | **10** | C-1, C-4, M-2, M-5, M-6, M-8, M-10, M-12, M-15, M-19 |
| **Not closed** | **4** | D-1, D-2, D-3, D-4 |

**14 of 38 round-1 findings — 37% — did not close.** Each partial or open
finding generated round-2 findings.

## The mechanism, measured

The recurrence is not a coincidence of wording. It has a single cause, and it is
measurable: **a claim is asserted at several sites across several documents, and
a fix pass corrects one site per claim.**

Eight load-bearing claims, and the sites that still assert the superseded state:

| Claim | Authoritative source | Stale sites | Documents |
| --- | --- | --- | --- |
| `VerificationMethod` carries `derivation` | `rich_document.rs:274-311` | 3 | RFC-0983 |
| `revoked_at`'s unit is an epoch index | RFC-0979 §R3, `rich_document.rs:258-273` | 3 | RFC-0979, RFC-0983 |
| "every precedent refuses" is withdrawn | RFC-0985 §C11.1 | 2 | RFC-0984, RFC-0985 |
| A genesis omitting a regime is unrepresentable | RFC-0985 §C11.3 | 2 | RFC-0984 |
| `ChainId` row-keying is an implementation property | RFC-0985 §Implicit Assumptions | 1 | RFC-0984 |
| `register_in_chain` is the enforcement body | RFC-0983 §W4.1 | 2 | RFC-0984 |
| `BindingRegime` has one spelling | RFC-0984 §Selection | 2 | RFC-0985 |
| `PayloadKind`'s band matches its cited sources | `octo-scope/src/lib.rs:71-72` | 1 | RFC-0985 |

**16 stale sites across 8 claims, spanning all four RFCs.**

Round 1 corrected one site per claim — roughly 8 sites. Round 2 found the
other 16. Round 3 would find the sites round 2's fixes leave behind, because
nothing in the method checks whether a claim was swept or merely touched.

## Why the review method cannot fix this

The review lenses are working. They found the stale sites, cited them at
file:line, and three lenses independently converged on the same D-1..D-4
classification ruling. The review is not the bottleneck.

The bottleneck is that **a finding is the wrong unit of work**. A finding names
one site. The defect is a claim with N sites. Fixing per finding guarantees the
next round finds the next site — which is exactly what round 2 measured.

Repeating the round-1 method for a third time would be predicted, not hoped, to
produce a similar count.

## The adaptation

Two changes, both made before the round-2 fix pass rather than after it:

### 1. A sweep-completeness guard — `scripts/lint-claim-sweeps.py`

A claim registry naming, for each load-bearing claim, its authoritative source
and the phrasing that asserts the superseded state. The guard scans the RFC
corpus and fails while any stale site survives. **A fix pass is complete when
this exits 0**, which is a property no review round could previously establish.

House rules honoured, and each one cost something to get right:

- **A guard that cannot fail is not a gate.** The registry is non-empty and
  every entry carries a live pattern.
- **An unmeasured metric is `null`, never `0`.** The reach test refuses to
  report a clean corpus unless it first proves the scanner matches a known
  probe.
- **A guard that cannot read a path reports rather than passes.** An unreadable
  file is exit 2, not a silent skip.

Two precision defects were found and fixed while building it — both instances
of the class this guard exists to catch:

- **Over-match.** The first draft flagged 27 sites, including four false
  positives: RFC-0985's own authoritative "unrepresentable" statement, a
  RFC-0983 table cell that names *both* write methods, a legitimate
  cross-reference to RFC-0984's spelling, and review artifacts that quote the
  stale text as a record. Fixed with per-claim `not_context` exemptions and by
  scoping the default scan to `rfcs/**`.
- **Under-match.** The first draft was line-based, so it silently missed both
  precedent claims, which wrap across a line break at `0984:827-828` and
  `0985:1440-1441`. Fixed with a span-2 window, and the reach test now probes
  **both** a single-line and a wrapped assertion — a guard that cannot see the
  wrapped form would report a clean corpus while a real stale site survives.
- **Double-count.** The span-2 window matched at both start positions of one
  wrapped assertion, reporting 25 sites for 16 real ones. Fixed with a
  consecutive-line suppression. Over-counting is quotable, which makes it worse
  than under-counting.

Final measured state: **16 stale sites across 8 claims, exit 1, both reach tests
passing.**

### 2. Claim-driven fixing, not finding-driven

The round-2 fix pass sweeps each claim across **every** site in **every**
document in one change, and the guard proves the sweep is complete. The unit of
work moves from the finding to the claim.

## A limitation found while using it

The guard matches **phrasing, not meaning**. A claim restated in different words
escapes a pattern written from the first site, and that is not hypothetical — it
happened during the round-2 fix pass.

R2-0984-07 named two sites asserting that `ChainId` keys the registry's rows.
The sweep corrected the site whose phrasing the guard matched (`0984:508-509`,
"`ChainId` already key the registry's rows"). The second site, the §Implicit
Assumptions Audit row, asserted the same claim in other words — "`octo-ident`'s
chain namespacing is already the row key, which is what makes a chain a usable
root" — and the guard reported it clean. It was found by reading the audit table,
not by the guard.

The fix was two-part, and both halves matter:

1. The site was corrected to carry the trait-default caveat, which is the
   load-bearing part of the finding.
2. The phrasing was **registered in the guard**, so the next restatement of that
   claim in those words is caught.

**What this means for the adaptation.** The guard raises the floor — it makes a
known claim's known phrasings sweepable and provable, which no review round could
previously establish. It does not close the class. A claim nobody registered, or
a registered claim restated in unregistered words, still escapes. The registry is
a floor, not a proof of completeness, and the review lenses remain the mechanism
that finds new claims.

The registry grew from 8 claims to 10 during this pass for exactly this reason:
the `ScopeKind` band (asserted at five sites across two RFCs) and the
`DecisionType` discriminants were both unregistered claims that a future change
could have missed.

## What this does not claim

- It does not claim the guard covers every load-bearing claim. Eight are
  registered, derived from round 2's findings. A claim nobody noticed is still
  unregistered, and an unregistered claim is not swept.
- It does not make the review lenses redundant. The guard detects *known*
  claims' stale phrasings; the lenses find claims nobody registered.
- It does not fix the three filed gate missions. Those concern
  `lint-rfc-0979-claims.py`'s severity floor, which is a different guard.

## The honest read

Round 1 → round 2 went 30 → 34. Under the round-1 method, round 3 was
predictable. Under the adapted method the recurrence driver is removed, but
round 3 may still find genuinely new defects — that is what a review is for. The
test of the adaptation is not that round 3 returns PASS; it is that round 3's
findings are **not** stale restatements of claims round 2 already corrected.

`scripts/lint-claim-sweeps.py` exiting 0 is the necessary condition. It is not
the sufficient one.
