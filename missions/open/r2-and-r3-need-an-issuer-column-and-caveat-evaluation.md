---
name: r2-and-r3-need-an-issuer-column-and-caveat-evaluation
description: "RFC-0957-A2's R2 (issuer) and R3 (delegate) authority branches are unevaluable, so R4a refuses them outright and R1 is the only working revoke path. The registry holds no issuer column and evaluates no delegation caveat, so an issuer cannot revoke a capability it minted. This mission adds the issuer column and the caveat evaluation R2 and R3 need, and discharges D3's availability cost. Created by RFC-0957-A2's Condition 2 on its acceptance."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0957-A1
---

# Mission `r2-and-r3-need-an-issuer-column-and-caveat-evaluation` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** when that RFC was accepted on
2026-12-06. This is not a defect found in review; it is work the accepted
amendment names as owed.

## The gap

RFC-0957-A2's R2 lets an **issuer** revoke a capability it minted, and R3 lets a
**delegate** revoke one its delegation covers. Neither branch can be evaluated
today: the registry holds no issuer column, and it evaluates no delegation
caveat. R4a therefore makes both branches **refuse** — an unevaluable branch
MUST refuse rather than accept, because accepting one would accept every revoke.

The cost is recorded as **D3**: R1 is left as the only revoke path, so a stolen
**holder** key is a permanent registry-wide weapon with no compensating issuer
path. That is the same exposure as D8, reached from the other side.

## What this mission must do

1. Add the **issuer** column the registry needs to evaluate R2, and state what
   it holds and who may write it. D9 records that holder-row provenance is not
   constrained by this amendment, so the issuer column's provenance needs the
   same scrutiny: an attacker who can insert a holder row with an issuer of their
   choosing would be authorised by R2 to revoke that capability.
2. Implement **caveat evaluation** for R3 against the `RevocationAuthority`
   caveat that mission `the-delegate-caveat-and-its-discriminator-are-not-written`
   creates. That mission owns the variant and its discriminator; this one owns
   evaluating it.
3. Decide what R4a does once R2 and R3 are evaluable. R4a's refusal is a
   consequence of unevaluability, not a permanent design choice, and the rule
   must say which branch it still refuses and why.
4. Address **D7** at the same time: no wall clock enters the apply path or the
   read predicate today, and R3's `expires_at_unix_ms` needs one. D7 records
   that the writer's clock-skew tolerance is unspecified the moment R3 lands, and
   RFC-0977 keeps every clock out of the apply path. The expiry check must
   therefore be stated as a **writer-side precondition**, not a peer-side apply
   decision, or determinism breaks.

## Acceptance

- R2 evaluates: an issuer can revoke a capability it minted, and cannot revoke
  one it did not.
- R3 evaluates: a delegate can revoke only what its caveat covers, and an
  expired delegation is refused.
- R4a states which branches still refuse, and why.
- D3 and D7 are discharged or re-recorded with the remaining exposure stated.
- The expiry evaluation does not put a wall clock in the peer's apply path or
  read predicate.

## References

- RFC-0957-A2 §3.1 (R1–R4a), §4 (D3, D7, D9), §5 (AC3), §10 Condition 2
- RFC-0957-A1 — the holder registry this amends
- RFC-0977 — the determinism requirements that keep clocks out of the apply path
