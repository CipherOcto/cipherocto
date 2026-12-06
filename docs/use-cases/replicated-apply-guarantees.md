# Use Case: A replicated apply that cannot lose a fact

**Date:** 2026-11-29
**Status:** Defined v0.6 (RFC-0978 Accepted, v1.3.1)

---

## Problem

CipherOcto replicates the holder registry across a mission's peers. A capability's
revocation is a **row**, and the row is applied to a peer's database by the Stoolap
fork's WAL replay path.

That replay path is **unordered, key-blind, and error-silent**, and the peer is told
"applied" for entries that were dropped. The defects are not hypothetical corner cases
in the fork — they are the ordinary path:

| #   | What happens today                                                                                           | Where                                                                                                                          |
| --- | ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------ |
| 1   | A replicated row for a table the peer does not have is **discarded**, and the apply reports **success**      | `src/storage/mvcc/engine.rs` — the `if let Ok(store) = self.get_version_store(…)` arm swallows `TableNotFound`                 |
| 2   | A replicated row whose payload does not decode is **discarded**, and the apply reports **success**           | the same arm swallows the `deserialize_row_version` error                                                                      |
| 3   | An **older** post-image applied after a newer one **replaces** it                                            | `version_store.rs`'s `add_version` replaces the chain head unconditionally; a row version carries no ordering key              |
| 4   | A replicated row **overwrites a row the peer wrote itself**, at the writer's physical row id                 | `engine.rs` — `store.apply_recovered_version(entry.row_id, row_version)` installs at the row id, and the key is never resolved |
| 5   | A replicated `Delete` **removes the peer's own row**                                                         | `mark_deleted(row_id, txn_id)` is keyed on the row id and asks nothing about the row's origin                                  |
| 6   | A replicated `CreateTable` **destroys the peer's local rows** in that table                                  | the arm inserts a brand-new empty `VersionStore` over the existing one                                                         |
| 7   | The peer's watermark is **the peer's own counter**, not the writer's LSN                                     | the relay overwrites the entry's LSN with a fresh local one                                                                    |
| 8   | The entry's checksum **does not cover the header**, so a corrupted LSN or a flipped flag passes verification | the CRC is taken over the data portion only                                                                                    |

The first review round widened this considerably. The table above is the selection this
use case makes; RFC-0978 carries all **thirty-nine**, and the six below are the ones
that change what the use case asks for, because they are the ones a consumer cannot
see:

| #   | What happens today                                                                                                           | Where                                                                                                                           |
| --- | ---------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| 9   | A range served to a peer **silently drops entries** — a truncated read or a bad checksum skips the entry, with no error      | `wal_manager.rs` — the replay loop breaks on a short read, and a decode failure prints to stderr and skips the entry            |
| 10  | The range's lower bound is **silently raised** to the checkpoint, so "everything" is not everything                          | `wal_manager.rs` — `from_lsn == 0` becomes `checkpoint.lsn`                                                                     |
| 11  | The range is served by the **recovery** path, which flushes the log and moves the writer's LSN counter                       | `wal_manager.rs` — `replay_two_phase` calls `self.flush()?` and stores `current_lsn`                                            |
| 12  | The relay **discards the sender's ordering key**, so the peer's LSN space is not the writer's                                | `wal_manager.rs` — `append_entry` assigns a fresh local LSN                                                                     |
| 13  | A relayed entry reaches **memory before the log**, and the log write's failure is only a warning                             | `engine.rs` — the in-memory apply precedes the WAL append, and the append's failure is a `tracing::warn!`                       |
| 14  | A peer's commit sequence is **merged into the local commit counter**, and a peer's transaction id shares the local namespace | `registry.rs` — `recover_committed_transaction` CAS-maxes `next_sequence` with the remote LSN                                   |
| 15  | A **peer's table name becomes a filesystem path** — the reader creates directories outside its own data directory            | `engine.rs` — `pm.path().join("snapshots").join(&table_name)` on the name straight out of the entry, and `create_dir_all` on it |

The consequence for CipherOcto is exact: **a revocation the peer fails to apply, or
that a replayed stale row overwrites, is a capability that is dead on the writer and
alive on the peer.** The peer then serves it, and the holder spends it.

Defects 9 through 11 make it worse than that, in a way the earlier list could not
show. A peer can be handed a range with a **hole in it** and be told the range
arrived: the entries the reader could not read are skipped rather than reported, so
the peer believes it holds a state it does not hold. The missing revocation is not
absent — it is **missing**, and nothing on either side can tell the difference.

That is the failure the tree's own guarantee exists to prevent. RFC-0977 propagates a
revocation as a row, and a row that a peer applies out of order, or drops, is not a
propagated revocation.

## Stakeholders

- **Primary:** the holder registry's peers — the nodes that answer `lookup_active` for
  a capability, and therefore decide whether a revoked capability can still be
  spent.
- **Secondary:** the Stoolap fork's maintainers, who own the apply path; and the
  CipherOcto runtime, whose revocation store and audit chain are replicated by the
  same machinery.
- **Affected:** every holder of a capability, and every mission whose registry is
  replicated.

## Motivation

### Why the requirement lives on this side of the dependency

