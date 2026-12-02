---
name: 0977-sync-propagation-the-row-channel
description: "A revocation has to cross a node boundary, and today nothing in the tree carries a row between processes: no manifest in the tree enables the fork's sync feature, the build carries two stoolap packages, and the registry's tables share a file with credential-bearing and personal-data tables. This mission settles the pin, gives the storage substrate a sync-aware open, and moves the registry into its own insert-only file."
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

# Mission: the substrate and the registry's insert-only storage

> **Open** — RFC-0977 is Accepted. This mission is claimable.

## Status

**Open.** RFC-0977 is Accepted, and this mission is written against it.

The tree's own RFCs say the mechanism exists and the propagation does not. RFC-0862
defines the whole row channel — the WAL tail, the snapshot segments, the LSN order, the
`DatabaseSyncAdapter` trait — and the trait's contract is in the tree. The **only**
implementation of that trait in the workspace is `MockAdapter`.

This mission is the substrate and the registry's storage. It does not wire the
authority, which is mission `0977a`, and it does not write the proofs, which are
mission `0977b`.

**One prerequisite is outside this repository.** RFC-0977's Rules S1–S8 are
requirements on the Stoolap fork's apply semantics, under the fork's own process. The
fork addresses rows by physical row id, has no LSN guard, replaces a peer's version
store when a table is created, silently drops rows for a table it does not have, and
has no reader-side snapshot install. RFC-0862's trait contract already requires the
idempotency the fork does not provide. Until the substrate meets S1–S8, a revocation
can be lost in transit, and this mission's work does not change that.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state and the
authority

## Dependencies

Missions that must be completed before this one:

- The fork's apply semantics must meet RFC-0977's Rules S1–S8 (**external** — the
  Stoolap fork, under its own RFC and mission process). The requirement is **written
  down** in this repository as RFC-0978, _The Replicated Apply Contract_, which states
  it as R1–R12 with the fork's apply-path defects written down and their evidence.
  The fork's own RFC process has not yet adopted it, so the requirement is still
  unmet and this mission stays blocked on it.

Missions that build on this one:

- `missions/archived/completed/0977a-the-authority.md` — the signed record and the check.
- `missions/archived/completed/0977b-the-proofs.md` — the proofs.

## Scope

### In Scope

