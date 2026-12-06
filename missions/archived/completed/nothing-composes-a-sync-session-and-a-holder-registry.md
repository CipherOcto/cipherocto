---
name: nothing-composes-a-sync-session-and-a-holder-registry
description: "The staleness gate is built, proved end to end over a real adapter and a real registry file, and wired by a single call — and no binary in the tree makes that call. Every SyncSessionManager::new in crates/ sits inside a cfg(test) module, octo-ident-storage has octo-sync only as a dev-dependency, and the wallet node takes its HolderRegistry by injection. A registry built without a freshness source answers Authoritative, so the gate fails open on every production path. LANDED 2026-12-06: the composition root is crates/octo-network/src/sync/composition.rs, and its criteria are discharged there together with the sibling mission's."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - RFC-0862
---

# Mission `nothing-composes-a-sync-session-and-a-holder-registry` v1.0

## Status

**Closed (2026-12-06) — the composition root has landed**, in
`crates/octo-network/src/sync/composition.rs`, and it discharges this mission's
criteria **and** the sibling mission's, as the relationship section requires of
whoever lands first.

Recorded while closing mission `0977c`, whose gate is complete as a mechanism
and was inert for this one reason.

**What landed.**

- **The crate is `octo-network`**, as item 1 had already resolved. It gains two
  downward edges — `octo-ident-storage` and `octo-storage-core` — both
  layer-legal, both commented in the manifest with the reason.
- **The wiring cannot be forgotten.** `open_replicating_registry` opens the
  registry's file **with** the sync, builds the session over the adapter that
  open hands back, and attaches `octo_sync::freshness::for_session(&session)`.
  There is no variant that takes a registry and leaves the source out.
- **The data directory is decided at the root**: the advertisement record lives
  at `<octo_home>/network/sync-advertisement-record.bin`, the same
  `<octo_home>/network/` convention `mon::local_gateway_identity` already uses.
  A caller that names its own record is **refused** — two locations for a node's
  memory is two roots.
- **The fail-open rule is stated in code, not prose.** `open_unsynced_registry`
  is the constructor for a node that cannot sync, and its registry answers
  `Unknown` and therefore never yields an authoritative record.
- **Gates** in `crates/octo-network/tests/composition_root.rs`: a reader behind
  the writer's advertised tip answers `Stale` (mutation-checked — dropping the
  source turns it into `Unknown` and fails), the record is persisted and read
  back across a restart, a record that does not decode refuses the node, a
  second record location is refused, and a node that cannot sync never answers
  authoritatively.

**A defect the composition exposed and this work fixed.**
`SyncSessionManager::apply_wal_tail` treated a **permanently inapplicable**
entry as a batch-stopping failure, so the writer's node-local tracker rows —
which R30 requires the reader to consume — blocked every entry behind them. A
revocation could not be delivered at all through a composed node. The session
now consumes such an entry and continues, which is what R27 and R30 require.

**What this does not claim.** No node outside tests calls the root yet: the gates
compose two in-process nodes, and the sibling mission's G4 measurement is
therefore a mechanism latency over two nodes in one process, not a measurement
of a configured peer set.

## The finding

The gate's whole wiring is `octo_sync::freshness::for_session`, which takes a
`SyncSessionManager` and returns the source a registry is built with. Nothing in
the tree calls it outside a test.

| Fact                                                                     | Where                                                                   |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------- |
| `octo-ident-storage` depends on `octo-sync` **only** as a dev-dependency | `crates/octo-ident-storage/Cargo.toml`                                  |
| Every `SyncSessionManager::new` under `crates/` is inside `#[cfg(test)]` | `octo-network/src/sync/{mod,dgp_integration}.rs`, `porelay/registry.rs` |
| The one non-test session is a harness binary that builds no registry     | `sync-e2e-tests/stoolap-node/src/main.rs`                               |
| The wallet node takes its `HolderRegistry` by injection                  | `crates/octo-wallet-node`                                               |
| A registry built without a source answers `Authoritative`                | `crates/octo-ident-storage/src/holder_registry.rs`                      |

The last row is the consequence: a node that replicates a writer and answers a
capability lookup as authoritative, while behind, is exactly what RFC-0977's
Rule F7 forbids — and it is what every production node does today, because no
production node has a freshness source to consult.

The gate **fails open**, and that is deliberate: a registry that replicates
nothing has no writer to be behind, and refusing to answer would deny every
capability verification on every node that does not sync. The fail-open default
is right for the nodes that do not replicate and wrong for the nodes that do,
and nothing in the tree distinguishes the two at composition time.

## Why this is not a one-line change

Three decisions sit behind the one call, and none is a mission-level choice:

