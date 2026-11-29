---
name: 0977-sync-propagation-the-row-channel
description: "A revocation has to cross a node boundary, and today nothing in the tree carries a row between processes: the fork's sync feature is enabled in exactly one manifest, and that package is excluded from the workspace. This mission settles the stoolap pin, enables the feature in the crate that owns the binding, and gives the holder registry a file-backed database whose revocation is a tombstone."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - RFC-0862
    - RFC-0957-A1
---

# Mission `0977-sync-propagation-the-row-channel`

> **Open — blocked on RFC-0977's promotion to Accepted.** Per BLUEPRINT §Mission Rules a
> mission requires an approved RFC. RFC-0977 is a Draft, and this mission is written
> against it; the claim waits for the promotion.

## Status

**Open.** RFC-0977 is a Draft (v0.1, 2026-11-29). This mission is the **row channel**
half of it: the build that makes a row propagation possible, and the registry's storage
shape that makes it safe.

The tree's own RFCs say the mechanism exists and the propagation does not. RFC-0957-A2
records that the registry's peer sync is a stub returning `Ok(())` and naming a completed
mission as its owner. RFC-0862 defines the whole row-channel protocol — the WAL tail,
the snapshot segments, the LSN order, the `DatabaseSyncAdapter` trait — and Phase 0 of it
is landed: the trait is in `octo-sync`, the session manager holds an
`Arc<dyn DatabaseSyncAdapter>`, and the consumer in `crates/octo-network/src/sync` is
generic over it. The **only** implementation of that trait in the tree is `MockAdapter`.

This mission does not wire the notice channel. That is mission `0977a`.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state, the notice
carries the authority

## Dependencies

Missions that must be completed before this one:

- None. This is the base mission of the RFC-0977 set.

Missions that build on this one:

- `missions/open/0977a-notice-channel-and-the-peer-set.md` — the notice channel.
- `missions/open/0977b-convergence-and-terminality-proofs.md` — the proofs.

## Scope

### In Scope

- **The pin.** The build carries two `stoolap` packages — the same commit under two
  GitHub URLs — so Cargo sees two packages and the two `stoolap::Database` types do not
  meet. One source for the build (RFC-0977 Rule B1).
- **The feature.** The fork's `sync` feature is enabled by the new binding crate
  (`octo-sync-binding`), and by nothing else. Cargo unifies features, so that
  crate's choice is the build's choice (Rule B2).
- **The adapter reaches the engine.** The production path constructs the fork's adapter
  and hands it to the sync session manager. Until it does, the consumer has only ever
  been handed a mock (Rule B4).
- **The trait's own documentation.** The trait's doc-comment table lists eight methods;
  the trait has nine. `regenerate_snapshot` is missing from the table (Rule B5).
- **The tombstone.** The revocation becomes an insert-only row in its own table, and the
  holder row's `revoked_at_millis_unix` column is retired in the same change (Rule W2).
  This is a **clean break**: the old shape is deleted with the new one, and no
  dual-write period is specified, because there is no deployment to be compatible with.
- **The registry's database.** The registry gets a file-backed, sync-enabled database, and
  an in-memory registry says plainly that it is a cache (Rule W1).
- **The tier allowlist.** The stores that may be opened with the sync become an
  allowlist, and a lint fails the build when a table with secret-bearing columns joins
  one of them (Rules T2, T4, T6). The WAL is table-agnostic — `read_wal_range` takes no
  table filter and each entry carries the row's post-image — so opening a store with
  the sync replicates **every row of every table in that file**. The tree's session
  stores (the Matrix access and refresh tokens, the Telegram `auth_key`, the WhatsApp
  noise, identity and advanced-secret keys and message secrets) are local-tier and must
  never appear on the allowlist.
- **The text.** RFC-0977's amendment set is applied to RFC-0957-A2 §3.5 and to RFC-0862's
  §Key Files to Modify, and RFC-0957-A1's artifact description records the tombstone.