- **The pin.** The build carries two `stoolap` packages — the same commit under two
  GitHub URLs — so Cargo sees two packages and the two `stoolap::Database` types do not
  meet. The duplicate declarations are the rev-pinned ones in `crates/octo-runtime` and
  `crates/octo-runtime-revocation-store`, which use no raw `stoolap::` type in source;
  they are deleted, so the build carries one package (RFC-0977's Rule G6).
- **The sync-aware open.** `octo_storage_core::Database` has no sync-enabled open, and
  its conversions are deliberately one-way — no consumer can build a `Database` from a
  raw `stoolap::Database`. A file-backed, sync-enabled database must be constructible.
- **The trait's own documentation.** The trait's doc-comment table lists eight methods;
  the trait declares nine. `regenerate_snapshot` is missing from the table, and the same
  miscount is in RFC-0862.
- **The registry's file.** The registry's tables leave the quota-router catalog and get
  their own file and their own migration catalog, holding only `holder_registry` and
  `revocation_events`. The outbox's migration notes say it is written **in the same
  transaction** as the registry's inserts; splitting the files ends that atomicity, and
  the write path MUST either carry it explicitly or stop using the outbox. The catalog they leave behind holds the credential-bearing
  `outbox` table (whose payload is typed to carry a bearer capsule and a capability
  token) and the personal-data LiteLLM and SCIM tables — none of which may live in a
  file the row channel replicates (RFC-0977's Rule T2).
- **The insert-only registry.** The `revocation_events` table, keyed by the content
  address of the record's canonical bytes; the holder row's `revoked_at_millis_unix`
  column dropped; no row ever updated (Rules F1, F2).
- **The retired gossip path.** `apply_gossip_record` and `serialize_for_gossip` go: a
  bare `HolderRecord` carries no signature and no authority, and it is the tree's only
  existing cross-node apply path. The `sync_peers` method leaves the trait with them.
- **The trait's `revoke` signature belongs to mission `0977a`**, because the signed
  record it takes is `0977a`'s type. This mission owns the table, the write path and
  the clean break; `0977a` owns the trait's signature and every implementor it
  touches. Neither mission edits the trait's `revoke` signature alone.
- **The staleness gate and the peer-side watermark** (Rules F7 and S10): the reader
  tracks the writer's LSN from the protocol's own fields and persists it, and a peer
  behind it refuses or marks its answer.
- **The tier allowlist.** The set of tables permitted in a synced file becomes an
  allowlist, and a lint over the migration catalogs fails the build when a table is
  added to a synced file without being allowlisted (Rule T6).
- **The text.** RFC-0977's amendments to **RFC-0957-A1** and **RFC-0862** are applied
  here. The amendments to RFC-0957-A2 belong to mission `0977a`, and the two missions
  MUST NOT both claim an edit to the same section.

### Out of Scope

- **The authority** — mission `0977a`.
- **The proofs** — mission `0977b`.
- **The fork's apply semantics.** The requirements are RFC-0977's Rules S1–S8; the
  design belongs to the fork's own RFC and mission process (Future Work F5).
- **The `outbox` payload's schema.** With the registry's file split, the outbox's store
  is local, and splitting the credential-bearing bytes out of it is a change to the
  outbox's schema and to RFC-0959-A1's payload rules (Future Work F7).
- **Multi-writer.** The registry has one writer, and the model says so
  (RFC-0977's Future Work F3).

## Acceptance Criteria

- [x] The build resolves to **exactly one** `stoolap` package, and `Cargo.lock` says
      so; the two dead rev-pinned declarations are gone. **Done 2026-11-29.**
- [x] A file-backed database can be opened with the sync enabled through the storage
      substrate, and a consumer can hold one.
- [x] The trait's doc-comment table lists every method the trait declares, and the
      count in the prose matches the trait; RFC-0862's count is corrected with it.
- [x] The registry opens its **own** file, whose migration catalog holds exactly
      `holder_registry` and `revocation_events`, and nothing else.
- [x] The registry's catalog uses its **own tracker table** — `registry_schema_version` —
      and not the substrate's `cipherocto_schema_version`. The two catalogs number
      their migrations independently, and a shared tracker makes the registry's first
      migration look already applied.
- [x] The quota-router catalog file — holding the `outbox` table with its bearer
      capsule, and the LiteLLM and SCIM personal-data tables — is **not** on the sync
      allowlist, and no table in it may be.
- [x] A migration creates `revocation_events`, keyed by the content address, with
      `UNIQUE (cap_root_hash)` and a conflict-tolerant insert, and the same change
      drops the holder table's `revoked_at_millis_unix` column.
- [x] `revoke` writes an event row and updates nothing; no registry row has an update
      path.
- [x] `apply_gossip_record` and `serialize_for_gossip` are **deleted**, not deprecated.
- [x] The wallet's capability GC sweep takes its revocation input from the revocation
      events table, and not from the holder record's removed field: a GC that reads a
      removed field has no input, and a revoked capability that is collected is a
      capability that revives.
- [x] The outbox's same-transaction note is corrected: it describes an atomicity that no
      code implements, and the split ends the aspiration it states.
- [x] The allowlist lint fails the build when a table is added to a synced file's
      migration catalog without being allowlisted.
- [x] Every database file in the tree appears in RFC-0977's tier table with its tables
      listed, and the table matches the catalogs.
- [x] RFC-0977's amendments are applied to RFC-0957-A1 and RFC-0862, each replacement
      in MUST form where the amended text is normative, and each amended section named
      as it exists in the target document.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] `scripts/run-local-checks.sh` passes, and the touched files are prettier clean.

### Type Coverage

| RFC Type            | Implemented By  | Notes                                             |
| ------------------- | --------------- | ------------------------------------------------- |
| `RevocationEvent`   | This mission    | the insert-only row                               |
| `RevocationEventId` | Mission `0977a` | the content address, with the record it addresses |
| `RevocationRecord`  | Mission `0977a` | RFC-0957-A2's Rule R5 type, new                   |

No RFC type is unaccounted for. The peer set is **not** a type in this RFC: the peer
set is the sync session's configured peers, and the RFC adds no second artifact.

## Implementation Guide

RFC-0977's §Data Structures, §Algorithms and §Key Files to Modify are the
specification. The mechanics of the binding are in the tree: `octo-sync/src/session.rs`'s
`SyncSessionManager::new` is the single place an `Arc<dyn DatabaseSyncAdapter>` enters
the engine, and `crates/octo-network/src/sync/` is the consumer.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**Why the file split is this mission and not a later one.** The registry's tables are
created by the quota-router catalog, and that catalog holds the `outbox` table — whose
payload is typed to carry a bearer capsule and a capability token — and the LiteLLM and
SCIM personal-data tables. The WAL is table-agnostic: opening that file with the sync
replicates every row of every table in it, to every peer in the mission. The registry
cannot be opened with the sync until it has a file of its own, and a file of its own is
exactly what the split is.

**Why the pin comes first.** It is independent of everything else here, and an adapter
built over the wrong copy of `stoolap` cannot be handed a ledger built over the other
one.
