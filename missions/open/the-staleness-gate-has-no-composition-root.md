---
name: the-staleness-gate-has-no-composition-root
description: "Every part of the staleness gate exists and nothing in production constructs any of it. The verdict type is in octo-protocol, the source is HeldStateFreshness in octo-sync, the advertisement record persists, the seat binding is canonical, and a disk-backed WAL exists. No binary in the tree builds a session and a registry together: octo-wallet-node takes its HolderRegistry by injection and has no main, and every real composition lives in a test. So the gate still fails open, and the three decisions a composition has to make first — which node identity, who owns the integrity key, where the data lives — are unrecorded."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - RFC-0978
    - RFC-0862
---

# Mission `the-staleness-gate-has-no-composition-root` v1.0

## Status

Open. The mechanism is complete and unwired. This mission records what a
composition has to decide, because the decisions are deployment policy and not
code.

## The finding

The gate is built end to end and has no production entry point.

| Part                                                      | Where                                                                |
| --------------------------------------------------------- | -------------------------------------------------------------------- |
| The verdict, and the seam a registry consults             | `octo_protocol::staleness` (`Staleness`, `FreshnessSource`)          |
| The node's own statement of where it stands               | `octo_sync::freshness::HeldStateFreshness`                           |
| The one call that cannot forget the advertisement record  | `octo_sync::freshness::for_session`                                  |
| The record, persisted and refused when it does not decode | `octo_sync::advertisement::AdvertisementStore::open`                 |
| The seat identity and the binding the gate reads          | `octo_coordinator_types::candidacy::ScopeId`, `binding::SeatBinding` |
| A WAL that survives the process that wrote it             | `octo_sync::substrate::wal_file::FileWal`                            |
| The registry that attaches the verdict to an answer       | `octo_ident_storage::StoolapHolderRegistry::with_freshness`          |

Nothing constructs any of it outside a test. `octo-wallet-node` — the crate that
owns the only production caller of `lookup_active` — takes its `HolderRegistry`
**by injection** in `WalletNodeConfig` and has no `main`. The one real
composition in the tree is `octo-ident-storage/tests/revocation_proofs.rs`,
which opens two node files, builds the adapters, and wires
`HeldStateFreshness::with_advertisements` by hand.

So the gate **fails open**: a registry built without a source answers
`Authoritative`, exactly as it did before the mission landed.

## Why it matters

Wiring the gate is not a neutral change. The wallet's capability verification
reads through `authoritative_record()` and treats **any** non-authoritative
verdict as `HolderNotActive`, so the day a source is wired, every verification
on that node becomes deny-unless-authoritative. That is the intended behaviour —
a behind node must not vouch for a capability the writer has since revoked — but
it means a node that wires the gate with a missing advertisement, an unreadable
record, or a hold it cannot describe stops serving capabilities rather than
serving them wrongly.

That is why the wiring has to be one composition that cannot be half-done, and
why the three decisions below have to be made before it is written rather than
discovered by the first node that trips over them.

## The three decisions a composition must make first

### 1. Which node identity

`Database::open_with_sync` takes a `node_id: [u8; 32]` and uses it as the node's
identity in the file. `SyncSessionManager::new` derives a `SyncNodeId` from
`config.public_key` and `config.mission_id` — a **different** derivation. No
document states that the two must agree, what happens when they do not, or which
one a peer sees. A composition that passes both, or passes one and lets the other
default, is choosing an identity for the node by accident.

### 2. Who owns the integrity key

The proofs call `adapter.set_integrity_key(INTEGRITY_KEY)` directly.
`SyncSessionManager::new` **also** sets it, from the mission key ring
(`keyring.transport_key()`), and sets it after the caller has had the chance to.
A composition that sets it and then builds a session overwrites it; one that
builds the session and then sets it overwrites the key ring's. Nothing says which
is right, and both are silently "successful".

### 3. Where the data lives

A node has at least two files: the registry database and the advertisement
record. Nothing in the tree says where they live, who creates the directory, or
what a node does when the path is wrong. `AdvertisementStore::open` treats a
**missing** file as an empty store — a node's first start — and refuses one that
exists and does not decode. So a node configured with a path that does not exist
because it was mistyped starts with no memory of any advertisement and answers
`Unknown` for every hold until it hears from a writer, which denies every
capability verification in the meantime. A missing file is indistinguishable
from a first start, and that is the sharp edge.

## Why this is filed rather than attempted

A constructor that guesses the three answers above is inventing deployment
policy. The first two are choices between two live derivations with no stated
precedence; the third is an operator-facing layout decision. Writing one would
make the tree's first real composition a guess that a later node inherits.

The composition itself is small once the decisions are made — open the file with
the sync, build the session, and hand `for_session(&session)` to the registry —
and the reason it must be **one** call rather than three is already documented in
`octo_sync::freshness::for_session`: a hand-built source can forget the
advertisement record and silently answer `Unknown` for every hold.

## Acceptance criteria

- A composition exists that opens a node's file with the sync, builds its
  session, and returns a registry already carrying the gate's source — and a
  caller cannot obtain a registry from it without the source.
- The node identity the file uses and the one the session derives are stated to
  agree, or the composition refuses a pair that does not.
- Exactly one owner sets the integrity key, and a composition that is handed a
  session does not set it again.
- A node whose advertisement path does not exist is distinguishable from a node
  on its first start, or the reason it must not be is recorded.
- `octo_sync::freshness`'s module documentation no longer describes the record
  as in-memory, and no longer gives persistence as the reason the gate is
  unwired.
- The gate fails **closed** for a node that wires it, and a test states what a
  restarted node answers before it hears from a writer again.
