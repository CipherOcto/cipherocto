---
name: 0977b-convergence-and-terminality-proofs
description: "Two channels carrying one fact are only safe if they converge, and nothing in the tree proves that they do. This mission writes the proofs: the notice and the row in both orders, the stale row that must not clear a tombstone, the forged notice that must not revoke anything, and the wallet node's call site."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - 0977-sync-propagation-the-row-channel
    - 0977a-notice-channel-and-the-peer-set
---

# Mission `0977b-convergence-and-terminality-proofs`

> **Open — blocked on RFC-0977's promotion to Accepted, and on missions `0977` and
> `0977a`.**

## Status

**Open.** RFC-0977 is a Draft (v0.1, 2026-11-29). This mission needs both other
missions: the proofs are about a row channel and a notice channel, and neither exists
without them.

This mission writes the **test vectors** RFC-0977 §Test Vectors names, and it is where
the model is either true or false. A two-channel model whose convergence is asserted
rather than demonstrated is the same defect the tree already found in the tree's
own §Implicit Assumptions Audit: an assumption with no test behind it.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state, the notice
carries the authority

## Dependencies

Missions that must be completed before this one:

- `missions/open/0977-sync-propagation-the-row-channel.md` — the row channel and the
  tombstone.
- `missions/open/0977a-notice-channel-and-the-peer-set.md` — the notice channel and the
  peer set.

## Scope

### In Scope

- **The convergence proof.** The state after applying the notice and the row equals the
  state after applying the row alone — in **both** orders (RFC-0977's Rules C1–C3,
  TV-0977-2 and TV-0977-3).
- **The terminality proofs.** The stale pre-revocation row does not clear a tombstone
  (TV-0977-4); a stale active holder record does not clear one (TV-0977-9); the notice
  never clears one (TV-0977-9).
- **The attribution proofs.** The forged signature (TV-0977-5), the expired delegation
  (TV-0977-6), the unknown capability (TV-0977-7), the duplicate notice (TV-0977-8).
- **The catch-up proofs.** The offline peer converges by the WAL range (TV-0977-1) and by
  the snapshot (TV-0977-10, TV-0977-11), and the tombstone is present in both.
- **The clock proof.** A notice whose timestamp is a year in the future changes nothing
  (TV-0977-12) — the timestamp orders nothing.
- **The authentication proof.** The peer that cannot authenticate against the mission key
  is not served (TV-0977-13).
- **The build proofs.** One `stoolap` package in the graph (TV-0977-14); the trait's
  doc-comment table matches the trait (TV-0977-15).
- **The wallet node's call site.** RFC-0957-A2's Rule R16: a node that holds a registry
  and serves requests against it invokes the sync — and the invocation is exercised here,
  against a real sync, so that it is not a call to a stub.

### Out of Scope

- **The mechanisms.** This mission writes tests and the call site; it does not change the
  row channel or the notice channel.
- **The 30-second convergence measurement at scale.** The convergence is measured in the
  test; the fleet-scale measurement is an operator concern, and this tree has no fleet.
- **The wallet tree's own tests.** The wallet's specs are the other side of this; this
  mission does not touch that repository.

## Acceptance Criteria

- [ ] The convergence equality holds in both orders, and the test asserts the **states**
      are equal — not that the tombstone count happens to match.
- [ ] A pre-revocation holder row applied after the tombstone exists leaves the
      tombstone in place, and the capability stays revoked.
- [ ] A stale active holder record gossiped to a peer holding the tombstone leaves the
      tombstone in place.
- [ ] A forged signature, an expired delegation, and an unknown capability each leave
      the capability **active** and write no tombstone.
- [ ] A duplicate notice changes nothing the second time.
- [ ] The offline peer converges by the WAL range and by the snapshot, and holds the
      tombstone in both cases.
- [ ] A notice whose timestamp is a year in the future is accepted and changes nothing
      but the tombstone's timestamp.
- [ ] A peer that cannot authenticate against the mission key is not served.
- [ ] The wallet node's call site invokes the sync, and the test exercises it against a
      real sync rather than a stub.
- [ ] The graph resolves to one `stoolap` package, checked by a test.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] The eight lint gates pass, and the touched files are prettier clean.

### Type Coverage

| RFC Type | Implemented By                      | Notes                                             |
| -------- | ----------------------------------- | ------------------------------------------------- |
| —        | This mission implements no new type | it proves the types the other two missions define |

The RFC's types are accounted for in `0977` and `0977a`; this mission is the proof
obligation over both.

## Implementation Guide

RFC-0977 §Test Vectors is the list. The tree's existing precedent for a cross-process
propagation proof is `crates/octo-runtime-revocation-store/tests/cross_process.rs`, which
spawns child processes against one shared ledger — the pattern to follow, with the
difference that the ledger here is reached over the sync rather than over a shared
filesystem.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**A note on what TV-0977-10 and TV-0977-11 need.** The snapshot catch-up path is
RFC-0862's Phase 2, which the tree has not implemented — the per-table snapshot indexer
is its own mission there. If that mission has not landed, these two vectors are the
honest way to find out: they will fail, and the failure will say that the catch-up path
does not exist yet, which is a fact worth having written down before the deployment
question is asked.
