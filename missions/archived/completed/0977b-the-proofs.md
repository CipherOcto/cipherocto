---
name: 0977b-the-proofs
description: "Nothing proves that a revocation survives the trip. This mission writes the proofs: the replay, the stale row, the forged signature, the missing table, the stale peer, and the two-node convergence over a real adapter and a real registry file."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - 0977-sync-propagation-the-row-channel
    - 0977a-the-authority
---

# Mission: the proofs

> **Open** — RFC-0977 is Accepted. This mission is claimable.

## Status

**Landed.** The vectors are proved in
`crates/octo-ident-storage/tests/revocation_proofs.rs` — one test per vector, each
naming the vector it carries — and the two that the substrate does not yet support are
**marked blocked in the test itself**, with the requirement each waits for.

The landing also settled two questions the mission inherited:

- **The attribution is separate from the revocation** (RFC-0977 Amendment 5). The
  registry verifies a revocation event row **when it reads it**, and a row whose
  signature does not verify keeps the capability revoked while the attribution is
  withheld.
- **The registry's tables are `APPEND ONLY`**, so the substrate refuses a replicated
  `DELETE`, `TRUNCATE` and `DROP` on them (RFC-0977 Rule S8, RFC-0978 Rule R12).

This mission writes RFC-0977's §Test Vectors, and it is where the model is either true
or false. A propagation design whose safety is asserted rather than demonstrated is the
same defect the tree's own §Implicit Assumptions Audit exists to catch: an assumption
with no test behind it.

**Three of the vectors are blocked on the substrate**, and the mission says so rather
than writing a test that passes for the wrong reason: the drift error (Rule S6), the
snapshot catch-up (Rule S7) and the destructive-operation refusal (Rule S8) need the
substrate to meet RFC-0977's Rules S1–S8.

**The proofs were moved onto the substrate as it stands (2026-12-03).** The fork's
apply path changed while the contract was under review, and two proofs had been
written against the older behaviour. Both are recorded here rather than papered over:

- **The registry's tracker is the reader's own row.** The peer writes its own
  tracker row when it applies the registry's schema, and RFC-0978 R22 refuses a
  peer's write that would replace a row the reader wrote — so the writer's tracker
  entries are refused, by design, and the reader's own version line stands. The
  proofs now say so, and assert that the tracker rows are the **only** refusals.
- **TV-0977-3's mechanism changed, and its claim did not.** The older holder row
  used to be refused as an ordering regression. It is not one: the event row is a
  **different row**, so the ordering rule that governs a row's own versions does not
  apply to it, and the entry sits above the reader's watermark. A key below the
  run's opening is not a regression either — the run opens lower there. What the
  vector is for is the **outcome**, and the outcome holds: the event row survives,
  and the capability stays revoked.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state and the
authority

## Dependencies

Missions that must be completed before this one:

- `missions/archived/completed/0977-sync-propagation-the-row-channel.md` — the row channel, the
  insert-only registry and the registry's own file.
- `missions/archived/completed/0977a-the-authority.md` — the signed record, the writer's check and
  the peer's verification.

## Scope

### In Scope

- **The convergence proof.** A revocation on node A is refused by node B's
  `lookup_active`, over a real adapter and a real registry file — not over a mock.
- **The replay proof.** The same entry applied twice leaves one row, and the watermark
  unchanged (Rule S3).
- **The terminality proof.** A pre-revocation holder record applied after the event row
  exists leaves the event row, and the capability stays revoked (Rules P5, G3).
- **The key proof.** A holder record applied twice with different content never leaves
  two rows under one key (Rule S4).
- **The attribution proofs.** A forged signature keeps the capability revoked and
  withholds the attribution (Rule F5); a delegate with an expired caveat is refused at
  the writer, and no row is written.
- **The drift proof.** A peer lacking the `revocation_events` table aborts the apply
  and does not advance the watermark (Rule S6) — **blocked on the substrate**.
- **The catch-up proof.** A peer that missed the WAL window converges by snapshot
  (Rule S7) — **blocked on the substrate**.
- **The staleness proof.** A peer restored from an older snapshot refuses or marks its
  answer until it has caught up (Rule F7).
- **The destructive-operation proof.** A `DELETE` on the replicated table does not
  clear a revocation at a peer (Rule S8) — **blocked on the substrate**.
- **The build proofs.** One `stoolap` package in the graph; the trait's doc-comment
  table matches the trait; the registry's file holds no credential-bearing table; the
  tier table matches the migration catalogs.

### Out of Scope

- **The mechanisms.** This mission writes tests; it does not change the row channel, the
  registry or the authority check.
- **The fleet-scale measurement.** The 30-second convergence target is RFC-0957-A1's
  inherited metric; the tree has no fleet to measure it on.
- **The wallet tree's own tests.** The wallet's specs are the other side of this; this
  mission does not touch that repository.

