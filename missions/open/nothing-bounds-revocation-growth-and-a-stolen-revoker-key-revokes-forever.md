---
name: nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever
description: "RFC-0957-A2's D6 and D8 are open gaps the accepted amendment records rather than argues away. Nothing bounds the number of distinct capabilities revoked, the per-peer rate or the record size, so a peer's registry grows without limit and G1's 30-second convergence metric stops being falsifiable. Separately, the revoker's key travels in the record and is never rotated out, so a stolen revoker key revokes forever with no revocation-of-a-revocation path. Created by RFC-0957-A2's Condition 2."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
---

# Mission `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** when that RFC was accepted on
2026-12-06. D6 and D8 are both recorded as open gaps with no defence today.

## The gap

Two separate exposures, both recorded as open because a bound nobody has
specified is not a bound.

**D6 — growth.** Nothing bounds the number of **distinct** capabilities revoked,
the per-peer rate, or the record size. A peer's registry therefore grows without
limit, and RFC-0957-A1's G1 metric — convergence within 30 seconds — stops being
falsifiable while growth is unbounded, because a peer that cannot keep up cannot
be distinguished from a peer that is not converging.

The per-capability half is **also unconfirmed**, which is why this mission must
read the sibling mission
`revoke-does-not-follow-f2-1-and-the-substrate-may-not-enforce-uniqueness`
before it bounds anything: R11a requires at most one row per capability, but
in-tree evidence says the substrate's `execute` may never return `Err` on a
collision. If that holds, a single capability can be flooded too, and a bound
that assumes the per-capability half is enforced would be a bound on the wrong
thing.

**D8 — key rotation.** The revoker's public key travels in the record and is
never rotated out. Terminality means a fraudulent revocation cannot be reversed,
so a stolen revoker key revokes forever. There is no rotation path and no
revocation-of-a-revocation path.

## What this mission must do

1. Specify a **growth bound**: what bounds the number of distinct capabilities
   revoked, the per-peer rate, and the record size. State the bound as a
   requirement with a test, not as an assumption.
2. Specify a **revoker-key rotation** path, and state what happens to revocations
   already written under a retired key. Terminality forbids removing them, so the
   answer must distinguish a fraudulent row from a genuine one, or accept that it
   cannot.
3. Re-state D6's per-capability half against whatever the sibling mission settles
   about substrate enforcement.

## Acceptance

- A growth bound exists, is enforced, and has a test that fails without it.
- A revoker key can be rotated, and the document states what happens to rows
  written under the retired key.
- D6 and D8 are discharged, or re-recorded with the remaining exposure stated
  rather than assumed away.

## References

- RFC-0957-A2 §3.4 (R11a), §4 (D4, D6, D8), §13, §14
- RFC-0957-A1 — the G1 convergence metric D6 makes unfalsifiable
