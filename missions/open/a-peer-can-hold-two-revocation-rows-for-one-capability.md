---
name: a-peer-can-hold-two-revocation-rows-for-one-capability
description: "The per-capability bound on revocation events holds at the writer and does not hold at a peer. Two writers revoking the same capability at different instants produce two event rows that differ in event_id and agree on cap_root_hash, and the replicated apply installs the second with no cause reported, so a peer holds two revocation rows for one capability. The substrate enforces a primary-key conflict on the apply path and not a unique-index one. No capability is revived, because the read predicate is presence-only, but the bound, the attribution read and R11a's peer-side key-conflict cause are all unmet. Found while implementing RFC-0977 Rule F2.1's reuse."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0977
    - RFC-0978
---

# Mission `a-peer-can-hold-two-revocation-rows-for-one-capability` v1.0

## Status

Open. Created 2026-12-06, while implementing RFC-0977 Rule F2.1's reuse at the
writer. **The gate that found it is in the tree**:
`a_peer_holds_two_revocation_rows_for_one_capability_when_two_writers_revoke`
in `crates/octo-ident-storage/tests/revocation_proofs.rs` pins today's
behaviour, and it is written to **fail** the day the substrate starts enforcing
the index.

## The gap

`revocation_events` declares `UNIQUE (cap_root_hash)` — one revocation event per
capability. At the **writer** that bound is real: `revoke()` writes through
`execute`, the substrate reports the collision as a structured
`UniqueConstraint` naming `idx_unique_revocation_cap`, and the writer refuses
the second row.

At a **peer** it is not. The replicated apply enforces a **primary-key**
conflict and not a **unique-index** one:

- B's `holder_registry` row collides with A's on the primary key and is refused
  — `WalAppendFail { reason: "the entry for table 'holder_registry' conflicts
with an existing row: the entry's key (…) and the installed version's key (…)
are not orderable" }`;
- B's `revocation_events` row differs in `event_id` — the primary key — and
  agrees on `cap_root_hash`, and **it is installed**. The peer then holds two
  revocation rows for one capability, and no cause is reported.

This is the case RFC-0957-A2's R11a names: "at a peer, a key conflict is
reported, not silent", with **key conflict** among the distinguishable causes
RFC-0978's Rule R9 requires. Neither the report nor the refusal exists.

## What it does and does not break

**No capability is revived.** `is_revoked` is presence-only (RFC-0977 Rule F6),
so two rows still answer revoked, and the test asserts it. The exposure is:

- **the per-capability bound is not a bound at a peer**, so D6's "a single
  capability cannot be flooded" is true at the writer and false at a peer — a
  peer that receives many writers' revocations of one capability grows without
  limit;
- **the attribution is ambiguous**: `revocation_event` reads one of the two
  rows, and which one is not stated by any rule;
- **R11a's peer-side cause is unimplemented**, which is the half that
  RFC-0957-A2's AC8 needs and the writer's reuse cannot supply.

## What this mission must do

1. **Decide where the fix lives.** The enforcement is the substrate's: the
   replicated apply resolves a primary-key conflict by the ordering rule and
   does not consult a unique index. Either the fork enforces unique indexes on
   the apply path, or the tree states a rule that a reader must refuse a second
   row for a capability it already holds. **The two are not equivalent** — the
   first is a substrate guarantee every table gets, the second is a registry
   policy that a second registry table would have to restate — and this mission
   must say which one it is, and why.
2. **Name the cause.** Whatever refuses must report a **key conflict**
   distinguishable from a missing entry, an inapplicable entry and an
   unverifiable one (RFC-0978's R9, R27, R26).
3. **Say what the reader does with the row it already holds.** A refusal must
   leave the first row standing and the capability revoked; the test asserts
   both today and must keep asserting them after the fix.
4. **Keep the gate honest.** The gate in the tree pins the defect. When the fix
   lands, the gate must be rewritten to assert the refusal, and the rewrite
   must be mutation-checked — a refusal path that cannot be observed to fail is
   not a refusal.
5. **Scope the documents.** RFC-0957-A2's D4, D5, D6 and AC8, and RFC-0977's
   Rule F2.1, say the per-capability bound is substrate-enforced. That is true
   at the writer and false at a peer, and the scoping is done as of this
   mission's creation.

## Acceptance

- A peer that receives a second, different revocation event row for a
  capability it already holds **refuses it with a key-conflict cause**, holds
  one row, and still answers the capability revoked.
- The refusal's cause is distinguishable from every other apply refusal.
- The tree's gate asserts the refusal and is mutation-checked.
- RFC-0978's R6 and R22 rows in §What has landed say what the apply path
  enforces, in the terms this mission settles.

## Out of scope

- **F2.1's reuse at the writer**, which is implemented as of 2026-12-06 and is
  owned by `revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse`.
- **A malicious writer forging rows**, which is RFC-0978's R6 and R20 and needs
  the fork's own tests; this mission is about a conflict the substrate can see
  and does not act on.
