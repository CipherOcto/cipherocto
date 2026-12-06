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

## DECIDED 2026-12-06 — the fix lives in the pinned fork, and this tree reports what it cannot refuse

**1. Where the fix lives: the fork.** The enforcement is the substrate's — the
replicated apply resolves a primary-key conflict by the ordering rule and does
not consult a unique index. The registry cannot refuse the second row, because
**the substrate has already installed it** by the time any registry code runs;
the only post-apply seam is the observer this session added, and an observer runs
after the apply by construction. A reader-side refusal would need the row's
`cap_root_hash` **before** the apply, and the session deliberately does not parse
an entry's bytes — that is RFC-0978's R15 design, not an oversight. So the
refusal this mission's acceptance asks for is **out of this tree**: it is a
change to `CipherOcto/stoolap@feat/blockchain-sql#a8f1fd74`, which is a pinned
dependency this repository does not own.

**2. What this tree does instead: it refuses to be silent.** The sweep now runs a
second pass that names every capability holding more than one revocation row,
under its own bounded target
`octo_ident_storage::duplicate_revocation` — a separate channel, because a bound
violation is a different condition with a different cause and a different fix,
and an operator filtering one must not silently receive the other. The capability
stays **revoked**: presence is the read predicate, and two rows answer revoked
exactly as one does.

**3. A substrate quirk the detection had to work around, measured rather than
assumed.** `GROUP BY cap_root_hash` returns the real counts — a capability with
two rows reports `2` — but the same query with `HAVING COUNT(*) > 1` returns **no
rows at all**. The planner appears to trust the unique index on `cap_root_hash`,
which is precisely the index the replicated apply does not enforce, so the clause
filters away the very rows the pass exists to find. The count is therefore read
in Rust. **Anyone writing a similar check against this substrate should know that
`HAVING` over a column with a unique index cannot be trusted.**

**4. What is still unmet.** A refusal with a key-conflict cause (item 2 of the
acceptance) does not exist, because nothing in this tree can refuse a row the
substrate installed. The attribution ambiguity is untouched: `revocation_event`
still reads one of the two rows and no rule says which, and this mission does not
invent one.

## What this mission must do

1. **Decide where the fix lives.** — **Decided 2026-12-06: the fork.** See above.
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
  one row, and still answers the capability revoked. **Not met, and not
  reachable from this tree** — the row is installed by the substrate before any
  registry code runs.
- The refusal's cause is distinguishable from every other apply refusal. **Not
  met**, for the same reason.
- **The violation is no longer silent (met 2026-12-06).** A peer holding two rows
  names the capability through the bounded duplicate channel, still answers the
  capability revoked, and reports it once per capability. The gate
  `a_peer_holding_two_rows_for_one_capability_reports_the_bound_violation` is
  mutation-checked, and the pinning gate above still passes — the defect it pins
  is not fixed, only made visible.
- RFC-0978's R6 and R22 rows in §What has landed say what the apply path
  enforces, in the terms this mission settles.

## Out of scope

- **F2.1's reuse at the writer**, which is implemented as of 2026-12-06 and is
  owned by `revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse`.
- **A malicious writer forging rows**, which is RFC-0978's R6 and R20 and needs
  the fork's own tests; this mission is about a conflict the substrate can see
  and does not act on.