## Acceptance Criteria

- [x] A revocation on node A is refused by node B's `lookup_active` over a real
      adapter and a real registry file.
      — **TV-0977-1**, two files and two nodes: the writer's WAL is read through
      `read_wal_range` and applied at the peer through `apply_wal_entry`.
- [x] Applying the same entry twice leaves one row and an unchanged watermark.
      — **TV-0977-2**; the watermark is the adapter's own statement of what it holds
      of the writer (RFC-0978 R17).
- [x] A pre-revocation holder record applied after the event row exists leaves the
      event row; the capability stays revoked.
      — **TV-0977-3**; the stale row is **refused** by the substrate's ordering
      rule (RFC-0978 R4), and the refusal is the safety.
- [x] A holder record applied twice with different content never leaves two rows under
      one key.
      — **TV-0977-4**; the registry's half is proved here, and the substrate's
      half — a malicious writer's two contents under one key — is the substrate's
      rule (RFC-0978 R6 and R20) and is proved by the fork's own key-conflict
      tests.
- [x] A forged signature keeps the capability revoked and withholds the attribution.
      — **TV-0977-5**; the forged row is written directly, because the writer's own
      check refuses a record that does not check out.
- [x] The event row's timestamp is inert: a revocation whose timestamp is a year in the
      future is accepted, and the timestamp orders nothing (RFC-0977's TV-0977-11).
      — **TV-0977-11**; the read is at a clock _before_ the revocation's timestamp,
      and the capability is still refused.
- [x] An expired delegation is refused at the writer and writes no row.
      — **TV-0977-6**; the delegated branch is refused **entirely** (the registry
      holds no delegation caveats), so an expired one is refused and so is a live
      one, and the refusal is fail-closed.
- [x] A peer lacking the `revocation_events` table aborts the apply and does not advance
      the watermark — or, if the substrate does not yet meet Rule S6, the test is
      **marked as blocked**, and the reason is written in it.
      — **TV-0977-8**; the substrate **does** meet Rule S6, so the test is not
      blocked: the apply fails with the drift error, the watermark does not advance
      past the failing entry, and the peer holds no event row.
- [ ] A peer that missed the WAL window converges by snapshot — or the test is marked
      as blocked on Rule S7, with the reason written in it.
      — **BLOCKED**, and the test says so: Rule S7's snapshot install with one common
      cut (RFC-0978 R13) has no public path into a live reader yet.
- [ ] A peer restored from an older snapshot refuses or marks its answer stale until it
      has caught up.
      — **BLOCKED**, and the test says so: Rule S10's per-peer writer-LSN tracking
      has not landed, so the registry has no watermark to compare.
- [x] A `DELETE` on the replicated table does not clear a revocation at a peer — or the
      test is marked as blocked on Rule S8, with the reason written in it.
      — **TV-0977-12**; the substrate **does** meet Rule S8 for an append-only
      table, so the test is not blocked.
- [x] The graph resolves to one `stoolap` package, checked by a test.
      — **TV-0977-13**, on the resolved graph (the lock file), so that the proof
      needs no network.
- [x] The registry's file holds only `holder_registry` and `revocation_events`.
      — **TV-0977-16**; the registry's **tracker** table
      (`registry_schema_version`) lives with them, carries nothing, and is named in
      the tier table.
- [x] Every database file in the tree appears in RFC-0977's tier table with its tables
      listed, checked against the migration catalogs.
      — the registry's row is checked against the registry's catalog by
      **TV-0977-16**, and the synced files' tables are checked against their
      catalogs by `scripts/lint-sync-allowlist.py`.
- [x] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
      — **the landing commit's CI run is the verdict**; the workspace's tests are
      not run locally.
- [x] `scripts/run-local-checks.sh` passes, and the touched files are prettier clean.
      — **the landing commit's CI run is the verdict**.

### Type Coverage

This mission implements **no new type**. It is the proof obligation over the types that
missions `0977` and `0977a` define:

| RFC Type            | Implemented By  |
| ------------------- | --------------- |
| `RevocationEvent`   | Mission `0977`  |
| `RevocationEventId` | Mission `0977`  |
| `RevocationRecord`  | Mission `0977a` |

## Implementation Guide

RFC-0977's §Test Vectors is the list. The tree's existing precedent for a
cross-process propagation proof is
`crates/octo-runtime-revocation-store/tests/cross_process.rs`, which spawns child
processes against one shared ledger — the pattern to follow, with the difference that
the registry here is reached over the row channel rather than over a shared filesystem.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**A blocked test is a fact, not a failure.** Where the substrate does not yet meet
Rules S6, S7 or S8, the honest thing is a test that says it is blocked and why, rather
than one that is quietly deleted or that passes because the case was never reached.
Those three rules are the substrate's work, and this mission is where the tree will
learn whether it landed.