### Out of Scope

- **The notice channel** — mission `0977a`.
- **The convergence and terminality proofs** — mission `0977b`.
- **Multi-writer.** The registry has one writer, and the model says so. RFC-0862's
  multi-leader work is its own Future Work (RFC-0977 Future Work F3).
- **The schema-migration protocol.** A schema drift aborts the apply, as RFC-0862
  specifies. This mission does not write that protocol (RFC-0977 Future Work F4).
- **The peer set's configuration surface.** The operator's surface for naming peers is
  part of the notice channel's mission, because the peer set exists to carry notices.

## Acceptance Criteria

- [ ] The build resolves to **exactly one** `stoolap` package, and `Cargo.lock` says so.
- [ ] The new `octo-sync-binding` crate exists, depends on the fork with
      `features = ["sync"]`, and **no other crate in the workspace** enables that feature.
- [ ] The binding crate constructs the fork's `StoolapAdapter` and hands it to the sync
      session manager as `Arc<dyn DatabaseSyncAdapter>` — the production path, not a
      mock.
- [ ] `octo-sync/src/adapter.rs`'s doc-comment table lists every method the trait
      declares, and the count in the prose matches the trait.
- [ ] A migration creates the tombstone table, and the same change drops the holder
      table's `revoked_at_millis_unix` column.
- [ ] `revoke` writes the tombstone and is idempotent; `lookup_active` refuses a
      capability whose tombstone exists.
- [ ] A row that carries no tombstone does **not** remove a tombstone the peer holds —
      proven by a test, not by inspection.
- [ ] The registry opens a file-backed database with the sync enabled, and the
      in-memory constructor's documentation says that an in-memory registry is a cache
      and does not propagate.
- [ ] RFC-0957-A2 carries RFC-0977's amendment to §3.5; RFC-0862 carries the amendment
      to its §Key Files to Modify; RFC-0977's §Status names the replacement text once.
- [ ] The tier allowlist exists, and a lint fails the build when a secret-bearing table
      is added to a store on it — checked against the tier table in RFC-0977's §Data
      sovereignty (Rules T2, T4, T6).
- [ ] No local-tier store — the Matrix session store, the Telegram MTProto session, the
      WhatsApp adapter store, the WhatsApp query store — can be opened with the sync
      (Rule T4).
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] The eight lint gates pass, and the touched files are prettier clean.

### Type Coverage

| RFC Type              | Implemented By          | Notes                                   |
| --------------------- | ----------------------- | --------------------------------------- |
| `RevocationTombstone` | This mission            | the insert-only row                     |
| `SyncPeerSet`         | This mission (the type) | its use — carrying notices — is `0977a` |
| `SyncPeer`            | This mission (the type) | as above                                |
| `RevocationRecord`    | Mission `0977a`         | RFC-0957-A2's Rule R5 type              |

No RFC type is unaccounted for.

## Implementation Guide

The RFC's §Specification, §Data Structures and §Algorithms are the specification. The
mechanics of the binding are in the tree: `octo-sync/src/session.rs`'s
`SyncSessionManager::new` is the single place an `Arc<dyn DatabaseSyncAdapter>` enters
the engine, and `crates/octo-network/src/sync/` is the consumer.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**Why the tombstone is in this mission and not the next one.** The revocation is stored
today as a mutable column, updated under a `WHERE … IS NULL` guard. That guard is in the
**writer's** statement; a **reader's** apply path applies whole rows and does not re-run
the writer's `WHERE` clause. The tombstone is what makes the row channel safe, and it is
a storage change, so it belongs with the channel it protects.

**Why the pin comes first.** It is independent of everything else here, and an adapter
built over the wrong copy of `stoolap` cannot be handed a ledger built over the other
one. Doing it after the binding would mean finding out the binding does not typecheck
for a reason that has nothing to do with the binding.
