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

> **Deferred (2026-11-29) — pending RFC-0977's acceptance.** Move to `missions/open/`
> when RFC-0977 is Accepted.

## Status

**Deferred.** RFC-0977 is not yet Accepted. This mission needs both other missions:
the proofs are about a row channel and a registry, and neither exists without them.

This mission writes RFC-0977's §Test Vectors, and it is where the model is either true
or false. A propagation design whose safety is asserted rather than demonstrated is the
same defect the tree's own §Implicit Assumptions Audit exists to catch: an assumption
with no test behind it.

**Three of the vectors are blocked on the substrate**, and the mission says so rather
than writing a test that passes for the wrong reason: the drift error (Rule S6), the
snapshot catch-up (Rule S7) and the destructive-operation refusal (Rule S8) need the
substrate to meet RFC-0977's Rules S1–S8.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state and the
authority

## Dependencies

Missions that must be completed before this one:

- `missions/deferred/0977-sync-propagation-the-row-channel.md` — the row channel, the
  insert-only registry and the registry's own file.
- `missions/deferred/0977a-the-authority.md` — the signed record, the writer's check and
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

- [ ] A revocation on node A is refused by node B's `lookup_active` over a real
      adapter and a real registry file.
- [ ] Applying the same entry twice leaves one row and an unchanged watermark.
- [ ] A pre-revocation holder record applied after the event row exists leaves the
      event row; the capability stays revoked.
- [ ] A holder record applied twice with different content never leaves two rows under
      one key.
- [ ] A forged signature keeps the capability revoked and withholds the attribution.
- [ ] The event row's timestamp is inert: a revocation whose timestamp is a year in the
      future is accepted, and the timestamp orders nothing (RFC-0977's TV-0977-11).
- [ ] An expired delegation is refused at the writer and writes no row.
- [ ] A peer lacking the `revocation_events` table aborts the apply and does not advance
      the watermark — or, if the substrate does not yet meet Rule S6, the test is
      **marked as blocked**, and the reason is written in it.
- [ ] A peer that missed the WAL window converges by snapshot — or the test is marked
      as blocked on Rule S7, with the reason written in it.
- [ ] A peer restored from an older snapshot refuses or marks its answer stale until it
      has caught up.
- [ ] A `DELETE` on the replicated table does not clear a revocation at a peer — or the
      test is marked as blocked on Rule S8, with the reason written in it.
- [ ] The graph resolves to one `stoolap` package, checked by a test.
- [ ] The registry's file holds only `holder_registry` and `revocation_events`.
- [ ] Every database file in the tree appears in RFC-0977's tier table with its tables
      listed, checked against the migration catalogs.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] `scripts/run-local-checks.sh` passes, and the touched files are prettier clean.

### Type Coverage

This mission implements **no new type**. It is the proof obligation over the types that
missions `0977` and `0977a` define:

| RFC Type           | Implemented By            |
| ------------------ | ------------------------- |
| `RevocationEvent`  | Mission `0977`            |
| `RevocationEventId`| Mission `0977`            |
| `RevocationRecord` | Mission `0977a`           |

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