The apply path is in the fork, but the **requirement** is CipherOcto's: the fork's
replication is a substrate that CipherOcto builds guarantees on top of, and the
guarantee CipherOcto needs — _a revocation that reaches a peer stays revoked_ — is a
statement about the substrate's behaviour, not about the registry's schema.

The tree already has the precedent for this shape of document: the Cairo/STWO recipe
(`docs/architecture/zk-stwo-cairo-executable-recipe.md`) states how the fork's proof
system must be driven, and it lives in CipherOcto.

### Why the requirement is not met by a consumer-side workaround

RFC-0977's original design put the protection in the registry: a revocation is an
insert-only **tombstone** row, so a stale row cannot clear it. That is a sound
consumer-side defence against defect 3, and the registry keeps it.

But three of the defects are **not** reachable from the consumer's side at all:

- A dropped entry (defect 1) is invisible to the peer. No schema makes an apply that
  discarded a row observable.
- A row that overwrote the peer's own row (defect 4) is a corruption of the peer's
  database, and the consumer cannot tell it happened.
- A replicated `Delete` that removed the peer's own row (defect 5) removes data the
  consumer never wrote and cannot restore.

And the review added a fourth that is worse than all three, because it is invisible on
**both** sides: a range served with a hole in it (defects 9 and 10) leaves the peer
believing it holds a state it does not hold. The consumer's schema cannot detect that,
because the consumer's schema never saw the missing row.

The tombstone protects the registry's _revocation_ against a stale row. It does not
protect the peer's database against the substrate.

### What the requirement is

One channel, one writer, and a reader whose state is the writer's state:

- a replicated row is **addressed by its key**, and its columns are mapped by the
  names the entry carries, so it cannot collide with a local row and cannot land in
  the wrong column;
- it is applied **in the writer's order**, so a stale post-image cannot replace a
  newer one;
- it is applied **idempotently**, so a replay changes nothing;
- every failure is **reported with a distinguishable cause**, so a dropped entry is
  visible rather than silent;
- an apply is **atomic**, so a batch that fails part-way leaves a state the reader can
  account for;
- the reader's watermark **advances only across a contiguous range**, so a hole is a
  hole and not a catch-up;
- a destructive operation **cannot remove what the reader wrote**, and an append-only
  table refuses it outright;
- the reader's watermark is **the writer's LSN**, per peer and across restarts, so a
  completeness claim means something;
- a relayed row's **authority** is checked before it is applied, so a row nobody
  signed does not propagate as though somebody had.

## Impact

What changes if this is implemented:

- **The registry's guarantee becomes true.** A revocation that reaches a peer is
  revoked there, and stays revoked.
- **A peer's database stops being corruptible by a peer.** A replicated write can no
  longer overwrite a local row, and a replicated delete can no longer remove one.
- **The sync-aware open becomes possible.** CipherOcto's storage substrate has no
  sync-enabled constructor today, and cannot have one while the fork's `sync` feature
  is off.
- **The tree's own trait contract becomes true.** `DatabaseSyncAdapter` already
  promises an idempotent apply and a watermark that tracks the writer's LSN; the
  fork's implementation satisfies neither.
- **The fork's test suite stops asserting acceptance instead of state.** Every defect
  above passes the present suite, because the suite asks "did the apply return
  `Ok`?" and not "does the reader hold the writer's state?".

## Related Missions

- `missions/archived/completed/0977-sync-propagation-the-row-channel.md` — the registry's own file,
  its insert-only storage and the clean break.
- `missions/archived/completed/0977a-the-authority.md` — the signed revocation record and the check
  that runs at the writer.
- `missions/archived/completed/0977b-the-proofs.md` — the proofs. Fourteen of RFC-0977's
  sixteen vectors are proved over a real adapter and a real registry file; the two that
  are not — the snapshot catch-up (Rule S7) and the staleness gate (Rule S10) — are
  **marked blocked in the test itself**, with the requirement each waits for.
- `missions/archived/completed/0978-the-replicated-apply-compliance.md` — the proof that the
  substrate meets the contract: the thirty-one vectors, the adapter API they need,
  and the fork's own inverted assertion. **All thirty-one are proved** over a real
  adapter and a text-keyed table. Six of them needed work on both sides to get there
  — the snapshot install (R13), which the trait did not expose, the watermark across a
  restart (R14), which the substrate lost, the attested opening of a run (R23), which
  the substrate could not know at all, the entry that can never be applied (R27),
  which held the run open for good, the retained record of an applied position (R26),
  which a restart forgot, and the binding of an epoch to the peer that established it
  (R24), which the substrate could not know at all — and all six are proved now.

## Related RFCs

- RFC-0977 — the propagation model, whose §Substrate Requirements this use case
  feeds.
- RFC-0978 — the replicated apply contract, which states the requirement in full as
  thirty requirements and carries the thirty-nine defects this use case selects from.
  Twenty-nine of the thirty are landed; R29's fork limb is outstanding.
- RFC-0862 — the row channel this requirement is about.

---

**Category:** Networking (with Storage overlap)
**Priority:** High — it is the precondition for every propagation guarantee the tree makes
**RFCs:** RFC-0977 (amended by RFC-0978), RFC-0862
**Status:** Defined → Accepted RFC (RFC-0978)
