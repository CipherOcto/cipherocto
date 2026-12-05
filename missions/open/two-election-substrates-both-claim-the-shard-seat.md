---
name: two-election-substrates-both-claim-the-shard-seat
description: "The shard writer seat is claimed by two live election substrates that are not wired to each other. octo-coordinator-types carries the role-agnostic election core (ScopeId, ScopeKind::SHARD, CandidateSet, ElectionTally, root authority, reputation-weighted election). octo-sync/src/substrate carries RFC-0862's writer election, which is sealed with the comment 'Sealed (per docs/architecture/design-principles.md §No parallel abstractions): only the substrate crate can implement' and owns ShardKey, WriterIdentity, OperatorId, GovernanceAttestation and the WAL persistence traits. Neither references the other. The seal cites the very principle the two of them violate together."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0855p-b
    - RFC-0862
    - RFC-0978
---

# Mission `two-election-substrates-both-claim-the-shard-seat` v1.0

## Status

Open. This is what the "coordinator persistence owner" blocker turned out to
be. It is not a missing crate, and building one would have made it worse.

## The finding

Two election substrates are live, and both claim the same seat.

**`octo-coordinator-types`** carries the role-agnostic election core:
`ScopeId`, `ScopeKind` (whose canonical kinds are `MISSION`, `DOMAIN`,
`SHARD`), `CandidateSet`, `ElectionTally`, `ElectionBallot`, root authority,
and the reputation-weighted election.

**`octo-sync/src/substrate/`** carries RFC-0862's writer election:
`ShardKey`, `WriterNodeId`, `OperatorId`, `WriterIdentity`,
`GovernanceAttestation`, `NonceRecord`, a sealed `WriterElection` trait, and
the WAL persistence traits `WalWriter`, `WalReader`, `WalNonceScanner` and
`WalAppender`.

Neither references the other. `ScopeKind::SHARD` and `ShardKey` describe the
same seat, and the tree's staleness gate already speaks in RFC-0862's terms —
`own_writer`, `WriterIdentity`, "the named writer's own tip".

### The seal cites the principle the pair violates

`octo-sync/src/substrate/state.rs` seals the writer-election trait with:

> Sealed (per `docs/architecture/design-principles.md` §No parallel
> abstractions): only the substrate crate can implement.

The seal is there because a parallel implementation would be a defect. Two
substrates that each elect a holder for the same seat, with no wiring between
them, is that defect at the level above the seal: the seal prevents a second
_implementation_ of RFC-0862's trait, and nothing prevents a second _election_
for RFC-0862's seat.

### Persistence for the shard seat already exists

The blocker was framed as "there is no persistence owner crate for coordinator
state". For the shard seat that is not true. `octo-sync` already declares
`WalWriter`, `WalReader`, `WalNonceScanner` and `WalAppender`, and
`governance.rs` documents the WAL entry types — `NonceRecord` is entry type
`0x10`, and the `NonceTracker` replays them on init.

The gap there is not the trait. It is that `InMemoryWal` backed by
`Arc<Cluster>` is the only implementation, and `Cluster` is an in-memory
`HashMap` under a `parking_lot::Mutex` that documents itself as the test
harness.

### Neither substrate has a production caller for its election

`octo-sync` **is** used in production by `octo-network` — through
`octo_sync::slash`, `session`, `dgp_bridge`, `envelope`, `identity` and
`config`. It is **never** used through `octo_sync::substrate`. The
writer-election, bootstrap, drain and cluster surfaces are reached only from
`octo-sync`'s own tests.

`octo-coordinator-types` has no production caller either: every non-test use is
a Layer C re-export shim or a CLI path whose ballot writes are documented
`AdapterUnwired`.

So both substrates elect a holder that nothing consumes, and the seat the
staleness gate needs — who is the writer, and is this node behind it — is
produced by neither.

## Why it matters

The staleness gate's production freshness source is the binding: which node
holds the writer seat for a scope. Two substrates that can each produce a
different answer for that seat, with no relationship between them, means the
gate has no single source to consume — and whichever one is wired first becomes
canonical by accident rather than by decision.

It also means the tree's own layering rule has already been decided in one
direction and not applied. RFC-0855p-b's own text says "The same lifecycle
machinery is intended to specialize for the `DomainCoordinator` role", and
RFC-0855p-c reuses it. The intended shape is one shared core with
specializations above it. Today there is a shared core **and** a parallel
sealed substrate.

## What must be decided

1. **Which substrate is canonical for the shard writer seat.** Not "which one
   is better" — which one the tree builds on, so the other becomes a
   specialization or is retired.
2. **Whether `ScopeKind::SHARD` stays in the role-agnostic core.** If
   RFC-0862's substrate stands alone, the core claiming `SHARD` is the
   duplication. If the core is canonical, RFC-0862's `ShardKey`-keyed election
   is a specialization that should be expressed over `ScopeId`, and its seal
   should be revisited — a seal that prevents the substrate from being
   implemented on top of the shared core is a seal against the layering the
   tree intends.
3. **Whether the WAL traits are the persistence contract for election state.**
   They already exist, they are already the shard seat's persistence, and
   `InMemoryWal` is the only implementation. If they are, the missing work is an
   adapter over the replicated store, not a new owner crate.
4. **What a consumer does when the two disagree**, until one is retired. The
   honest interim answer is that the gate must not consume a binding from
   either until this is decided — which means the gate keeps failing **open**,
   as it does today.

## Acceptance criteria

- One substrate is canonical for the shard writer seat, and the other either
  builds on it or is removed.
- A binding produced for a scope has exactly one source, and the staleness
  gate consumes that source.
- No two types in the tree describe the same seat.
- The seal on RFC-0862's `WriterElection` either permits an implementation
  over the shared core, or the shared core stops claiming the shard seat.
- Persistence for election state has an implementation that is not the
  in-memory test harness, or the reason it has none is recorded rather than
  assumed.

## Why this is filed rather than attempted

Item 1 and item 2 are the decision the tree's layering rule already implies but
has not applied, and getting them backwards is expensive: retiring the shared
core's `SHARD` kind is a deletion, while re-expressing RFC-0862's sealed
substrate over `ScopeId` touches a substrate that a Stoolap fork consumes as a
git dependency. Item 3 decides whether the work ahead is an adapter or a new
abstraction. Building a persistence owner crate before these are settled would
add a third election surface to a tree that already has two.