1. **Which crate owns the composition.** **RESOLVED 2026-12-06: `octo-network`.**
   It already owns the session half and already depends on `octo-sync`, and its
   own `Cargo.toml:35-36` records that it sits "above `octo-ident` and
   `octo-sync` — neither of which can depend on this crate". Adding
   `octo-ident-storage` to it is a **downward edge and therefore layer-legal**, so
   the "third crate that owns both" this item pointed at already exists and
   already owns half of it. No production crate depends on both halves today, so
   the whole composition is **one** new dependency edge. See
   `the-revocation-row-channel-has-no-composition-root`, which is scoped against
   the tree.
2. **Where a node's data directory lives.** The advertisement record is
   persisted at `SyncConfig::advertisement_path`, and a node that wires the gate
   without a path denies every capability verification after a restart until it
   hears from the writer again. That path is deployment configuration.
3. **Which mission root key the node holds.** The session needs one, and the
   summary's MAC is computed under the mission-wide transport key derived from
   it — see mission `a-received-summary-is-a-hint-from-any-mission-member`.

## Scope

1. Name the crate or binary that composes a session and a registry, and make
   the layer direction explicit: a registry must stay ignorant of sync, so the
   composition belongs above both.
2. Wire `for_session` there, with a persisted advertisement path, and decide
   what the node does when the record cannot be read — it is refused at open,
   and a node that cannot read its own record must not start as if it had none.
3. State the fail-open rule at the composition root rather than in prose: a node
   that replicates a writer **must** have a freshness source, and the
   composition root is the only place that can know which kind of node it is
   building.

## Acceptance criteria

- A production node that replicates a writer answers `lookup_active` through a
  freshness source, and a node behind the writer's advertised watermark does not
  answer as authoritative.
- The composition is one call that cannot be subtly wrong — `for_session` — and
  no binary can construct a registry and a session and forget the source.
- The advertisement record is persisted, so a restart does not deny every
  capability verification until the node hears from the writer again.

## Relationship to `the-revocation-row-channel-has-no-composition-root`

**This mission and `the-revocation-row-channel-has-no-composition-root` name the
same missing thing: one composition root that opens the registry's file with the
sync.** They were written a day apart from different directions — this one from
mission `0977c`'s freshness gate, that one from RFC-0957-A2's Condition 2 — and
neither referenced the other. The overlap is exact at the seam both name:
`octo-sync` is a dev-dependency of `octo-ident-storage`, nothing constructs the
session outside a test, and RFC-0977's Rule F7 is violated by every node that
answers.

**They are two views of one root, not two roots.** This mission's emphasis is the
**freshness source** — `for_session`, the persisted advertisement path, and the
fail-open default that is right for a node that replicates nothing and wrong for
a node that does. The other mission's emphasis is **revocation delivery** — AC1
measured against RFC-0957-A1's G4 window, and R16 becoming enforceable. A single
composition root satisfies both, and **landing two roots is the failure mode**:
each would carry its own idea of which node kinds replicate, and the second
would silently reopen the fail-open decision the first had settled.

**Whoever lands first owns both.** If this mission lands, it must also satisfy
the other mission's acceptance criteria — a revocation committed on node A
reaches node B within the G4 window, B's holder record carries no revocation
state, and a node that cannot sync refuses authoritative answers — and the other
mission should then record that its criteria are met by that root rather than
build a second. If the other mission lands first, the same applies in reverse:
this mission's criteria about the advertisement path and the fail-open rule must
be discharged there. **Neither mission is complete on its own terms while the
other's criteria are unchecked.**

## Why this is filed rather than attempted

Wiring it means choosing a crate to own both halves, which is a Layer C
decision with an RFC behind it, and choosing where a node's data directory
lives, which is deployment. Doing it inside the gate's mission would have
smuggled a layering decision into a change that is otherwise tree-local and
provable.

## Superseded by the landing — which present-tense claims above are now false

This section is appended rather than inserted, so the record of what the mission
was filed against stays readable and no baselined lint finding shifts. **The
Status block above is the authority; four claims in the body describe the tree
before `composition.rs` existed and are false of it now.**

1. **"Nothing in the tree calls it outside a test"** — `open_replicating_registry`
   calls `octo_sync::freshness::for_session` and hands the result to the registry,
   in one constructor that cannot omit it.
2. **"No production crate depends on both halves today, so the whole composition
   is one new dependency edge"** — the root needed **two** downward edges,
   `octo-ident-storage` and `octo-storage-core`, and the Status block records
   both. The layer argument this item made is unchanged and is what the manifest
   now carries; the count is what moved.
3. **"It is what every production node does today, because no production node has
   a freshness source to consult"** — no node outside tests builds a registry at
   all, and the root's registry always carries a source. `open_unsynced_registry`
   is the deliberate exception and answers `Unknown`, which is never
   authoritative.
4. **"The gate fails open, and that is deliberate"** — still true of a registry
   built without a source, and the root no longer builds one. What the item said
   nothing in the tree could do — distinguish a replicating node from a
   non-replicating one at composition time — is exactly what the two constructors
   now do.

The scoping in §Why this is not a one-line change is **not** withdrawn: the three
decisions it named are the three the root settled, and the acceptance criteria
are discharged there. What is withdrawn is the present tense.
