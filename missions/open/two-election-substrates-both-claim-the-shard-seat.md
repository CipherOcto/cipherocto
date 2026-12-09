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

**Decided.** `octo-coordinator-types` is canonical for seat identity and the
binding; the tally and the lease stay separate mechanisms. See §The decision.

Open. This is what the "coordinator persistence owner" blocker turned out to
be. It is not a missing crate, and building one would have made it worse.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `octo-sync/src/substrate/seat.rs`,
`crates/octo-coordinator-types/src/binding.rs` and both manifests at
`8bd26ef43`. The decision is implemented, and the mission's central factual
claim no longer holds.

**Claims that no longer hold.**

- "Neither references the other." `octo-sync/Cargo.toml:72` now depends on
  `octo-coordinator-types`, with the layering rationale at `:65-71`;
  `octo-sync/src/substrate/seat.rs:28` imports
  `octo_coordinator_types::binding::{BindingError, SeatBinding}`; and
  `lease_binding` (`:53`) maps a `WriterIdentity` lease into the core's
  `SeatBinding`, while `ShardKey::scope` (`:42`) names the canonical
  `ScopeId::new(ScopeKind::SHARD, …)`. The one-way rule is stated on the other
  side too (`crates/octo-coordinator-types/src/binding.rs:40-41`).

**Claims that still hold.**

- Both mechanisms are live and separate: the tally in
  `crates/octo-coordinator-types/src/election.rs` and the lease in
  `octo-sync/src/substrate/cluster.rs:108-138` (`try_acquire_leader`, returning
  `WriterIdentity`).
- The seal comment the mission quotes survives at
  `octo-sync/src/substrate/state.rs:86`, on `WriterElection` — the lease
  mechanism's own extension point, which no longer claims the seat.

**What remains open.** Nothing beyond the decision the file records. The
`## Status` above carries both "Decided" and "Open"; the "Open" paragraph
describes the blocker as it was found, not work still owed.

**Not verified.** I did not build or test either crate, so the adapter's
behaviour on a same-term-different-HLC pair (the tie-break the module doc says
it deliberately does not perform) is **not verified**.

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

## The decision

**Decided 2026-12-05, on the criteria below.** `octo-coordinator-types` is
canonical for **seat identity and for the binding**. The two **mechanisms stay
separate** — a tally and a lease are different things, and merging them would
be a parallel abstraction of a different kind.

### The criteria applied

1. **The tree's own layering rule.** `octo-coordinator-types` is the shared
   canonical reference; specialized elections build on top at their own layer.
   That makes it canonical for what is _shared_ — the seat and the binding —
   and leaves the mechanism to the specialization.
2. **No parallel abstractions.** Two types describing one seat is the defect.
   Two mechanisms electing into one seat is not, provided they agree on what
   they are electing into.
3. **Stable Abstractions Principle.** The seat and the binding are the stable
   things; a tally and a lease are both volatile business logic. The stable
   thing belongs in the shared core.

### Why the mechanisms do not merge

`WriterIdentity` is a **lease**: `writer_node_id`, `mission_id`, `term`,
`elected_at_hlc`, `shard_key`, where "a later acquire on the same `shard_key`
MUST return a strictly higher `(term, elected_at_hlc)`", with heartbeat, TTL,
expiry and a governance force-relinquish.

`ElectionTally` is a **one-shot tally**: ballots and weights in, a winner out,
at an epoch.

A mission coordinator is elected per term. A shard writer holds a lease and
renews it. Forcing one onto the other would either give a lease a ballot count
it has no use for, or give a tally a TTL it has no use for.

### What follows

1. `ScopeId` is the canonical seat identity. `ShardKey` is an expression of
   it, not a rival.
2. **One binding type**, produced by both mechanisms: which node holds which
   seat, from when. This is what the staleness gate consumes, and today
   neither mechanism produces a shape the other can read.
3. The mechanisms stay in their own layers. RFC-0862's lease stays in
   `octo-sync`; the tally stays in `octo-coordinator-types`.

### The measured blast radius

The cost that made this look expensive does not exist. The Stoolap fork
declares `octo-sync` as a git dependency and imports exactly four modules —
`octo_sync::adapter`, `octo_sync::error`, `octo_sync::identity` and
`octo_sync::types`. It **never imports `octo_sync::substrate`**. The
writer-election, bootstrap, drain and cluster surfaces are tree-local, so
changing them does not reach the fork.

### The seal

The seal on `WriterElection` prevents a second implementation of that trait.
It does not prevent a second election for that seat, and it should not be
widened to prevent one — the answer is that both mechanisms elect into one
binding, not that one of them is forbidden.

## What must still be built

1. **The binding type**, in `octo-coordinator-types`. It must carry the seat,
   the holder, and the ordering the gate needs — which is RFC-0862's
   monotonic `(term, elected_at_hlc)` discipline, not just an epoch. This is
   the keystone: the gate has no production freshness source until it exists.
2. **A conversion from `ShardKey` to `ScopeId`**, so RFC-0862's seat is the
   core's seat.
3. **An adapter from the lease to the binding**, so a lease acquisition
   produces a binding the gate can read.
4. **A WAL implementation that is not `InMemoryWal`**, once the binding exists
   and something consumes it.

### Landed

All four are built, and the ordering in item 1 was decided against the epoch
alone: the core owns no clock, so `SeatBinding` orders by epoch and **refuses**
two bindings at one epoch with different holders rather than tie-breaking them.
The lease layer resolves same-term ordering with its own HLC and hands the core
an epoch that already reflects it. Epoch zero is unrepresentable, so the
advertisement rule's `epoch != 0` is a type property.

| Item | Where                                            |
| ---- | ------------------------------------------------ |
| 1    | `octo-coordinator-types::binding::SeatBinding`   |
| 2    | `octo_sync::substrate::seat` — `ShardKey::scope` |
| 3    | `octo_sync::substrate::seat::lease_binding`      |
| 4    | `octo_sync::substrate::wal_file::FileWal`        |

The seal on `WriterElection` was not widened, and `octo-sync` now depends on
`octo-coordinator-types` one-way: the lease adapts to the binding, never the
reverse.

What remains is not on this mission. The gate still has no production freshness
source because **nothing composes a session and a registry in production** — see
mission `the-staleness-gate-has-no-composition-root`.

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
