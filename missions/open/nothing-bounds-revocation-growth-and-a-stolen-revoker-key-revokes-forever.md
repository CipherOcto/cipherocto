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

The per-capability half is **CONFIRMED as of 2026-12-06**, and this mission no
longer needs to wait on the sibling mission to bound anything. The sibling's
substrate probe (`crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs`,
run against the real DDL on the pinned engine) established that the unique index
on `cap_root_hash` **does** refuse a second row, with a structured
`UniqueConstraint` error naming the index. **So one row per capability is
substrate-enforced, and a single capability cannot be flooded.**

What that probe also found is the opposite problem on the _other_ key: a
**PRIMARY KEY collision on `event_id` is not reported at all** and writes a
second row. That does not reopen the per-capability bound — the unique index
still holds it — but the primary key enforces nothing, so **RFC-0957-A2's R11
holds through a different constraint than R11 names**: the content address
covers `cap_root_hash`, so two rows can share an `event_id` only if they also
share a `cap_root_hash`, which the unique index refuses.

**D8 — key rotation.** The revoker's public key travels in the record and is
never rotated out. Terminality means a fraudulent revocation cannot be reversed,
so a stolen revoker key revokes forever. There is no rotation path and no
revocation-of-a-revocation path.

## Scoped against the tree — three things the RFC does not say

**1. A growth bound can only be an ADMISSION control, because retention is
forbidden.** `v002__create_revocation_events.sql` declares `event_id` as the
primary key and `CREATE UNIQUE INDEX idx_unique_revocation_cap ON
revocation_events(cap_root_hash)` — both are **per-capability** constraints, and
neither bounds the number of **distinct** capabilities. There is no row cap and
no rate limit anywhere in `holder_registry.rs`. So D6's "distinct capabilities"
half has no bound of any kind today, in the schema or in the writer.

The table is `APPEND ONLY`, and RFC-0978's R12 makes the substrate refuse
`DELETE`, `TRUNCATE` and `DROP` against it. **So a bound cannot be implemented
as retention, pruning or expiry** — every one of those is a deletion the
substrate refuses, and R13a forbids it independently. The only place a growth
bound can live is **admission**: refusing to write a new revocation once a limit
is reached.

**That has an availability cost the mission must state rather than assume away.**
A revocation that is refused at admission is a capability that stays **active**.
Refusing the hundred-thousandth revocation to bound the table means a genuine
revocation is denied. So the bound is a trade between an unbounded table and a
denial-of-revocation, and which side wins is a policy question — not something
this mission can settle by picking a number. A bound that is not stated together
with what it denies is not a bound, it is a guess.

**This mission's bound is no longer on the critical path of the report sink
(2026-12-06).** Mission `an-unattributed-revocation-has-no-report-sink` needed a
bound on **reports**, and it landed one that does not depend on this mission's:
the report channel bounds what a node **emits** — 64 distinct capabilities
reported individually, the rest counted — and bounding an emission costs
evidence, never a revocation. So the two bounds are independent, and no report
bound waits on an admission bound. What still waits on this mission is the cost
of the report **sweep** (`O(rows)`) and the falsifiability of G1's 30-second
convergence metric, both of which remain open here.

**2. The row is SELF-VERIFYING, so key rotation cannot invalidate a row already
written.** `RevocationEvent::attribution()` (`revocation.rs:197-219`) rebuilds
the record from the row, checks the row's key against the record's content
address, and calls `record.check()`. The signature is verified under
`revoker_pub` **carried in the row itself**, and the record's DID is the one
that key derives. **Nothing consults a current-key registry for the DID.** So
rotating the revoker's key leaves every previously written row verifying and
attributed, and the attribution still names the retired key's DID.

This is not a missing feature that a rotation path would supply. It is a
property of a row that carries its own verifying key.

**3. D8 therefore cannot be fixed inside RFC-0977's current classification, and
the mission must say so.** RFC-0977 classifies a peer's signature verification
as determinism class **A** — "a pure function of the row ... with no clock, no
lookup and no network" (`0977-the-propagation-model.md:802`, and the class-A row
at `:816`). A rotation check requires looking up the DID's **current** key,
which makes verification state-dependent and reclassifies it out of A.

**So a revoker-key rotation path is an RFC-level change to RFC-0977, not a
mission-level one**, and this mission must not promise one it cannot deliver.
What it can do is state the choice precisely: either verification stays a pure
function of the row and a stolen key's revocations are permanently valid and
permanently attributed, or verification gains a lookup and RFC-0977's
determinism guarantee changes. Both halves are real, and the second is a
breaking change to an Accepted RFC's determinism table.

## What this mission must do

1. Specify a **growth bound**: what bounds the number of distinct capabilities
   revoked, the per-peer rate, and the record size. State the bound as a
   requirement with a test, not as an assumption.
2. Specify a **revoker-key rotation** path, and state what happens to revocations
   already written under a retired key. Terminality forbids removing them, so the
   answer must distinguish a fraudulent row from a genuine one, or accept that it
   cannot.
3. **Discharged 2026-12-06.** D6's per-capability half is re-stated here and in
   RFC-0957-A2's D6 row, AC13 and §14: the bound is substrate-enforced, and what
   remains of D6 is growth **across** capabilities.

## Acceptance

- A growth bound exists, is enforced, and has a test that fails without it.
  **It must be an admission bound**, because `APPEND ONLY` plus RFC-0978's R12
  forbids every retention mechanism, and it must state what it denies when it
  refuses a revocation.
- A revoker key can be rotated, and the document states what happens to rows
  written under the retired key. **Scoped: rotation cannot invalidate rows
  already written, because verification uses the key in the row and never looks
  up a current one.** Discharging D8 therefore requires reclassifying RFC-0977's
  class-A verification, which is an RFC change and not this mission's to make.
- D6 and D8 are discharged, or re-recorded with the remaining exposure stated
  rather than assumed away.

## References

- RFC-0957-A2 §3.4 (R11a), §4 (D4, D6, D8), §13, §14
- RFC-0957-A1 — the G1 convergence metric D6 makes unfalsifiable
