---
title: "RFC-0978: The Replicated Apply Contract — what a peer must be able to believe"
status: Accepted
version: 1.0.4
created: 2026-11-29
updated: 2026-12-03
authors:
  - "@mmacedoeu"
related:
  - RFC-0977 (Networking): The Propagation Model
---

# RFC-0978 (Networking): The Replicated Apply Contract — what a peer must be able to believe

> **Status:** **Accepted (v1.0.4)** (2026-12-03). This document states the contract
> CipherOcto requires of the replication apply path in the Stoolap fork: what a peer
> must be able to believe about the state it holds after it applies a writer's log.
> It specifies the requirement, not the fork's internals; the fork implements it under
> its own process, and the cipherocto-side work lands with the missions named in
> §Implementation Phases.
> **Author:** @mmacedoeu
> **Maintainer:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review
> Process. Sixteen rounds of adversarial **code** review of the fork's apply path ran
> against the landed substrate; their findings are recorded in §Adversarial Review.
> **What acceptance means here.** It accepts the **contract**: the twenty-eight
> requirements are stable and approved, and the fork implements them under its own
> process. It does **not** accept the substrate's compliance with them: three
> requirements the substrate does not yet meet stay **owed** in §What has landed, and
> RFC-0977's Rule S9 stays blocking until they are met. As of v1.0.4 three are
> owed: R24, R26 and R27.

## Authors

- @mmacedoeu

## Maintainers

- @mmacedoeu

## Status

**Accepted (v1.0.4) — 2026-12-03.**

**What this RFC is.** RFC-0977 states the propagation model and, in its
§Substrate Requirements, states ten requirements (S1–S10) on the replication apply
path. Those ten are a summary. This document states the contract in full: **twenty-eight
requirements**, the algorithms that satisfy them, the defects of the current apply path
that make them necessary, and the test vectors that make them falsifiable.

**Where it lives.** The apply path is in the Stoolap fork, but the requirement is
CipherOcto's — the fork's replication is a substrate this tree builds guarantees on
top of. The tree already has the precedent for this shape of document: the Cairo/STWO
recipe (`docs/architecture/zk-stwo-cairo-executable-recipe.md`) states how the fork's
proof system must be driven, and it lives here. **The fork's own documentation tree is
the fork's; the documents this programme produces about the fork live here**, and they
follow this tree's rules.

**What it amends.** On acceptance, this RFC amends RFC-0977's §Substrate Requirements.
Amendment 1 replaces **Rules S1–S8 only**, with a pointer to the requirements stated
here. **Rules S9 and S10 are not replaced**: S9's blocking semantics and S10's per-peer
and persistence limbs survive, because the first review round found that a pointer to
this RFC's requirements does not carry them. A requirement that this document names is
not the same as a requirement that this document **blocks on**.

**What the first review round found.** A five-lens adversarial review of the fork's
apply path ran on 2026-11-29, and it did not merely add evidence to v0.1's defect list
— it found that v0.1's contract was itself incomplete. Eight CRITICAL and fifteen HIGH
findings against the contract, and the finding that mattered most was the simplest:
v0.1's amendment would have replaced RFC-0977's blocking rule with a pointer to a set
of requirements that were not themselves blocking, so the tree's only guard on the
substrate would have disappeared at the moment the document was accepted. v0.2 closes
every one of those findings. §Adversarial Review records the round and its counts.

**What has landed on the substrate.** The substrate's work lands in the fork's own
repository and under the fork's own process, one slice at a time. The slices are
recorded here in the order they landed, and each one names the version that
recorded it.

**What v0.4 adds.** The substrate's first slice landed. Four of the twenty-one
requirements are now met by the fork's own code: the apply reports what it refused
instead of dropping the entry and reporting success (R9), the crash-recovery path
and the replicated apply are separate modes rather than one behaviour with a flag
on it (R16), a replicated create-table no longer destroys the reader's own table
(R7), and a peer's table name is refused unless it is an identifier under the
fork's own naming rule (R21). The remaining seventeen are wire-format and
state-shape changes, and they are Phases 2 to 5.

**What v0.5 adds.** The substrate's second slice landed, and it closed a gap in
this contract. The reader now tracks the writer's keys per writer epoch: the
watermark it reports is the last **contiguous** key it applied, the holes are
recorded beside it, and it advances only after the apply succeeded and the entry
was written (R10). The entry carries the writer's epoch and the writer's LSN
beside this node's own LSN, and a relayed entry keeps the key it was given (R14's
relay limb). Writing that slice exposed a gap in v0.4: the contract said how the
watermark advances but never said what the applied LSN **starts** at. v0.5 states
the base of the run — the snapshot's cut, or the first entry the reader applied —
and says that the keys below it are not missing, because a reader that joined a
writer's stream partway through does not hold them and must not ask for them. It
also states that the entry carries two ordering numbers in two different spaces,
and that the watermark moves after the durability rather than before it.

**What v0.6 adds.** The substrate's third slice landed: the install is **ordered**,
and idempotent **by content**. The row version now carries the ordering key of
the write that produced it (R3), and the replicated apply installs under the
ordering rule — an older key does not replace a newer version, the same key with
the same content is a replay and a no-op (R5), and the same key with different
content is a conflict and is reported. Writing it sharpened the algorithm: v0.5's
step 8 checked the **content** before the **key**, which meant that a late row
that happened to agree was silently swallowed, and a late row that disagreed was
called a conflict rather than a regression. v0.6 checks the key first, and says
that a key from another writer is not orderable at all.

**What v0.7 adds.** The substrate's fourth slice landed: the serving
side names its **holes** instead of skipping them. The writer can now read a
range and say where the range has a gap in it, and the trait carries both: a peer
that receives a short range can tell a short range from a whole one. The rule for
what is served came with it, and it is the honest one: an entry of a transaction
that **aborted** is not served, because the writer knows it will never commit, and
an entry of a transaction with **no marker yet** **is** served, because the writer
does not know that it will not commit — and dropping it would lose a fact that
nobody can prove is absent.

**What v0.8 adds.** The substrate's fifth slice landed: a snapshot
installs into a **live** reader. Before it, a reader could be given a snapshot file
and hold it as a file: the rows never reached the reader's state, so the reader held
neither the snapshot nor the writer's state at its cut, and it could not say which of
the two it held. The install puts the rows in exactly as the apply puts them in, the
reader's own table is not replaced by the segment's, and every table of one set
shares **one cut** — the cut the reader advertises afterwards, never the writer's
current LSN.

**What v0.9 adds.** The last requirement in the plan — the authority
check — turns out to need something this document did not say: a rule that **both
trees** can read. The substrate has to verify a signature over the row's signed bytes
and check the content address against those bytes, and the signed bytes are the
registry's canonical encoding with the signature slot zeroed. That rule lives in
RFC-0957-A2, on this side of the wall, and the fork cannot see it: the fork has no
Ed25519, and it does not have the record's canonical encoding. v0.9 says so, names
what the shared rule has to be, and says what the substrate needs in order to check
it. Implementing R18 before that rule is pinned would mean the fork guessing at an
encoding, and a revocation that the fork computes a different address for is a
revocation the fork refuses — a failure that looks like a forgery and is not one.

**What v0.10 adds.** The dependency moved, and the refusals reach the **wire**.
The fork's pin on this repository now points at this branch, so the substrate sees
the trait's range read and the two refusal codes, and the substrate's adapter maps
its refusals onto the wire codes that **name** them: a schema drift reaches
`E_SYNC_SCHEMA_DRIFT`, a failed WAL append reaches `E_SYNC_WAL_APPEND_FAIL`, and an
ordering regression reaches `E_SYNC_LSN_REGRESSION`. Until now every refusal was
reported as `E_SYNC_RATE_LIMIT` — "slow down and retry" — for failures that do not
resolve by retrying. The dependency note in §Implementation Phases is resolved
rather than carried. RFC-0862 moves to v1.6.0 for the same change.

**What v0.11 adds.** The authority check's blocker is closed, and it was closed the way everything else the two trees share is closed: the cipherocto tree is the canonical reference, and the substrate depends on it. The revocation record's canonical encoding has **one home** — `crates/octo-protocol`, a leaf that carries neither the storage substrate nor the ZK library — and the substrate reaches it by git, exactly as it reaches `octo-sync`. The two candidate homes were both ruled out: the holder registry's crate depends on the storage substrate, so a substrate depending on it would close a cycle, and the capability crate carries the ZK library, which a database has no business inheriting to check a signature.

The **content address function** is pinned at the same time, because it was the last unnamed thing: BLAKE3-256 over a domain-separated prefix, in the shared crate. A record's signed bytes are its canonical encoding with **two** derived slots zeroed — the signature and the address — because a derived value cannot live inside its own preimage. R18's two clauses are now both checkable and neither is vacuous, and v0.11 says which is which.

**What v0.12 adds.** The authority check **lands**. The substrate's replicated apply now looks the row's authority up — by the column name the shared crate publishes — and hands the bytes over to the shared tree, which checks both clauses: the signature over the signed bytes, and the carried content address against the derived one. The check runs **before** the install, because an installed row is a fact the peer holds, and a check that comes after the install comes too late.

Two rules came out of writing the check. The first is that the column may be **empty only where the table says it may be**: a table that declares the authority column not nullable must arrive with a value in it, so a peer cannot drop the authority out of a row to get past the check. The second is that the bytes are **pinned by a fixture both trees check** — one signed revocation record, committed as bytes, asserted by the cipherocto tree to be what a signed record encodes to and asserted by the substrate to be the bytes the shared crate publishes. A change to the encoding therefore breaks both trees at once and has to be regenerated on both sides deliberately. That is what makes "one home" a checkable claim rather than an assertion.

**What v0.13 adds.** The authority refusal reaches the **wire**. A forged row is not a storage failure and not a backpressure signal: it is a signature that does not hold, and the wire already has a code that says exactly that — `E_SYNC_AUTH_FAIL`. `SyncError` gains `AuthorityInvalid { table, reason }` and maps onto it, so the peer is told the row was forged rather than told "slow down and retry" for a failure that will never resolve. **No new wire code was needed and no code value changed**: the cause was one the code already covered, and what was missing was the route to it. RFC-0862 moves to v1.7.0 for the same change.

**What v0.15 adds.** R4's **refusal** limb lands. The substrate's replicated apply compared an entry's key against the **installed version's** key and not against the **watermark**, so an entry below the watermark whose row the reader did not hold was still applied — and the reader then held a state it had never had, while advertising a watermark that claimed it. The apply now compares against the watermark: an entry at or below it whose content the reader does not hold is **refused and reported**, and an entry whose content is already installed is a replay, and a replay is a no-op. The rule applies to a delete as well as to a write.

**What v0.16 adds.** R14's **persistence** limb lands, and the claim this document made about it was **not true** until the test existed. The limb said the substrate "makes it possible" — a relayed entry is written to the reader's own log with its key intact — and that no test exercised it. Writing the test showed the substrate did not, in fact, make it possible: the reader's rows came back from the restart **without their writer's keys**, so the ordering rule had nothing to compare against and a reader that restarted could let an older entry replace a newer version. The recovery path now carries the writer's key onto the version it recovers, and the watermark itself survives the restart.

Two things had to be true for the test to be honest rather than convenient. The reader must be given the **relay** path, not the peer path: the peer path does not write the entry to the reader's log, and the watermark does not advance over an entry that is not durable. And the stream must carry the **commit marker** the two-phase recovery looks for, because a transaction with no marker never committed and the reader is right to skip it. Both were found by writing the test, not by reading the code.

**What it does not do.** It does not specify the fork's storage semantics, and it does
not implement them. The fork implements the contract under its own RFC and mission
process.

## Summary

A peer that applies a writer's write-ahead log must be able to say **which writer's
state it holds**, and that claim must be true. The fork's apply path today cannot make
that claim: the replay is **unordered** (a row version carries no ordering key, so an
older post-image replaces a newer one), **key-blind** (rows are keyed by a physical
row id, so a peer's row lands on the reader's own row), and **error-silent** (a row for
a table the reader does not have is discarded, and the apply reports success).

The first review round found that the problem is wider than the apply. The path that
**serves** the log is equally broken: a peer can be handed a range with a hole in it
and no error, because the reader that serves the range and the peer that receives it
share a recovery path that quietly skips what it cannot read. The relay that receives
an entry discards the sender's ordering key, writes to memory before it writes to the
log, and reports success when the log write fails. The log writer itself can place two
entries on disk in the opposite order to their sequence numbers, because the buffer is
drained under one lock and the file is written under another. And a peer's commit
sequence is merged into the local commit counter, so a relayed batch moves the local
snapshot-isolation order.

This RFC states the contract that fixes it: rows are addressed by their **key** and
their **columns** are named by the payload rather than by the receiver's own catalog,
applied in the **writer's order**, **idempotently**, **atomically**, with every failure
**reported with a distinguishable cause** and the reader's watermark never advancing
past one — nor over a hole it has not filled. A destructive operation cannot remove
what the reader wrote, and an append-only table refuses one outright. A snapshot can be
installed into a live reader at **one cut** across the tables of a snapshot set. The
reader's watermark is the **writer's** LSN, tracked per peer and across restarts. The
entry's integrity check covers its header, and the revoker's authority travels with
the row it signs.

For CipherOcto, this is the precondition for every propagation guarantee the tree
makes: RFC-0977 propagates a revocation as a row, and a row a peer drops, applies out
of order, or overwrites with a stale copy is not a propagated revocation.

## Dependencies

**Requires:**

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel, the
  `DatabaseSyncAdapter` trait, and the trait's contract that half of these
  requirements restates.
- RFC-0977 (Networking): The Propagation Model — the model this contract serves, and
  the document whose §Substrate Requirements this RFC amends.

**External dependency, outside this repository.** The apply path is in the Stoolap
fork. This RFC states the requirement the fork must meet; the fork implements it
under its own RFC and mission process, and CipherOcto does not specify the fork's
storage semantics.

> **A note on the number 0862.** Four documents carry it: the data-sync protocol named
> above, the writer-election bootstrap, the draft spend-ledger document, and a
> writer-election draft. A bare reference to "RFC-0862" is therefore ambiguous, and
> this document names the title wherever the number alone would be ambiguous.

## Design Goals

| Goal | Target                                                  | Metric                                                                             |
| ---- | ------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| G1   | A peer's state is the writer's state                    | after applying to the writer's LSN `W`, the peer holds the writer's state at `W`   |
| G2   | A replicated fact is never silently lost                | every failure is reported, and the watermark does not advance past it              |
| G3   | A replicated fact never overwrites a local one          | rows are addressed by key, so a peer write and a local write cannot collide        |
| G4   | A stale row never resurrects a fact                     | a row version carries the writer's LSN, so an older post-image cannot win          |
| G5   | A replicated delete never removes what the reader wrote | deletes are applied at the key, and an append-only table refuses them              |
| G6   | A peer can catch up without the log                     | a snapshot installs into a live reader at one cut across the tables                |
| G7   | The peer can say what it holds                          | the watermark is the writer's LSN, and the peer can state it                       |
| G8   | The trait's contract is true                            | the idempotence and LSN clauses are satisfied, not aspirational                    |
| G9   | A hole is never mistaken for a catch-up                 | the watermark advances only across applied entries, never over a gap               |
| G10  | A relayed fact carries its authority                    | the revoker's signature is verified and the content address is checked             |
| G11  | The reader's claim is bound to its session              | the stated watermark is bound to the authenticated session that established it     |
| G12  | An apply is atomic                                      | a batch is all-or-nothing, or the applied prefix ends exactly at the first failure |

## Motivation

### 1. The guarantee this tree makes, and the substrate under it

RFC-0977's promise is that a revocation reaches the peers. A revocation is a row, and
a row is applied by the fork's replay path. The promise is only as strong as that path,
and the path is silent about its own failures.

The registry's own defence — an insert-only tombstone row — covers one failure class
(the stale row that would clear a revocation). Three of the failures are **not
reachable from the consumer's side at all**: a dropped entry is invisible, a row that
overwrote a local row is corruption the consumer cannot detect, and a replicated
delete that removed a local row removes data the consumer never wrote.

### 2. What the apply path does today

The first review round consolidated the defects into **thirty-nine**, grouped by the
path that breaks. The evidence is in the fork; the group is the seam it breaks at.

**The apply — fifteen defects, all of them silent or destructive:**

| #   | Defect                                                                                                | Evidence                                                                                                             |
| --- | ----------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| 1   | A replicated row for a table the reader does not have is **discarded**, and the apply reports success | `engine.rs` — the `if let Ok(store) = self.get_version_store(…)` arm swallows `Error::TableNotFound`                 |
| 2   | A payload that fails to decode is **discarded**                                                       | the same arm swallows the `deserialize_row_version` error                                                            |
| 3   | The relayed row is installed at the **writer's physical row id**, not at its key                      | `engine.rs` — `store.apply_recovered_version(entry.row_id, row_version)`                                             |
| 4   | The peer's row image is mapped onto the **receiver's own** column ids                                 | `version_store.rs` — `index.column_ids()` is the local schema, `row_data.get(col_id)` is the peer's positional image |
| 5   | A column the receiver lacks becomes a **silent NULL**                                                 | `version_store.rs` — `.unwrap_or(Value::Null(DataType::Null))`                                                       |
| 6   | **An older version overwrites a newer one**                                                           | `version_store.rs` — `apply_recovered_version` calls `add_version` and the row version carries no ordering key       |
| 7   | A relayed row becomes **visible before the peer's commit marker**                                     | `engine.rs` — the apply is "without visibility checks", and the `Commit` arm is a separate entry                     |
| 8   | A replicated `Delete` **deletes the reader's own row**                                                | `engine.rs` — `store.mark_deleted(entry.row_id, entry.txn_id)` asks nothing about the row's origin                   |
| 9   | A replicated `CreateTable` **destroys the reader's local rows** in that table                         | `engine.rs` — the arm inserts a brand-new empty `VersionStore` over the existing one, and never closes the old one   |
| 10  | A replicated `TruncateTable` **wipes the reader's local rows** in that table                          | `engine.rs` — `store.truncate_all()` on the reader's own store                                                       |
| 11  | A replicated `DropTable` removes the reader's schema and its store                                    | `engine.rs` — the `DropTable` arm                                                                                    |
| 12  | **No schema-drift detection, and no error for it**                                                    | `engine.rs` — `AlterTable` failures are `eprintln!`-ed                                                               |
| 13  | The **vector WAL operations are no-ops** on apply                                                     | their handlers are placeholders                                                                                      |
| 14  | The apply is **not atomic**: a failure part-way leaves the earlier entries applied                    | `engine.rs` — the `Insert` and `Update` arm has no batch scope and no rollback                                       |
| 15  | The reader's **own** rows are visible to a replicated `Delete` because nothing records their origin   | `version_store.rs` — no provenance is carried on a row version                                                       |

**The relay — seven defects, in the path that receives:**

| #   | Defect                                                                                                                                                                                                                  | Evidence                                                                                               |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| 16  | The relay **overwrites the entry's LSN and chain link** with local ones                                                                                                                                                 | `wal_manager.rs` — `entry.lsn = self.current_lsn.fetch_add(1) + 1` and `entry.previous_lsn = prev_lsn` |
| 17  | The reader's LSN space is therefore **not the writer's**, and the acked LSN is read in the wrong space; **no LSN regression is ever detected**, because nothing compares the entry's ordering key to the reader's state | `engine.rs` — the relay's own comment says the original LSN is overwritten                             |
| 18  | The relay is **not idempotent**: every apply appends a record and advances the LSN                                                                                                                                      | `wal_manager.rs` — `append_entry` assigns a fresh LSN unconditionally                                  |
| 19  | A failure to re-append the entry to the local WAL is **non-fatal**                                                                                                                                                      | `engine.rs` — the failure is a `tracing::warn!` while the apply reports success                        |
| 20  | The apply reaches **memory before the log**, so a crash loses an acknowledged entry                                                                                                                                     | `engine.rs` — the in-memory apply precedes the local WAL append                                        |
| 21  | A relayed **data** entry is never fsynced                                                                                                                                                                               | `wal_manager.rs` — `should_sync` syncs on DDL and on transaction end only                              |
| 22  | The relay's own promise is broken by its own implementation                                                                                                                                                             | `engine.rs` — the doc says "The entry MUST be readable via `read_wal_range` after this call returns"   |

**The log — seven defects, in the path that writes:**

| #   | Defect                                                                           | Evidence                                                                                                        |
| --- | -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| 23  | Concurrent appenders can write the log in **reverse LSN order**                  | `wal_manager.rs` — the buffer is drained under the `buffer` lock, the file is written under the `wal_file` lock |
| 24  | The LSN and the chain link are assigned **before** the bytes are written         | `wal_manager.rs` — the LSN is fetched, and `write_to_file` may then fail                                        |
| 25  | The chain link is a **separate atomic** from the LSN assignment                  | `wal_manager.rs` — `previous_lsn.store(…)` follows `current_lsn.fetch_add`                                      |
| 26  | The **CRC covers only the data portion**; the header is unprotected              | `wal_manager.rs` — `crc32fast::hash(&buf[WAL_HEADER_SIZE..])`                                                   |
| 27  | The bytes that **select the parse and the order** are in that unprotected header | `wal_manager.rs` — `WalFlags::COMPRESSED` selects the parse, `COMMIT_MARKER` selects the commit                 |
| 28  | The table name is **truncated to a `u16`** on the wire                           | `wal_manager.rs` — `self.table_name.len() as u16`                                                               |
| 29  | The LSN is **truncated to an `i64`**                                             | `engine.rs` — `entry.lsn as i64`                                                                                |

**The range — six defects, in the path that serves:**

| #   | Defect                                                                                   | Evidence                                                                                                                |
| --- | ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| 30  | The range that serves a peer **silently drops entries**                                  | `wal_manager.rs` — a truncated read breaks the loop, and a decode failure prints to stderr and skips the entry          |
| 31  | The range's **lower bound is silently raised** to the checkpoint                         | `wal_manager.rs` — `from_lsn == 0` becomes `checkpoint.lsn`                                                             |
| 32  | The range is served by the **recovery** path, which is not a read                        | `wal_manager.rs` — `replay_two_phase` calls `self.flush()?` and stores `current_lsn`                                    |
| 33  | The justification for that is **false**: the documented idempotence check does not exist | `engine.rs` — "the recovery path is idempotent … via the `entry.lsn()` check"; there is no such check and no `fn lsn()` |
| 34  | In-doubt transactions are treated as aborted **in the read path**                        | `wal_manager.rs` — "Treat in-doubt as aborted for safety"                                                               |
| 35  | A log file that cannot be opened is **skipped silently**                                 | `wal_manager.rs` — `Err(_) => return Ok(())`                                                                            |

**The reader's own state — three defects, in the path that merges:**

| #   | Defect                                                                                                                                                | Evidence                                                                                                                                                                               |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 36  | A peer's commit sequence is **merged into the local commit counter**                                                                                  | `registry.rs` — `recover_committed_transaction` CAS-maxes `next_sequence` with the remote LSN                                                                                          |
| 37  | A peer's transaction id **shares the namespace** with the local ones; and **there is no public path to install a remote snapshot** into a live reader | `registry.rs` — `snapshot_seqs.lock().insert(txn_id, commit_seq)`, so a relayed commit can make a local transaction visible; the only snapshot loader is private and runs once at open |
| 38  | The table id is a **32-bit truncation** described as 128-bit collision-resistant, and the first name wins                                             | `sync_adapter.rs` — `BLAKE3-256(table_name)[0..4]`, and a collision keeps the first table                                                                                              |

**Defects 30 through 35 are the ones a peer cannot detect.** The others corrupt the
reader's state visibly, if anyone looks. These six make the **serving** side lossy: a
reader that has correctly applied everything it was given may still be missing entries,
and the peer that asked for them was told it had them.

**The filesystem — one defect, and it is the only one that leaves the database:**

| #   | Defect                                                                                            | Evidence                                                                                                                                                                                                                            |
| --- | ------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 39  | A **peer-supplied table name becomes a filesystem path**, with no validation anywhere in the fork | `engine.rs` — `pm.path().join("snapshots").join(&table_name)` on the `entry.table_name` from the WAL, and `snapshot_dir.join(table_name)` followed by `create_dir_all`; a search of `src/` for a table-name validator finds nothing |

Defect 39 is the one defect in this document that reaches **outside** the database.
Every other one corrupts the reader's state, which is bad. This one lets a peer name
a table `../../../../somewhere/else` and have the reader **create directories outside
its own data directory** and write snapshot files into them, or read an arbitrary
path in search of an index graph. The name arrives in the entry's data portion as
length-prefixed bytes; the fork truncates it to a `u16` and otherwise accepts it as
it is, and it becomes a key in the schema map, and the schema map's keys become path
components.

R21 closes it, and the fix is not to sanitise a path — it is to refuse a name that is
not a valid identifier, using the same rule the substrate already applies to a table
created locally. The rule exists; the replicated path does not use it.

### 3. The reader cannot say what it holds

The reader's `current_lsn()` is a local counter that stays `0` with persistence
disabled, and the relay assigns each entry a _new_ local LSN. The trait's contract —
"MUST be idempotent", "MUST NOT advance the LSN counter on replay", "MUST advance
`current_lsn()` if the applied entry's LSN exceeds the current value" — is not met on
any of the three clauses, and the fork's own test suite says so in a comment: _"apply_wal_entry doesn't bump the LSN counter on the reader side"_.

That comment is itself wrong, which is the point. The relay path **does** advance the
counter, because the relay re-appends the entry to the reader's own log. The suite
documents a behaviour that does not exist, and discards the value with `let _ =
reader_lsn;`. A test that asserts a falsehood about the defect it is next to is
worse than no test: it makes the defect look measured.

### 4. The suite asserts acceptance, not state

`tests/l2_adapter_integration.rs` writes ten rows on a writer, applies them on a
reader, and asserts that the apply returned `Ok`. It never checks the reader's
**contents**. Every defect above passes the present suite.

The review counted this precisely: of the twelve requirements v0.1 stated, **none** was
pinned by any test in the fork. The suite asserts four things — that an apply returns
`Ok`, that bad magic returns `DecryptionFailed`, that a closed engine returns
`BackendNotReady`, and that the `TableId` mapping is deterministic. Three of those four
assert the behaviour the contract calls a defect. One test — a reader applying a
writer's rows to a reader that has **no such table** — asserts `Ok`, so a conforming
implementation of R9 would fail the fork's own suite. The suite pins the defect.

## Roles and Authorities

| Role          | Identifier                                  | Authority Scope                      | Lifecycle                                       | Source/Ref                      |
| ------------- | ------------------------------------------- | ------------------------------------ | ----------------------------------------------- | ------------------------------- |
| The writer    | the node holding the registry's writer role | write (the rows that are replicated) | stateless per node; designated by configuration | RFC-0862 §Roles and Authorities |
| The reader    | a member of the writer's peer set           | read, and apply the writer's log     | stateless per node; membership is configured    | RFC-0977 Rule M1                |
| The revoker   | the node holding the registry's issuer role | sign a revocation, and only that     | stateless per node; designated by configuration | RFC-0977 §Roles and Authorities |
| The substrate | the Stoolap fork                            | the apply path's behaviour           | stateless per process                           | this RFC                        |
| The transport | the overlay                                 | carries the entries                  | per session                                     | RFC-0852                        |

### Role/Authority Coverage Table

| Role          | Identifier              | Authority Scope                  | Lifecycle                                       | Source/Ref                      |
| ------------- | ----------------------- | -------------------------------- | ----------------------------------------------- | ------------------------------- |
| The writer    | `SyncNodeId` (RFC-0862) | write                            | stateless per node; designated by configuration | RFC-0862 §Roles and Authorities |
| The reader    | `SyncPeerId` (RFC-0862) | read, apply                      | stateless per node; membership is configured    | RFC-0977 Rule M1                |
| The revoker   | the issuer's key        | sign a revocation, and only that | stateless per node; designated by configuration | RFC-0977 §Roles and Authorities |
| The substrate | the fork's apply path   | the guarantees in §Specification | stateless per process                           | this RFC                        |
| The transport | the overlay             | carries the entries              | per session                                     | RFC-0852                        |

**The reader trusts the writer, and the reader checks the revoker.** The peer set is
configured and the writer is authenticated by the mission key (RFC-0862). This RFC
assumes that and does not restate it; what it states is what the substrate must do
**after** the transport has authenticated the writer.

The revoker is a second authority, and R18 is about it. A row that a peer applies may
carry a revocation, and the revocation's authority is the **revoker's** signature over
the row's signed bytes — not the writer's identity. The writer is trusted to write
rows; the writer is not trusted to forge a revocation, and the substrate is required to
check the difference. It needs no knowledge of what a revocation is for that check to
be meaningful: it needs to know which bytes are signed, and it needs a signature
verification it can perform.

## Specification

### System Architecture

```mermaid
graph LR
    subgraph Writer["The writer"]
        W["Registry"]
        L["WAL<br/>(writer's LSN)"]
        W --> L
    end

    subgraph Reader["The reader"]
        D["Its own database"]
        K["Key-addressed apply"]
        P["Watermark<br/>(the writer's LSN)"]
        K --> D
        K --> P
    end

    L -- "entries, in the writer's order" --> K
```

The reader holds two things the substrate must let it hold: **the writer's state**, and
**the writer's LSN**.

### The requirements

The first review round found that v0.1's twelve requirements were insufficient: a
conforming implementation could satisfy all twelve and still lose a fact. The table
below is v0.2's answer, and each requirement names the defects it closes.

| #   | Requirement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Closes     |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| R1  | The replicated apply **MUST** address a row by its **key** — the table's key columns, as their values — and MUST NOT address it by a physical row id.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | 3, 8       |
| R2  | The apply **MUST** map the entry's column values by the **column names or ids the entry carries**, and MUST NOT map them positionally against the receiver's own catalog.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | 4, 5       |
| R3  | A row version **MUST** carry the **ordering key** of the write that produced it, and an entry whose ordering key is older than the installed version's MUST NOT replace it. The installed version's ordering key **MUST** advance when a later entry carries the same content, so that the reader's statement about where the row sits in the writer's order is never behind the writer's.                                                                                                                                                                                                                                                                                                                                                                                                                        | 6, 7       |
| R4  | An entry whose ordering key is at or below the applied watermark **MUST** be refused and reported, unless its content is already installed — in which case it is a no-op — or unless the **installed version's** ordering key is **older** than the entry's, in which case the ordering rule decides. The watermark's refusal MUST NOT take away the answer the ordering rule gives.                                                                                                                                                                                                                                                                                                                                                                                                                              | 17, 18     |
| R5  | The apply **MUST** be idempotent by **content**, where content is the canonical encoding of the post-image — the operation, the key values and the non-key column values, in the table's column order — so that a delete and a re-insert are two contents and not one. Replaying an entry MUST leave the state unchanged and MUST NOT advance the watermark.                                                                                                                                                                                                                                                                                                                                                                                                                                                      | 32, 33     |
| R6  | The apply **MUST NOT** create two rows under one key. A key conflict **MUST** be resolved by the ordering rule and never by a blind write, and the indexes **MUST** be updated through the store's own path rather than written directly. Finding the row, choosing its number and installing its version **MUST** be **one step**: two applies that arrive at the same time MUST NOT both find the row missing and each install a row of its own.                                                                                                                                                                                                                                                                                                                                                                | 4, 15      |
| R7  | A replicated `CreateTable` for a table the reader already has **MUST NOT** replace the reader's state in that table, and a replicated `TruncateTable` or `DropTable` **MUST NOT** remove the reader's rows in it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | 9, 10, 11  |
| R8  | "The schema matches" **MUST** mean: the same key columns, the same column names, and the same types, in any order. Any other difference is a drift, and a drift MUST be reported and MUST leave the reader's schema alone.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | 12         |
| R9  | Every failure **MUST** be reported with a **distinguishable cause** — a machine-readable error the consumer can act on — and not merely logged. The error surface MUST carry at least: decode failure, missing table, schema drift, key conflict, ordering regression, integrity failure, and equivocation.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | 1, 2, 12   |
| R10 | The watermark **MUST NOT** advance past a failure, and MUST NOT advance **over a gap**: it advances only to the last **contiguous** successfully applied entry, and a hole **MUST** be recorded. A key that arrives **below** the run the reader opened **MUST** move that run lower, **MUST** name the hole, and **MUST** drop the watermark below it: the reader MUST NOT claim a completeness it does not have. A refused entry below the run **MUST** be named as one of the entries to ask for again, so that the refusal loses nothing. The **naming** of a hole MUST be bounded — in total, not only per gap: the named holes of an epoch MUST NOT grow with the number of entries a peer sends, a hole too wide to name MUST be recorded as a range, and the watermark MUST NOT move over a range either. | 30, 31, 34 |
| R11 | A batch of entries **MUST** be applied **all-or-nothing**, or the applied prefix MUST end exactly at the first failure and the watermark MUST sit at that boundary. A partial apply MUST be detectable.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | 14         |
| R12 | A replicated `Delete`, `TruncateTable` or `DropTable` **MUST NOT** remove a row the reader wrote, and an append-only table **MUST** refuse all three.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | 8, 10, 11  |
| R13 | A public path **MUST** exist to install a snapshot into a live reader. Every table installed from one snapshot set **MUST** share one cut, and the watermark advertised after the installation **MUST** be that cut — never the writer's current LSN. The snapshot's rows **MUST** be addressed by their **key** and take the **reader's** own row numbers, and a row the reader wrote **MUST NOT** be replaced by the snapshot.                                                                                                                                                                                                                                                                                                                                                                                  | 37         |
| R14 | The watermark a reader advertises **MUST** be the **writer's** LSN, tracked **per peer** and **persisted across restarts**. The relay MUST NOT overwrite an entry's ordering key with a local one, and MUST NOT renumber the entry it receives. A node's cut for **its own** writer **MUST** be its own position in **its own** number space, and MUST NOT be the log's LSN: the log counts the entries the node relays as well, and a cut in that space overshoots the writer's true position.                                                                                                                                                                                                                                                                                                                   | 16, 17, 19 |
| R15 | An entry **MUST** carry an integrity check that covers the **header and the payload**, and that check **MUST** be cryptographic — a keyed MAC, or a hash bound to the peer's session key. A bare CRC is not sufficient, and the bytes that select the parse and the ordering key **MUST** be inside it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | 26, 27, 28 |
| R16 | The replicated apply **MUST** be a **separate entry point** from crash recovery, with its own semantics: recovery replays the engine's own log and treats an in-doubt transaction as aborted, and a replicated apply does neither.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | 7, 34      |
| R17 | A reader **MUST** be able to state, per peer, which writer LSN it holds, and that statement **MUST** be bound to the authenticated session that established it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | 30, 31     |
| R18 | The apply **MUST** verify the revoker's signature over the row's signed bytes and **MUST** check that the row's content address matches those bytes. A row whose signature does not verify MUST NOT be attributed, and MUST NOT be applied as though it were.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | —          |

> **Which rows R18 covers.** R18 is about a row that **carries** an authority — a
> row with the `authority` column — and the substrate's check is a no-op for a table
> without that column. The registry's `revocation_events` table carries the record's
> own fields instead (the signature, the revoker's key and the content address), and
> the **registry** verifies them when it reads the row, withholding the attribution
> when the verification fails. The reason is stated in RFC-0977 Amendment 5: a row
> refused by this gate never reaches the registry, so the capability would not be
> revoked at the peer at all — and a revocation that does not reach the peer is a
> revocation that did not happen.
> | R19 | An applied entry **MUST** be bound to the authenticated session's peer identity, and the ordering key **MUST** carry a **writer epoch**, so that a writer rotation resets the number space instead of making every new entry look like a regression. | 17, 18 |
> | R20 | Two different entries for the same writer and the same ordering key **MUST** be detected and reported as equivocation. The reader MUST NOT silently resolve the conflict by arrival order. The check that reads a writer position and the record that takes it **MUST** be **one step**, and an apply that failed **MUST** give the position back. | 17, 18 |
> | R21 | A name that arrives from a peer **MUST NOT** become a component of a filesystem path. A replicated table's name MUST be validated against the identifier rules the substrate applies to a locally created table, and a name that is not a valid identifier MUST be refused and reported. | 39 |
> | R22 | A replicated write **MUST NOT** replace a row the reader wrote, and **MUST NOT** install onto the number such a row holds — not even as a resurrection of a row the reader deleted. A key the reader deleted **MUST** stay the reader's: a peer's write under that key **MUST** be refused. The number a replicated row takes **MUST** be the reader's own, and a number the reader already gave to something else **MUST NOT** be reused. A local commit **MUST NOT** take a peer's row's place as a new row. A local **edit** of a row the reader holds is not a replacement of a peer's row: the reader edits its own copy, and the peer keeps its own version. | — |
> | R23 | The opening of a writer's run **MUST** be a cut the writer attested — a snapshot's cut, or a starting point the writer published for that epoch. A reader that opened a run at an entry it merely received **MUST NOT** report that it holds the writer's state there, and the keys below the opening **MUST** be named as missing unless a snapshot covers them. | — |
> | R24 | The reader **MUST** record the peer that established each writer epoch, and **MUST** refuse an entry whose epoch was established by a different peer — unless the entry carries the same content as one already applied for that epoch, which is a relay of the same writer's entries. The refusal **MUST** be reported with a distinguishable cause. The reader **MUST** bound the number of writers it tracks, because the epoch arrives from a peer, and **MUST** check the bound **before** it creates any state for a writer. The bound **MUST NOT** be met by forgetting a writer's bookkeeping: a reader that forgets what it was missing does not know what it is missing, and the next entry for that writer opens a fresh run that lets the reader claim to hold the writer's state from that key on — a claim the reader cannot make. The reader **MUST** refuse a writer beyond its bound, **MUST** report the refusal with a distinguishable cause, and **MUST NOT** create any state for the writer it refuses. | — |
> | R25 | The replicated apply **MUST** verify the entry's cryptographic check — over the header and the payload — **before** it touches the reader's state, and **MUST** refuse an entry whose check does not verify, reporting the integrity failure. The check's bytes **MUST** reach the substrate's replicated entry point, so that no caller can apply an unauthenticated entry. | — |
> | R26 | The record of an applied position's identity **MUST** be retained for as long as the reader may receive an entry for that position, and **MUST** be persisted across restarts. An entry for a position whose identity is no longer retained **MUST** be refused and reported as unverifiable, and **MUST NOT** be applied. | — |
> | R27 | An entry the reader can never apply — one that names a row the reader does not hold and may not hold — **MUST** be reported with a distinguishable cause, and **MUST** be recorded as permanently inapplicable, so that it does not hold the writer's run open and the reader does not claim a hole it can never fill. | — |
> | R28 | A **length** that arrives from a peer MUST be bounded **before** the reader allocates against it — in an entry, in a snapshot row, and in the size prefix of a compressed payload — and the bound MUST be enforced before the allocation, not after it. A row of a snapshot that cannot be read MUST be **reported**, and a snapshot the reader cannot read whole MUST NOT be installed: a snapshot installed without a row claims the writer's state at the cut and does not hold it. | — |

**How the requirements relate to RFC-0977's rules.** The correspondence is not one to
one, and this document does not pretend otherwise. RFC-0977's Rules S1–S10 are the
cipherocto-side summary; R1–R28 are the substrate-side statement. **Rules S9 and S10
are not replaced by this document** — see Amendment 1 and Appendix A — so the blocking
semantics and the per-peer persistence survive the amendment intact.

Twelve of the twenty-eight requirements correspond to a rule RFC-0977 named. Sixteen do
not, and they are the sixteen the review found the summary was missing: the **atomicity**
of an apply (R11), the **contiguity** of the watermark (R10), the **integrity** of the
entry (R15), the **definition** of a schema match (R8), the **distinguishable cause**
of a failure (R9), the **authority** of a relayed row (R18), the **session binding**
and the writer epoch (R19), the **detection of equivocation** (R20), the **name
that never becomes a path** (R21), the **reader's own row, number and key** (R22), the
**attested opening of a run** (R23), the **binding of an epoch to the peer that
established it** (R24), the **verification of the entry's own check** (R25), the
**retained record of an applied position** (R26), the **entry that can never be
applied** (R27), and the **bounded length a peer sends** (R28).

### Data Structures

The contract requires four things the substrate does not have.

**A row's identity is its key.** The physical `row_id` is an allocation detail of the
node that wrote the row and has no meaning to a peer:

```rust
/// A row's identity in the replicated path is its key, never its physical
/// slot.
pub struct RowKey {
    /// The table's key columns, in schema order, as their stored values.
    pub values: Vec<Value>,
}
```

**A row version carries the writer's ordering key**, so that an older post-image
cannot replace a newer one:

```rust
/// The writer's ordering key, carried on the row version so that the apply
/// can refuse an entry that is older than what is installed.
pub struct WriterLsn(u64);

/// The writer's epoch, carried alongside the LSN so that a writer rotation
/// resets the number space instead of making every new entry look like a
/// regression.
pub struct WriterEpoch(u64);
```

**The reader's replication state** is separate from the engine's local WAL counter,
because the two are different number spaces, and it is **per peer**, because a reader
may replicate more than one writer:

```rust
/// What a reader knows about the writer it replicates.
#[derive(Clone, Debug, Default)]
pub struct ReplicationState {
    /// The writer's epoch this state belongs to.
    pub writer_epoch: u64,
    /// The last **contiguous** writer LSN that has been applied, in the
    /// writer's number space.
    pub applied_writer_lsn: Option<u64>,
    /// The watermark this reader advertises to the writer.
    pub watermark: u64,
    /// The gaps in the applied range. A non-empty gap set means the reader
    /// does **not** hold the writer's state at `applied_writer_lsn`, and the
    /// watermark must not claim that it does.
    pub gaps: std::collections::BTreeSet<u64>,
    /// The cut each replicated table was installed at.
    pub table_cuts: std::collections::BTreeMap<String, u64>,
}
```

**A gap is a hole in the applied range.** v0.1's scalar watermark could not express
one, and a scalar that cannot express a hole will step over it:

```rust
/// One hole in the applied range, given as its inclusive bounds.
pub struct ReplicationGap {
    /// The first LSN of the hole.
    pub from: u64,
    /// The last LSN of the hole.
    pub to: u64,
}
```

**An append-only table** is a property of the schema, so that "a revocation is never
cleared" is a property of the data rather than of a write path:

```rust
/// A table whose rows are only ever inserted.
pub struct AppendOnlyTable {
    /// The table's name.
    pub name: String,
}
```

The fork has the notion now. The kind is a property of the **schema**, so it travels
with the schema and a reader learns it from the replicated DDL; the DDL clause that
declares it is `APPEND ONLY`. The kind is a byte at the end of the serialized schema,
and a schema written before the kind existed carries none — and a schema with no kind
is a mutable one.

**A relayed row carries its authority.** The revoker's signature rides inside the
row, and the row's content address is what the signature covers:

```rust
// crates/octo-protocol/src/revocation.rs
/// The address of a row's signed bytes, in the registry's domain.
pub struct ContentAddress([u8; 32]);
```

R18 makes the substrate verify both. The substrate does not need to know what a
revocation is: it needs to be able to check that the bytes it is about to install
match the bytes somebody signed, and that the signature over them verifies.

**The type and its functions live in one place, and the substrate reaches it.** The
canonical encoding of the signed bytes, the content address function, and the check
are all in `crates/octo-protocol`, and the substrate depends on that crate by git. A
peer that computed the signed bytes differently would compute a different content
address for the same revocation and refuse it — a failure that looks exactly like a
forgery, and is not one.

**The authority rides in a column, and the column's name is a protocol rule.** The
substrate looks the column up **by name**, so the row's shape is part of the
contract and not a storage detail:

```rust
// crates/octo-protocol/src/revocation.rs
/// The column a relayed row carries its authority in.
pub const AUTHORITY_COLUMN: &str = "authority";
```

A table without the column carries no authority, and no check is made. A table
**with** the column may leave it empty only where the table says it may be: a
column declared not nullable must arrive with a value in it. That asymmetry is
what stops a peer from dropping the authority out of a row to get past the check.
A row whose authority does not verify is **refused and reported** — never
installed as though it were.

### Algorithms

**The replicated apply:**

```text
1. Verify the entry's integrity check over its header and its payload. A failure is
   reported, and the watermark does not advance.
2. Check the entry against the session: the peer identity MUST be the one the
   session authenticated, and the writer epoch MUST be the one this reader is
   tracking. A mismatch is reported as equivocation or as a regression, and the
   watermark does not advance.
3. Decode the entry. A decode failure is reported, and the watermark does not
   advance.
4. If the entry's ordering key is at or below the applied watermark, the entry is a
   replay or a regression. If the entry's content is already installed, it is a no-op
   and the watermark does not move. Otherwise it is a regression — reported, and the
   watermark does not advance.
5. Resolve the row's key from the post-image and the table's schema. If the table is
   not replicated by this reader, the entry is **reported, and the range aborts at
   this entry**. It is not skipped: skipping it would let the watermark advance over
   a hole, which is the defect this contract exists to close.
6. If the table is missing, report it. If the schema does not match, report the
   drift. Neither advances the watermark, and the range aborts here.
7. Map the entry's column values by the column names or ids the entry carries, not by
   position against the reader's own catalog.
8. If the operation is an insert or an update:
   a. Look up the row at the key.
   b. If there is none, install the post-image at that key.
   c. If there is one and the entry's ordering key is **older** than the installed
      version's, the entry is a **regression**: it is refused and reported, and the
      installed version stays. The content does not enter into it — a row that
      arrives late does not get to say that it happens to agree.
   d. If there is one and the ordering keys are the **same**: the content is
      identical, so it is a replay and a no-op; the content differs, so it is a
      **key conflict** — reported, and neither version is applied.
   e. Otherwise the entry's ordering key is greater, so the entry replaces the
      installed version, and the installed version records the ordering key it
      superseded.
   f. A key from **another writer** is not orderable against this one: the two
      number spaces are separate, and neither is older than the other. It is
      reported, not resolved by guesswork.
9. If the operation is a delete:
   a. If the table is append-only, refuse it.
   b. If the ordering key is older than the installed version's, it is a regression:
      refused and reported, and the row stays.
   c. Otherwise delete the row at the key — never at a physical row id, and never a
      row the reader wrote.
10. If the operation creates a table:
   a. If the table exists and the schema differs, report the drift.
   b. If the table exists and the schema matches, do nothing — the reader's rows in
      that table are not replaced.
   c. Otherwise create the table.
11. If the operation truncates or drops a table:
   a. If the table is append-only, refuse it.
   b. Otherwise apply it.
12. Make the row durable before the apply is acknowledged: the entry is written to
   the reader's log and the write is confirmed. A failure to write is reported, and
   the watermark does not advance.
13. Advance the applied writer LSN to the entry's ordering key, and the watermark with
   it, **only when the entry is contiguous with the applied range**. If the entry's
   ordering key is not the applied LSN plus one, record a gap and leave the watermark
   where it is.
```

**The base of the run.** The applied LSN has an initial value, and the contract has to
say what it is, because contiguity is measured against it. The applied LSN opens at the
**base**, and the base is a cut the writer **attested**. It is one of three things:

- the **cut** a snapshot installed, when the reader joined by a snapshot (R13), or
- the **point the writer published** for that epoch, when the writer's log was
  truncated and the reader joined by the log (R23), or
- the **epoch's own first key**, which is the writer's run from its beginning: a
  writer's number space starts at one, so a run that opens at one has nothing below
  it, and there is no retired history to mistake for a hole.

The keys below the base are **not missing**. A reader that joined the writer's stream
partway through does not hold them and never will, and a reader that reported them as
missing would ask for a range that the writer has already retired. A gap is a hole
**inside** the run, never a hole the reader was never meant to have.

**An opening the reader assumed is not a base.** The reader opens its run at the
first entry it applied when nothing has attested that key, and that opening is not
one the writer attested: the reader cannot tell "the writer's log does not go back
that far" from "I have not received it yet". So the reader names the keys below the
opening as **missing** — it does not know that they are retired — and it does not
report that it holds the writer's state there (R23, TV-0978-24). When the writer's
published start arrives, the opening is attested, the keys below it are the writer's
retired history, and the reader stops asking for them (TV-0978-25).

This also means the writer's keys are measured per **writer epoch**. A writer rotation
starts a new number space, and the reader tracks the two runs separately, so the new
writer's first entry is applied rather than refused as a regression (R19, TV-0978-21).

**The entry carries the writer's key.** The entry holds **two** ordering numbers, and
they are in two different spaces:

- this node's **local LSN**, which is this node's own chain and the range space this
  node serves from, and
- the **writer's ordering key**, which is the writer's space, and the one the reader's
  watermark is measured in.

An entry that arrives from a peer keeps the key it was given. A relay that renumbers it
makes the peer's watermark and the peer's order two different things, and no reader can
tell which one it is looking at (R14).

**The watermark moves after the durability, not before it.** The apply is acknowledged
only when the row is durable, and the watermark advances after that, never before it.
A reader that advanced its watermark over an entry it could not write would advertise a
state it does not hold and would never ask for that entry again (R10, Rule L1).

**The range that serves a peer.** The serving side is half the contract: a reader that
loses an entry on the way out is as lossy as one that loses it on the way in.

```text
1. Serve the entries in the requested range from the log, in the writer's order.
2. The served entries MUST be contiguous. A hole in the log MUST be reported as a
   hole, not skipped: an entry the server cannot read is an entry the peer must know
   it is missing.
3. Every entry served MUST carry the integrity check that covers its header and its
   payload.
4. The response MUST state the writer's ordering key of the last entry served, and
   MUST state any gap in the range.
```

**The snapshot installation:**

```text
1. Decode the segment. A decode failure is reported.
2. Install the segment's rows by key, exactly as the apply does, so that a segment
   and a log range cannot disagree about a row's identity.
3. Set the table's cut to the segment's cut.
4. The cut is the writer's LSN at the snapshot. Every table installed from one
   snapshot set carries that same cut, and the watermark a reader advertises after
   the installation is that cut — never the writer's current LSN.
5. The snapshot's cut and the watermark it installs are the same number. A reader
   that has installed a snapshot at a cut advertises that cut, and the gap between
   the cut and the writer's current LSN is re-requestable.
```

**The separation from crash recovery.** The engine's local recovery replays the
engine's **own** log. That path is correct today and is not what this contract
changes. The replicated apply MUST therefore be a **separate entry point** with its own
semantics, because the two differ in ordering (recovery has one writer; replication
has one writer and many readers), in keying (recovery knows the row ids it wrote;
replication does not), and in error handling (recovery's missing table is local
corruption; replication's is a peer's drift). They differ in a fourth way, which the
review found: **recovery may treat an in-doubt transaction as aborted, and a
replicated apply may not.** An entry whose commit marker has not arrived is not an
aborted entry; it is an entry the reader has not been told about, and dropping it from
a range the peer is waiting for loses a fact that nobody can prove is absent.

### Lifecycle Requirements

The actors are stateless per node. The stateful actor is the **reader's replication
state**, and it has exactly two transitions: it advances on a successful apply, and
it does not move on a failure. There is no state in which the reader believes it holds
the writer's state at an LSN it has not applied.

**Rule L1 (the watermark only advances on a success).** The watermark is the reader's
claim about the writer's state, and a claim is withdrawn by a failure. A reader whose
apply failed MUST NOT advertise a watermark past the failure.

**Rule L2 (the watermark only advances across a contiguous range).** A reader that has
applied entries 1 through 10 and 12 through 20 does not hold the writer's state at 20,
and it MUST NOT say that it does. The gap is recorded, the watermark stays at 10, and
the gap is re-requestable. This rule is what the scalar watermark of v0.1 could not
express, and its absence is what let a dropped entry be stepped over.

**Rule L3 (the watermark is per peer, and it survives a restart).** The reader's
watermark is a claim about one writer, so it is keyed by that writer, and it is
persisted — a reader that restarts does not forget what it has applied, because
forgetting is how a replay gets in. The engine's local LSN counter is not the
watermark and MUST NOT be used as one.

### Determinism Requirements

- The apply is a pure function of (entry, the reader's state, the table's schema).
- The key resolution is a pure function of the post-image and the schema.
- The column mapping is a pure function of the entry's column names and the schema.
- The watermark advances by the entry's ordering key and by nothing else.
- **No wall clock** appears in the apply, the installation, or the watermark. The
  entry's timestamp is the writer's and is informational.
- **Equivocation is detected, not resolved.** Two readers that receive two different
  entries for the same writer and the same ordering key MUST both report the
  equivocation, and neither MAY resolve it by arrival order — a reader that resolves
  it by arrival order and a reader that resolves it by LSN hold different state, and
  both satisfy every other rule in this document.

### RFC-0008 Execution Class Mapping

| Operation                                             | Class | Rationale                                                                                               |
| ----------------------------------------------------- | ----- | ------------------------------------------------------------------------------------------------------- |
| Apply a replicated entry                              | A     | the result is determined by the entry and the reader's state; two readers applying the same entry agree |
| Resolve a row's key                                   | A     | a pure function of the post-image and the schema                                                        |
| Advance the watermark                                 | A     | a function of the applied entries                                                                       |
| Install a snapshot segment                            | A     | the same, in bulk                                                                                       |
| The substrate's own commit, checkpoint and compaction | B     | the substrate's internal maintenance, outside the replicated contract                                   |

### Error Handling

Every failure in the replicated path is reportable, and the reportable set is:

| Condition                                             | Behaviour                                                                                      | The watermark                 |
| ----------------------------------------------------- | ---------------------------------------------------------------------------------------------- | ----------------------------- |
| The entry's integrity check fails                     | reported as an integrity failure; the reader's state is unchanged                              | does not move                 |
| The entry's payload does not decode                   | reported as a decode failure; the reader's state is unchanged                                  | does not move                 |
| The entry names a table the reader lacks              | reported; the reader says which table; the range aborts                                        | does not move                 |
| The entry's schema does not match                     | reported as a drift; the reader's schema is left alone; the range aborts                       | does not move                 |
| The entry's key holds a different row                 | reported as a conflict, unless the entry's ordering key is greater, in which case it replaces  | moves on success              |
| The entry's ordering key is at or below the watermark | reported as a regression, unless the content is already installed, in which case it is a no-op | does not move on a regression |
| The entry's ordering key is not contiguous            | the gap is recorded and the entry is applied; the peer is told about the gap                   | does not move                 |
| Two entries share one ordering key                    | reported as equivocation; neither is applied                                                   | does not move                 |
| The entry deletes from an append-only table           | refused                                                                                        | does not move                 |
| The entry's signature does not verify                 | the row is not attributed and is not applied as though it were                                 | does not move                 |

The substrate's current error surface carries **two** variants with a `String`, which
is why the adapter cannot distinguish causes and maps an apply failure to
`BackendNotReady`. The trait's error type is better than v0.1 said in one respect and
worse in another, and both matter:

- The trait's `SyncError` **does** carry an LSN regression, with the expected and the
  actual value. The fork has never produced it — the adapter maps only `from > to` to
  `InvalidLsnRange` and has no other branch.
- The trait's `SyncError` has **no** schema-drift variant. The code
  `E_SYNC_SCHEMA_DRIFT` exists, but in a different enum — the wire error type — and
  that enum's own documentation says the drift is "Fired by the envelope handler, NOT
  by the adapter". So the substrate has no way to report a drift today, and R9
  requires it to have one.

This is the correction v0.2 makes: v0.1 asserted that the trait's error type
"already carries the two that matter most — an LSN regression and a schema drift". The
first is true. The second is not, and a contract that rests on an error variant the
substrate cannot produce is a contract with no error surface at all.

## Performance Targets

| Metric                         | Target                     | Notes                                                                     |
| ------------------------------ | -------------------------- | ------------------------------------------------------------------------- |
| Apply one entry                | ≤ 1 ms                     | one key lookup, one comparison, one index update                          |
| Key resolution                 | O(log n)                   | the table's key index                                                     |
| The ordering check             | O(1)                       | one comparison against the installed version's ordering key               |
| The column mapping             | O(columns)                 | one lookup per column by name, not by position                            |
| The integrity check            | O(entry)                   | one keyed verification over the header and the payload                    |
| The reader's replication state | O(1) + O(gaps) + O(tables) | one ordering key per peer, one gap per hole, one cut per replicated table |
| Snapshot installation          | O(rows)                    | the same work as the apply, in bulk                                       |
| Serving a range                | O(entries)                 | the range's bytes, and nothing more                                       |

**No target regresses.** The added work per entry is one index lookup, one comparison,
one column-name lookup per column, and one keyed verification.

**The reader's log grows at the writer's rate.** This is stated here because the
adversarial review's category table points at this section for it, and v0.1 pointed at
a note that did not exist. The bound is the substrate's to set, and the contract's
requirement is that it be a bound: a reader that replicates a writer retains that
writer's entries, and a reader with no bound on that retention is a reader that fills
its disk with a peer it cannot disconnect from.

## Implicit Assumptions Audit

| Assumption                                                         | Where Relied Upon | Blast Radius if False                                                                            | Mitigation / Status                                                                                                                            |
| ------------------------------------------------------------------ | ----------------- | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| The writer is honest                                               | R3, R6            | a malicious writer can write anything; the reader's state is worthless                           | the writer is authenticated by the mission key (RFC-0862), and the peer set is configured (RFC-0977 Rule M1)                                   |
| The transport authenticates the writer                             | R17, R19          | an unauthenticated peer can write the reader's database                                          | the transport authenticates; R19 binds the applied entry to the session that authenticated it                                                  |
| The fork's maintainers can change the apply path                   | R1–R28            | the contract is unimplementable and the tree's propagation guarantee stays false                 | the requirement is written down here (RFC-0978); the fork's own process has not yet adopted it, which is why RFC-0977's Rule S9 stays blocking |
| A table the reader replicates has a key                            | R1                | a table with no key cannot be addressed by key, and the contract does not apply to it            | stated as an assumption, and the fork's answer is the subject of its own design                                                                |
| One writer per replicated table                                    | R3, R19, R20      | two writers make the ordering key a partial order, and the ordering rule is ambiguous            | the registry has one writer; R19's writer epoch is what makes a rotation safe; multi-writer is Future Work                                     |
| The reader's local writes are rare relative to the replicated ones | R1, R12           | the collision window is wider, and R1 matters more                                               | R1 makes the collision impossible, not merely unlikely                                                                                         |
| The substrate's local crash recovery stays correct                 | R16               | separating the two paths changes recovery's semantics                                            | R16 requires the separation explicitly, so the change is deliberate                                                                            |
| The writer's log is readable in its entirety                       | R10, R13          | a reader cannot distinguish a writer that has nothing from a writer whose entries it cannot read | R10 makes the gap explicit, and the serving algorithm reports a hole rather than skipping it                                                   |
| The peer's entries arrive in order                                 | R3, R20           | an out-of-order entry is applied before the entry it follows                                     | R20 detects it and R10 records the gap; neither requires the peer to be well behaved                                                           |

## Security Considerations

**A replicated delete is an unauthenticated delete.** Today it removes whatever sits at
the row id, including a row the reader wrote. R1, R12 and R15 close it. This is the
fork's most serious defect, and it is a **data-loss** defect rather than a disclosure one.

**A replayed stale row can resurrect a revoked fact.** R3's ordering rule is the fix,
and it is the reason a revocation can be a row at all.

**The integrity check does not cover the header.** A corrupted LSN or a flipped flag
passes verification today, and the flags are not merely metadata: the compressed flag
selects the parse, and the commit marker selects whether a transaction's rows are
applied at all. R15 closes it, and it requires the check to be **cryptographic**, because
a CRC over the payload is a corruption detector and not a forgery detector.

**A relayed row can be forged, and nothing today checks.** The registry's revocation
carries the revoker's signature inside the row, and the row's content address is what
the signature covers. The substrate verifies neither, so a row that reaches a peer
through the log is a row whose authority is untested. R18 closes it: the substrate
checks that the bytes it is about to install are the bytes somebody signed, and that
the signature over them verifies. It does not need to know what a revocation is for
that check to be meaningful.

**A peer can lie about what the reader holds.** The reader's claim about the writer's
state is a number, and a number that reaches the writer over an unauthenticated
channel is a number the writer believes. R17 binds the claim to the session that
established it, and R19 binds the applied entry to that same session.

**Two writers on one table make the ordering key a partial order**, and a reader that
resolves the ambiguity by arrival order will diverge from a reader that resolves it by
key. R19's writer epoch and R20's equivocation detection are what make a rotation
safe.

**The table id is 32 bits wide and is described as though it were 128.** A collision
does not fail loudly: the adapter keeps the first table it found under that id, so a
peer asking for a table is served **another table's** snapshot segment. That is a
cross-table disclosure, and it is reachable at a birthday bound of about 65,000 tables.
The contract does not widen the id — that is the substrate's design — but the
disclosure is named here rather than left in a doc comment that says the opposite.

**The reader's own log can be written out of order.** Two concurrent appenders can
place their entries on disk in the opposite order to their sequence numbers, and the
chain link that would expose the gap is assigned before the bytes are written. A
reader whose log is out of order replays out of order, and the ordering key it
installs on each row is the only thing that notices.

**Untrusted input reaches the parser.** The entry's lengths are peer-controlled, and
the compression flag selects an allocation sized by a peer-supplied prefix. The
contract's requirement is that a malformed entry produces an **error**, never a panic
and never an unbounded allocation, because a panic in the apply thread takes down the
database for every peer, not just the one that sent the bad bytes.

**A peer's table name becomes a filesystem path.** The fork validates a table name
nowhere, and a replicated `CreateIndex` reaches `pm.path().join("snapshots").join(&table_name)`
with the name straight out of the entry. A snapshot of a peer-created table reaches
`snapshot_dir.join(table_name)` and then `create_dir_all` on it. So a peer can have
the reader **create directories outside its own data directory** and write snapshot
files into them, or read an arbitrary path in search of an index graph. Every other
defect in this document is a corruption of the reader's own state; this one is a
reach outside it. R21 closes it by refusing a name that is not a valid identifier —
the rule the substrate already applies locally, and the replicated path does not use.

**No new secret material is minted.** R15's keyed check uses the session key the
transport already holds; the contract requires the substrate to use a key that exists,
not to create one. No requirement weakens an existing check.

## Adversarial Review

### Categories to Audit

| Category              | Applicable | Where addressed                                                      |
| --------------------- | ---------- | -------------------------------------------------------------------- |
| Consensus             | No         | no operation here is consensus-critical                              |
| Timing / liveness     | Yes        | Rules L1 and L2, the watermark's advance and its contiguity          |
| Network / transport   | Yes        | R17 and R19, the session the entry is bound to                       |
| Cryptography          | Yes        | R15 and R18, the entry's integrity check and the revoker's signature |
| Privacy / data        | No         | the replicated rows are the reader's own data                        |
| Denial of service     | Yes        | §Performance Targets, the reader's log growth and the serving range  |
| Identity              | Yes        | R19, the peer identity and the writer epoch                          |
| Economics             | Yes        | §Economic Analysis                                                   |
| Platform trust        | Yes        | the fork's apply path is a platform dependency                       |
| Identity stability    | Yes        | R19, the writer epoch a rotation resets the number space with        |
| Resource availability | Yes        | R13's snapshot install, R10's gap set, the watermark's cost          |

### Severity Classification

| Severity     | Definition                                                      | Action                   |
| ------------ | --------------------------------------------------------------- | ------------------------ |
| **CRITICAL** | Data loss or corruption a peer can trigger, or a spec violation | MUST fix before Accept   |
| **HIGH**     | Wrong state or an unrecoverable divergence                      | SHOULD fix before Accept |
| **MEDIUM**   | A wrong result under an unusual but reachable condition         | SHOULD fix               |
| **LOW**      | A weakness or a smell                                           | NICE to fix              |

### Multi-Round Review

> **How to read the rounds below.** Each round's verdict speaks **as it was written**:
> at that point in the review the contract was Draft, and the rounds say so. The
> contract was promoted to Accepted after the last round, and §Where the loop stands
> says what that promotion accepts and what it does not.

A multi-round adversarial **code** review of the fork's apply path ran with five
lenses: data-loss correctness, concurrency and locking, the wire contract, the
security and resource surface, and a devil's advocate on this contract and on the test
suite's adequacy. The findings are recorded here, and the requirements they produced
are in the tree.

**Round 1 — 2026-11-29.** The round found that v0.1's contract was itself
incomplete, which is a different and more useful result than a longer defect list.

| Lens                             | Result                                              | Where it landed                                                                 |
| -------------------------------- | --------------------------------------------------- | ------------------------------------------------------------------------------- |
| Data-loss correctness            | scope covered first-hand; the findings are recorded | defects 1–15, 19–21, 30–35                                                      |
| Concurrency and locking          | 14 findings — 5 HIGH, 9 MEDIUM                      | defects 23–25, 36–37                                                            |
| The wire contract                | 26 findings — 7 HIGH, 13 MEDIUM, 6 LOW              | defects 16–22, 26–29, 38                                                        |
| Security and resources           | scope covered first-hand; the finding is recorded   | defect 39 — a peer's table name becomes a filesystem path                       |
| Devil's advocate on the contract | 30 attacks — 8 CRITICAL, 15 HIGH, 7 MEDIUM          | R8, R9, R10, R11, R15, R18, R19, R20, and Amendment 1's carve-out of S9 and S10 |

The round's three most consequential findings were not about the code:

1. **The amendment would have emptied the contract.** RFC-0977's Rule S9 makes the
   missions wait for the substrate. v0.1's Amendment 1 replaced S1–S10 with a pointer
   to a set of requirements that were **not themselves blocking**, so the tree's only
   guard on the substrate would have disappeared at the moment the document was
   accepted. v0.2 replaces S1–S8 only and leaves S9 and S10 standing.
2. **The contract's own algorithm reproduced the defect it forbade.** v0.1's algorithm
   said a table the reader does not replicate is "ignored", and then said the watermark
   advances to the entry's key — so the watermark stepped over the dropped entry. A
   scalar watermark cannot express a hole, and v0.2's Rule L2 and the gap set exist
   because of that.
3. **The authority story rested on a property no requirement mentioned.** Nothing in
   v0.1 required the revoker's signature to be verified or the content address to be
   checked against the row's bytes. R18 requires both, and the substrate needs no
   knowledge of what a revocation is to satisfy it.

And one finding is about the code rather than the contract, and it is the only one
that reaches **outside** the database: a peer-supplied table name is joined into a
filesystem path with no validation anywhere in the fork, so a replicated `CreateIndex`
reads an arbitrary path and a snapshot of a peer-created table creates directories
outside the database's own. Every other defect corrupts the reader's state; this one
reaches past it. It is defect 39, and R21.

A fourth finding was about the fork's own record rather than its code: RFC-0977
claimed the requirement "is now filed" as the fork's RFC-0001. **The fork has no
RFC-0001.** Its `rfcs/` directory holds a template numbered 0000 and the accepted
documents numbered 0101 upward. The claim was false in three places, and it has been
corrected — the requirement is written down in this repository, and the fork's own
process has not yet adopted it, which is what Rule S9 exists to hold.

**Round 2 — 2026-12-02.** The round re-read the **landed** substrate against the same
five lenses: the contract's requirements had all been implemented by then, so the
question was no longer "what does the contract miss" but "does the code that claims
to meet it".

| Lens                             | Result                                                                                         | Where it landed                          |
| -------------------------------- | ---------------------------------------------------------------------------------------------- | ---------------------------------------- |
| The wire contract                | **7 findings — 4 CRITICAL, 3 HIGH**, all in the replicated apply's row addressing and ordering | the fork, in one commit, with four tests |
| Concurrency and locking          | **not completed** — the reviewer's budget ran out before it read the code                      | —                                        |
| Data-loss correctness            | **not completed** — the reviewer's budget ran out before it read the code                      | —                                        |
| Security and resources           | **not completed** — the reviewer's budget ran out before it read the code                      | —                                        |
| Devil's advocate on the contract | **not completed** — the reviewer's budget ran out before it read the code                      | —                                        |

**Three of the five lenses did not finish, and the round says so rather than
rounding the gap away.** A review that reports four lenses and calls itself five is
worse than a review that reports four: the reader cannot tell which claims were
checked and which were not. The four lenses that did not run are named above, and
the next round owes them.

**What the wire lens found, and what it was.** Four CRITICAL and three HIGH, all in
one place: the replicated apply's **row addressing**.

1. **A replicated delete whose payload cannot be mapped fell back to the entry's row
   id** — the _writer's_ numbering. In the recovery path that row id is the reader's
   own; in the replicated path it is not, and the fallback let a peer name a row the
   reader wrote by a number the reader never chose. The delete is now addressed by the
   key, or refused.
2. **A replicated insert of a row the reader did not have was installed at the
   writer's row id** — and the writer's numbering is not the reader's, so the peer's
   row landed on whatever the reader held at that number, which is very often a row
   the reader wrote itself. The id is now the reader's own, derived the way the
   reader's own insert derives it.
3. **An entry with no writer's key bypassed the ordering rule entirely** and
   overwrote whatever was installed, with no rule to say whether it may. It is now
   refused (Rules R3 and R4).
4. **The relay renumbered such an entry into its own writer space**, so a peer's row
   was served downstream as the relay's own writing (Rule R14). A keyless entry is
   refused before it can be renumbered.

Three HIGH followed from the same code: the delete path did not check the row's
authority (Rule R18), an aborted transaction's slot was **held but never served**, so
a reader waited for an entry that was never coming (the marker is now served, and
the reader advances over the slot), and **the writer's own number space had holes**,
because the writer's position was the file's LSN — a counter of every entry in the
log, the node's own writes and the entries it relays. A node that both writes and
relays therefore left a gap in its own space that was not a gap. The writer's
position is now a counter of the writer's own writes, recovered from the log, because
the log is the record.

**One finding was rejected, and the reason is part of the record.** The lens reported
that the entry's content identity omits the row id, so two entries at one writer
position that hit different rows would be taken for the same entry. That is
**correct as it is**: the row id is the reader's own numbering, which is provenance,
and the identity deliberately excludes provenance so that two statements of the same
fact do not look like two facts (Rules R5 and R20). Two entries at one position that
hit different rows carry different payloads, and different payloads have different
identities, so the equivocation is caught. The one case where the exclusion costs
something — a table with **no key at all**, where two rows with identical values are
indistinguishable — is already excluded by Rule R1.

**The round's verdict.** The wire lens's findings are fixed, each with a test, and a
verification pass over the fixes found no CRITICAL and no HIGH among them. **The other
four lenses did not run, so the round is not the loop's last round**: the contract is
not promoted on the strength of one lens, and the next round owes the four lenses
that did not finish.

**Round 3 — 2026-12-02.** The round that owes the lenses round 2 did not finish. The
concurrency lens ran first, because it is the lens that reads the code the way the
network runs it: two things at once.

| Lens                             | Result                                                                                                                    | Where it landed                                                               |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Concurrency and locking          | **6 findings — 3 CRITICAL, 3 HIGH** — in the reader's own rows, the reader's own numbers, and the writer's own cut        | the fork, in two commits, with seven tests                                    |
| Verification over the fixes      | **7 defects checked — 5 closed, 2 partial** — and the two partials became the second commit of the round                  | the fork                                                                      |
| Data-loss correctness            | **3 findings — 3 HIGH** — the reader's statement about a row, the hole below the run, and the row a snapshot leaves alone | the fork, in one commit, with three regression tests                          |
| Security and resources           | **1 CRITICAL** — the size prefix of a compressed entry drove the reader's allocation                                      | the fork, in one commit, with a test                                          |
| Devil's advocate on the contract | **8 attacks — 5 CRITICAL, 3 HIGH** — the contract against the code, and the places the contract itself was the gap        | the fork, in one commit, with two tests; five requirements, four of them owed |

**What the concurrency lens found, and what it was.** Six findings, and every one of
them was about **the reader's own state** — which is what a reader is: a node that
holds a copy of the world and its own rows beside it. The wire lens had asked what a
peer's entry _means_; this lens asked what happens when two entries mean things at the
same time.

1. **A peer's insert could land on a row the reader wrote.** The reader-local number
   is derived from the key, and the key is the reader's own — but a row the reader
   wrote does not always sit at the number its key suggests, and a peer's row that
   took a number the reader had given to something else replaced it. The reader's own
   row is now **refused** by name: a replicated write whose key names a row the
   reader wrote is a conflict between two writers, and the reader reports it rather
   than letting the peer's row win.
2. **Two applies that arrived at the same time could each create a row.** Finding the
   row, choosing its number and installing its version were three steps, and two
   applies could interleave between them: both would find the row missing, each would
   choose a number of its own, and the reader would hold **two rows under one key** —
   one of them decided by which apply ran last. The three steps are one step now,
   under the store's apply lock.
3. **The node advertised the file's LSN as its own writer's cut.** The log's LSN counts
   the entries the node **relays** as well as the ones it writes, so a cut in that
   space overshoots the writer's true position: the peer resumes past the writer's
   last entry, finds a permanent tail gap, and never converges. The cut is the node's
   own position in its own number space, and that position is recovered from the log
   when the node restarts.
4. **The watermark could claim a completeness the reader did not have.** The reader
   opened its run at the first key it saw, and a key that arrived **below** that
   opening said the run had started earlier — and the keys between were a hole the
   reader did not know it had, while the watermark said the reader held the writer's
   state all the way past it. A key below the opening now moves the opening lower,
   names the hole, and drops the watermark below it.
5. **The equivocation check and the record of the writer's position were two steps.**
   Two entries at one writer position that arrived at the same time both passed the
   check, and the second one's record overwrote the first's: the equivocation went
   unseen, and what the reader held depended on which entry arrived last. The claim
   and the check are one step now, and an apply that failed gives the position back.
6. **A local commit could replace a row a peer wrote.** The reader was told the peer
   held that row, and a local write that landed on it replaced the peer's row with
   the reader's own — the peer's fact, gone without a word. The local commit is a
   conflict now, and the row a peer wrote is found even when it is **invisible** to
   the local transactions, because a peer's transaction is one this node never
   registered.

**The verification pass over the fixes found two of the seven partial, and both were
real.** The peer's insert was refused by the **number** the reader's row held, and a
deleted row holds no key in the index — so a peer's write under a key the reader had
deleted with a key that is not its number found the key free and took it back, and
the reader's own delete was undone. The tombstone keeps its **key** now, and the
apply asks the tombstone's origin before it acts. And the writer's own position was
recovered from the log, which a checkpoint **truncates**: the position went with the
entries that carried it, and the writer re-used a position it had already used — so a
peer that held the first entry read the second as an equivocation and refused it. The
position is written beside the log before the truncation takes the entries away.

**The round's verdict.** The concurrency lens's six findings are fixed, each with a
test; the verification pass's two partials are fixed, each with a test; and the
contract **grew a requirement** because the code that met the contract was not the
contract. That is the shape a review should have: the round did not only find
defects in the code, it found a place where the contract said less than the code
should.

**And what the data-loss lens found, when it finally read the code.** It read the
apply path against the landed substrate and found **three HIGH**, and every one of
them was about a fact the reader holds being taken away from it.

1. **The reader's statement about a row could fall behind the writer's.** A row whose
   content was already installed was left alone, and so was its **key**: the reader
   kept saying the row sat at the writer's old key. An entry between the old key and
   the new one then passed the ordering rule as if it were newer than the row it
   would replace, and the reader held a row that was **older** than the writer's
   state it had already applied. The key advances with the writer's key now, even
   when the content does not change at all.
2. **A key below the run the reader opened was lost.** The reader opens its run at
   the first key it sees, and a key below that says the run started earlier — the
   keys between are a hole the reader did not know it had. The entry was refused as
   a regression, the hole was never named, and the write was lost for good. The hole
   is named and the watermark drops below it, and the entry is asked for again: the
   refusal loses nothing, and the reader does not claim a completeness it does not
   have.
3. **A snapshot took the reader's own row.** A snapshot is the writer's state at a
   cut, and it was installed under the **writer's** row ids — so the writer's rows
   landed on whatever the reader held at those numbers, and a row the reader wrote
   was replaced by the peer's. The snapshot's rows are addressed by their **key** now,
   they take the **reader's** own numbers, and a row the reader wrote is left alone.

**And what the security-and-resources lens found.** One **CRITICAL**, and it was the
simplest thing in the round: the **size prefix** of a compressed entry is the sender's,
and the decompressor reserves against it before a byte has been decompressed or
checked. A prefix of four gigabytes would make the reader reserve four gigabytes for
one entry, and a peer that holds the transport's session key can write one — the key
authenticates the peer without constraining its payload. The prefix is read and
bounded now: by the cap the serving side writes, and by what the bytes that are
actually present could possibly expand to. The lens also found that the **index's
name** is a path component — the graph file is named after it — and the name arrives
from the peer: the table's name is held to the identifier rule, and the index's name
is held to it now.

**And what the devil's advocate found, when it attacked the contract itself.** Eight
attacks — five CRITICAL and three HIGH — and two of them were **the contract's own
gaps**: the requirements did not reach what the code did.

1. **A restart replayed a peer's row over the reader's own.** The relay puts the
   peer's entries into this node's own log, and a restart replays that log. The
   replayed entry carries the **writer's** row number, and a replay that used it
   landed the peer's row on whatever the reader held at that number — very often a
   row the reader wrote itself. A remote entry is now addressed by its key, takes a
   reader-local number, and may not replace a row the reader wrote, exactly as when
   it first arrived. **R16 said the two entry points are separate; it did not say
   that a recovery replay of a remote entry is a replicated write.**
2. **The watermark's refusal took away the ordering rule's answer.** The snapshot's
   rows keep their own older keys and the reader advertises the cut, so a write the
   writer made after one of those rows' keys and before the cut is at or below the
   watermark — and refusing it left the reader holding the older row for good. The
   refusal now yields: an entry whose key is newer than the installed version's is
   decided by the ordering rule, whether or not it is below the watermark. **R3 and
   R4 conflicted, and the contract did not resolve the conflict.**
3. **The run may open at any key the reader first sees.** The reader opens its run
   at the first key it applies, and if that key is 100 because the writer's log was
   truncated, the reader holds one entry and tells the peer it holds the writer's
   whole state at 100. **This is a contract gap, not a code defect**: the opening of
   a run must be a cut the writer attested — a snapshot's cut, or a starting point
   the writer published — and the substrate cannot know one. **R23 is new, and it is
   owed.**
4. **The writer's epoch is not bound to the peer that established it.** The applied
   window is keyed by the epoch alone, so a second peer that learned the epoch could
   send entries that install as the first writer's facts. The transport binds the
   epoch to the peer that established it, and the substrate does not — so the
   binding is a requirement that belongs in the contract. **R24 is new, and it is
   owed.**
5. **The replicated apply authenticates nothing by itself.** The substrate's own
   entry point takes the entry's bytes and checks a CRC. The keyed check is verified
   by the adapter that holds the session key, and the contract said what the check
   must _carry_ but not who must _verify_ it. **R25 is new, and it names the
   verification.**
6. **The equivocation record is a window.** Sixty-four positions, in memory: a
   position older than the window can be contradicted without notice, and a restart
   forgets every position. **R26 is new, and it is owed.**
7. **An entry the reader can never apply holds the run open forever.** A delete for a
   key the reader never received is refused, and the refusal is permanent, so the
   writer's deletion is unreachable and the reader's watermark never advances past
   it. **R27 is new, and it is owed.**
8. **The content identity does not say whether the row's existence is part of it.**
   In the code it is — the operation is in the digest — so a delete and a re-insert
   are two contents and not one. **R5's wording said less than the code does, and
   the wording is fixed.**

**All five lenses have now run against the landed substrate.** Two of the eight
attacks are fixed in the fork, each with a test, and a third is a wording fix in
this document; five became requirements, and **four of those five are owed** — they
need a protocol the substrate does not have yet — while the fifth is partly landed.
The RFC says so rather than pretending otherwise. So the contract is not
promoted: the review is complete, and the contract is still Draft because the
requirements it states are not all met.

**Round 4 — 2026-12-02.** The round that read the round 3 fixes again, because a
fix that was never read by anyone but its author is a fix nobody checked.

| Lens                        | Result                                                                                                                                                | Where it landed                                    |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Verification over the fixes | **4 defects checked — 4 open — 3 CRITICAL and 1 HIGH** — in the peer's delete, the delete's key, the width of a hole and the length of a snapshot row | the fork, in one commit, with six regression tests |

**What the verification found, and what it was.** Four findings, and three of them
were the same defect wearing different clothes: **the peer's own numbering, the
peer's own key, and the peer's own numbers** — a remote thing that the reader took
at face value.

1. **A restart replayed a peer's delete over the reader's own row.** The relay puts
   the peer's entries into this node's own log, and a restart replays that log. The
   **insert** was fixed to be addressed by its key, and the **delete** was not: the
   replay used the entry's row number, which is the **writer's** numbering, so the
   replay took out whatever the reader held at that number — very often a row the
   reader wrote — and the peer's delete was lost. A remote delete is addressed by its
   key now, it takes the reader's own row, and it may not remove a row the reader
   wrote.
2. **A peer's delete was refused where a peer's insert was not.** The watermark's
   refusal yields to the ordering rule when the installed version's key is older —
   that was the devil's advocate's second attack, and it was fixed for the insert
   and **not** for the delete. So a delete the writer made after a snapshot's older
   key was refused and lost, and the reader held a row the writer had deleted, for
   good. The delete yields now, and the contract says so in **R4** rather than
   leaving the conflict between R3 and R4 to the reader.
3. **A jump named every key it skipped.** The width of the jump is the **peer's**
   choice: a peer that chose a key of two to the sixty-fourth power made the reader
   name two to the sixty-fourth power keys. The naming of a hole is bounded now — a
   hole too wide to name is recorded as a **range**, the reader's memory does not
   grow with a number a peer chose, and the watermark does not move over the hole
   either way. **R10** says so.
4. **A snapshot row's length was the sender's, and the reader allocated it.** The
   row's length was read from the file and allocated before a byte had been read, so
   a peer that wrote four gigabytes into one row's length made the reader reserve
   four gigabytes; and the compressed row's size prefix had the same problem the
   entry's prefix had in round 3. The length is bounded, the prefix is bounded, and
   a row that **cannot** be read is reported rather than skipped: a snapshot
   installed without a row claims the writer's state at the cut and does not hold
   it. **R28** is new, and it is the requirement the round 3 fix had no home in.

**And the loop's verdict.** The four are fixed in the fork, each with a test. **The
contract is still Draft**, and it is still Draft for the reason it has been Draft
since round 3: **R23, R24, R26 and R27 are owed**, and R25 is partly landed. A
requirement that is written down and not met is a gap, and the ledger is where the
gap is visible.

**Round 5 — 2026-12-03.** The round that read the round 4 fixes and found that two
of the four were only partly fixed.

| Lens                        | Result                                                                                                                 | Where it landed                           |
| --------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| Verification over the fixes | **2 defects checked — 2 open — 1 CRITICAL and 1 HIGH** — the naming of a hole in total, and the snapshot's own lengths | the fork, in one commit, with three tests |

1. **The bound on the naming of a hole was on the width of one gap, and not on
   the total.** The reader refused a gap wider than four thousand keys, and named
   the keys of a narrower one — but a peer that sent one key below the run's
   opening after another made the reader name a **fresh** set of keys every time.
   The reader's memory grew with the number of entries the peer sent, and the
   watermark was dragged down with it. The named holes of an epoch are bounded
   **in total** now, and what does not fit is recorded as a **range**. **R10**
   says so, and the round 4 wording was not enough.
2. **The snapshot's schema length and its index size were the sender's, and the
   reader allocated what the sender said.** The row's length and the compressed
   prefix had been bounded in round 3 and round 4; the file's own two other
   lengths had not. Both are bounded before the allocation now, and **R28** — the
   requirement round 4 wrote for exactly this shape of defect — covers them.

**And the verdict.** Both are fixed in the fork, each with a test. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**,
and R25 is partly landed.

**Round 6 — 2026-12-03.** The round that read the round 5 fixes, and found one HIGH
still open, in the one place the round 5 fix had not reached.

| Lens                        | Result                                                                                   | Where it landed                        |
| --------------------------- | ---------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **1 defect checked — 1 open — 1 HIGH** — the hole too wide to name was not a hole at all | the fork, in one commit, with one test |

**The gap too wide to name was not named at all.** The reader refused a gap wider than
four thousand keys, and the key was refused like any other key at or below the
watermark: the run did **not** move lower, the watermark did **not** drop, and the
hole was not recorded in any form. So the reader kept claiming an unbroken hold of
the writer's state — its watermark said it held everything — while the writes between
the key and the run's opening were never asked for again. **The gap is a hole
whatever its width**, and the range mechanism that round 5 built for exactly this
shape of hole is what a gap too wide to name needs. The run opens lower now, the
watermark drops, and the reader says the truth about what it holds.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 16 — 2026-12-03.** The round that read the round 15 fix, and found the gap the
fix left open.

| Lens                        | Result                                                                                               | Where it landed                        |
| --------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 1 open — 1 CRITICAL** — the run opened over positions the reader does not hold | the fork, in one commit, with one test |

**The run opened over positions the reader does not hold.** The round 15 fix made the
run open at the lowest hole the reader knows about, and it named **that** hole — but
not the positions **between** the hole and the key the reader applied. So when the
hole was filled later, the watermark walked over the positions in between, which were
never applied: the reader claimed a state it did not have, the peer saw a watermark
above those writes and never sent them again, and the writes were lost for good. The
span is named now, and the naming is bounded like every other hole.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 7 — 2026-12-03.** The round that read the round 6 fix and then swept the whole
apply path once more.

| Lens                        | Result                                                                                                                                                           | Where it landed                        |
| --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **1 defect checked — 1 open — 1 HIGH** — the cut was a floor in one path and not in the other                                                                    | the fork, in one commit, with one test |
| Final sweep of the path     | **0 CRITICAL, 0 further HIGH** — the reader's own rows, the reader's own numbers, the relay, the snapshot install, the DDL refusals and the paths a peer reaches | —                                      |

**The cut was a floor in one path and not in the other.** The reader that has installed
a snapshot holds every key up to the cut, so a key below the cut is a **replay** and
not a hole. The ordinary path said so, and the refusal path — the one that opens the
run lower when an entry arrives below it — did not: it opened the run below the cut,
named a hole over keys the snapshot already carries, and dropped the watermark below
the cut. The hole could never close, because every key below the cut is a replay, so
the reader's watermark stayed frozen below the cut for good and it asked the peer for
the same entries again and again. **The cut is a floor, and it does not move**: the
run does not open below it.

**And the sweep.** The round read the whole apply path once more — the peer's insert,
update, delete and DDL, the recovery replay, the watermark and the hole bookkeeping,
the snapshot install, the relay — against the five ways a peer can hurt a reader:
losing a row the reader wrote, holding two rows under one key, claiming to hold the
writer's state at a position it does not hold, allocating without bound, and writing
outside the database's own directory. **None of the five is open.** The round's own
caveat is recorded rather than dismissed: a peer can still drive the reader's
watermark down to zero and keep it there, which is a denial of the reader's own
progress and not a loss of its state — and the reader that is owed a snapshot's
attested cut is exactly what **R23** is about.

**And the verdict.** The one HIGH is fixed in the fork, with a test. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and
R25 is partly landed.

**Round 8 — 2026-12-03.** The round that read the round 7 fixes and took up the two
caveats the round 7 sweep recorded rather than dismissed.

| Lens                        | Result                                                                                            | Where it landed                         |
| --------------------------- | ------------------------------------------------------------------------------------------------- | --------------------------------------- |
| Verification over the fixes | **1 defect checked — 1 open — 1 HIGH** — the reader tracked a writer for every epoch a peer named | the fork, in one commit, with two tests |

**The reader tracked a writer for every epoch a peer named.** The writer's epoch
arrives from the peer, and the reader's bookkeeping is per epoch, so a peer that named
a new epoch on every entry made the reader hold a row of state for every epoch it
never saw — the reader's memory grew with the number of entries the peer sent, and
nothing bounded it. The reader tracks a **bounded** number of writers now, and an
entry for another one is refused and reported with its own cause. The bound is the
resource half of **R24**: the epoch must be bound to the peer that established it
(the part that is owed), and until it is, the reader must at least bound how many
epochs it will hold. The jump path's naming of holes uses the same total budget as
the rest now, so the named holes of an epoch stay inside it.

**And the verdict.** The one HIGH is fixed in the fork, with tests. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and
R25 is partly landed.

**Round 9 — 2026-12-03.** The round that read the round 8 fix, and found that the fix
itself was wrong in three ways.

| Lens                        | Result                                                                                                                        | Where it landed                         |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- |
| Verification over the fixes | **3 defects checked — 3 open — 3 HIGH** — the cap was checked too late, it counted the wrong thing, and it locked writers out | the fork, in one commit, with two tests |

1. **The per-writer state was created before the cap was checked.** The claim is what
   creates the reader's bookkeeping for a writer, and the claim ran first, so a peer
   that named a new epoch on every entry grew the reader's map of writers anyway.
   The writer is tracked **before** the claim now.
2. **The cap counted the wrong thing.** It counted the writers the reader had
   **observed**, and a reader with a log enabled never observes them on that path, so
   the cap never engaged there. It counts the writers it **tracks** now, whichever
   path they arrived on.
3. **The cap locked writers out.** It **refused** a writer beyond the bound, so after
   a thousand writers the reader refused every writer that arrived next — and a
   writer that rotates its epoch when it restarts is exactly the writer that arrives
   next. The reader now **forgets** the least recently used writer's bookkeeping
   instead: it keeps its bound, no writer is locked out, and the peer that owned the
   forgotten writer asks for its entries again and the idempotent apply answers them.

**And the verdict.** The three are fixed in the fork, with tests. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and
R25 is partly landed.

**Round 10 — 2026-12-03.** The round that read the round 9 fix, and found that the fix
was worse than the defect it fixed.

| Lens                        | Result                                                                               | Where it landed                         |
| --------------------------- | ------------------------------------------------------------------------------------ | --------------------------------------- |
| Verification over the fixes | **3 defects checked — 2 open — 2 HIGH** — the eviction made the reader's claim false | the fork, in one commit, with two tests |

**The eviction was withdrawn.** Round 9 replaced the refusal of a writer beyond the
reader's bound with an **eviction**: the reader forgets the least recently used
writer's bookkeeping, so a writer that rotates its epoch is not locked out. The round
found the two things the eviction costs, and both are worse than the lockout.

1. **The reader's claim became false.** Forgetting a writer's bookkeeping loses the
   record of what the reader was **missing**. The next entry for that writer opened a
   fresh run, and the reader then told the peer — in the only language it has — that
   it held the writer's state from that key on. It did not: the writes below the
   forgotten run were never asked for again, and the peer believed the reader held
   them. **A reader that forgets what it was missing lies about what it holds.**
2. **The snapshot's cut was lost with it.** The cut is the floor the reader installed
   the snapshot at, and an entry at or below it is a replay. Without the cut, those
   entries became hard errors instead of no-ops, for good.

So the reader **refuses** a writer beyond its bound again, reports the refusal with
its own cause, and creates **no state** for the writer it refuses. The lockout that
the refusal implies is the price of an honest claim, and the round says so rather
than hiding it: a reader that has seen a thousand writers has seen a thousand peers'
worth of epochs, and the answer to that is **R24** — the epoch must be bound to the
peer that established it, and then a peer establishes one. **R24** now says that a
bound **must not** be met by forgetting a writer, because that is how the reader
ends up claiming a state it does not hold.

**And the verdict.** The two are fixed in the fork, with tests. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 12 — 2026-12-03.** The round that read the round 11 fix side by side, and
found the places where the two paths that carry a peer's write still disagreed.

| Lens                        | Result                                                                                                                               | Where it landed                        |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 3 open — 3 HIGH** — one path that refused without naming, one bound checked too late, one path that was exempt | the fork, in one commit, with one test |

1. **One refusal path still said nothing.** The delete had two paths that refuse it —
   the one that finds the row and the one that does not — and only the first named
   the hole. The second kept a **base the reader had evidence was too high**, told its
   peers it held the writer's state unbroken, and never asked for the keys below. Every
   path that refuses a delete names the hole now, the way the insert does.
2. **The snapshot's bound was checked too late.** The install checked the writer's
   bound **after** it had installed the tables and every row, so a refused install
   left rows behind for a writer the reader refused to track: the reader served those
   rows while telling the peer it held nothing of that writer, and every later entry
   for that writer was refused. The bound is checked **before** anything is installed
   now.
3. **The replay of a local log was exempt.** The bound on the writers a reader tracks
   was checked on the apply path, and the **recovery** — the replay of the reader's
   own log — was not: the log holds what a peer sent, so a peer that named a new epoch
   on every entry grew the reader's per-writer state across every restart. The replay
   checks the bound now, and a writer beyond it is not tracked, so the reader claims
   less than it holds — the safe side.

**And the verdict.** The three are fixed in the fork, with a test. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and
R25 is partly landed.

**Round 13 — 2026-12-03.** The round that read the round 12 fix and asked the question
the whole programme had been circling: **what happens to an entry the reader refuses?**

| Lens                        | Result                                                                                                         | Where it landed         |
| --------------------------- | -------------------------------------------------------------------------------------------------------------- | ----------------------- |
| Verification over the fixes | **3 defects checked — 3 open — 2 HIGH** — a refusal that named nothing, and a skipped entry counted as applied | the fork, in one commit |

1. **A refusal that named nothing was a loss.** The delete had **seven** paths that
   refuse it, and only two of them named the hole — the ones the round 12 fix had
   touched. The other five (the append-only table, the authority that does not verify,
   the payload with no names, the payload that cannot be read, and the row the reader
   wrote) refused and named nothing, so the peer never asked for that entry again and
   **the row the writer deleted stayed alive for good**. Every path that refuses a
   peer's delete now **names the writer's position** as one of the entries to ask for
   again, and the naming is bounded like every other hole. **R9** and **R10** say so,
   and **R27** — the record of an entry that can never be applied — is what will stop
   the peer from asking again for an entry that can never be applied.
2. **A skipped entry was counted as applied.** The recovery of a peer's delete the
   reader cannot apply logged it and moved on, and then the writer's key was recorded
   as applied: the reader's watermark moved over a position the reader did **not**
   apply, and the reader claimed an unbroken hold of that writer. The recovery says
   so by failing now, and the writer's key is not recorded.

**And the verdict.** The two are fixed in the fork. The contract is still Draft, and
the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is partly
landed.

**Round 14 — 2026-12-03.** The round that read the round 13 fix, and found that the fix
had broken something bigger than the thing it fixed.

| Lens                        | Result                                                                                        | Where it landed         |
| --------------------------- | --------------------------------------------------------------------------------------------- | ----------------------- |
| Verification over the fixes | **3 defects checked — 5 open — 1 CRITICAL and 4 HIGH** — the fix made the database unopenable | the fork, in one commit |

**The CRITICAL was the fix itself.** Round 13 made the recovery of an unapplicable
peer's delete an **error**, and the WAL replay propagates the error: one such entry in
the reader's own log made the **database unopenable** — and a reader that had already
marked itself open returned without replaying anything at all, which is the worst
shape of the failure. The recovery is **tolerant by design** — an entry it cannot apply
is skipped rather than fatal — and the round 13 fix had broken that. It is a skip
again, and the reader says the entry was not applied by **not recording it**: the
writer's key is not recorded as applied, so the reader's watermark does not move over
a position the reader did not apply.

**And three more, all of them the same mistake in a new place.** A **named position**
must be one the reader did not hold: naming a position at or below the reader's
watermark held the watermark below a position the reader holds, for good. The **naming
of a refused position** is bounded like every other hole, so a peer that names a new
epoch on every entry it refuses does not make the reader's memory grow. And the
**recovery skips that fall through** — the delete for a table the reader does not have,
the truncate, the alter — were recorded as applied, so the reader's watermark moved
over entries that were never applied.

**And the verdict.** All five are fixed in the fork. The contract is still Draft, and
the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is partly
landed.

**Round 15 — 2026-12-03.** The round that read the round 14 fix and found the last
shape of the same mistake.

| Lens                        | Result                                                                                      | Where it landed                        |
| --------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 1 open — 1 HIGH** — the run opened above a hole the reader knew about | the fork, in one commit, with one test |

**The run opened above a hole the reader knew about.** A position the reader refused
and named is a position it does **not** hold, and the run's opening was the first key
the reader applied — so the peer's first entry, refused and named, was below the run's
opening, and the watermark claimed a state the reader did not have. Worse, the named
position could never be cleared: the run had opened above it, so the position could
not arrive as the next of the run, and the reader advertised "missing" for a position
it held, for good. The run opens at the **lowest hole the reader knows about** now,
and the hole closes when the peer sends that position and the reader applies it.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 16 — 2026-12-03.** The round that read the round 15 fix, and found the gap the
fix left open.

| Lens                        | Result                                                                                               | Where it landed                        |
| --------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 1 open — 1 CRITICAL** — the run opened over positions the reader does not hold | the fork, in one commit, with one test |

**The run opened over positions the reader does not hold.** The round 15 fix made the
run open at the lowest hole the reader knows about, and it named **that** hole — but
not the positions **between** the hole and the key the reader applied. So when the
hole was filled later, the watermark walked over the positions in between, which were
never applied: the reader claimed a state it did not have, the peer saw a watermark
above those writes and never sent them again, and the writes were lost for good. The
span is named now, and the naming is bounded like every other hole.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 11 — 2026-12-03.** The round that read the round 10 fix, and found the one
defect the whole programme had been carrying since round 3.

| Lens                        | Result                                                                                                                              | Where it landed                         |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- |
| Verification over the fixes | **3 defects checked — 2 open — 1 CRITICAL and 1 HIGH** — the delete's refusal said nothing, and the snapshot's writer was unbounded | the fork, in one commit, with two tests |

1. **The delete's refusal said nothing.** The insert says it as loudly as it can when
   an entry arrives below the run the reader opened: the run opens lower, the hole is
   named, and the watermark drops below it. The **delete** said nothing, so a peer's
   delete below the opening was refused and lost, and the reader kept claiming to
   hold the writer's state above a hole it had just found. The writer's delete was
   lost for good. The delete names the hole now, the same way the insert does, and
   **R4** and **R10** say what the two paths have in common.
2. **The snapshot's writer was unbounded.** The bound on the writers a reader tracks
   was checked on the apply path, and the **snapshot install** created the reader's
   state for a writer without checking it — so a peer that named a new epoch on every
   snapshot grew the reader's per-writer state however many epochs it named, and
   locked the reader out of legitimate writers at the same time. The install is
   refused rather than half-done now.

**And the verdict.** The two are fixed in the fork, with tests. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 12 — 2026-12-03.** The round that read the round 11 fix side by side, and
found the places where the two paths that carry a peer's write still disagreed.

| Lens                        | Result                                                                                                                               | Where it landed                        |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 3 open — 3 HIGH** — one path that refused without naming, one bound checked too late, one path that was exempt | the fork, in one commit, with one test |

1. **One refusal path still said nothing.** The delete had two paths that refuse it —
   the one that finds the row and the one that does not — and only the first named
   the hole. The second kept a **base the reader had evidence was too high**, told its
   peers it held the writer's state unbroken, and never asked for the keys below. Every
   path that refuses a delete names the hole now, the way the insert does.
2. **The snapshot's bound was checked too late.** The install checked the writer's
   bound **after** it had installed the tables and every row, so a refused install
   left rows behind for a writer the reader refused to track: the reader served those
   rows while telling the peer it held nothing of that writer, and every later entry
   for that writer was refused. The bound is checked **before** anything is installed
   now.
3. **The replay of a local log was exempt.** The bound on the writers a reader tracks
   was checked on the apply path, and the **recovery** — the replay of the reader's
   own log — was not: the log holds what a peer sent, so a peer that named a new epoch
   on every entry grew the reader's per-writer state across every restart. The replay
   checks the bound now, and a writer beyond it is not tracked, so the reader claims
   less than it holds — the safe side.

**And the verdict.** The three are fixed in the fork, with a test. The contract is
still Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and
R25 is partly landed.

**Round 13 — 2026-12-03.** The round that read the round 12 fix and asked the question
the whole programme had been circling: **what happens to an entry the reader refuses?**

| Lens                        | Result                                                                                                         | Where it landed         |
| --------------------------- | -------------------------------------------------------------------------------------------------------------- | ----------------------- |
| Verification over the fixes | **3 defects checked — 3 open — 2 HIGH** — a refusal that named nothing, and a skipped entry counted as applied | the fork, in one commit |

1. **A refusal that named nothing was a loss.** The delete had **seven** paths that
   refuse it, and only two of them named the hole — the ones the round 12 fix had
   touched. The other five (the append-only table, the authority that does not verify,
   the payload with no names, the payload that cannot be read, and the row the reader
   wrote) refused and named nothing, so the peer never asked for that entry again and
   **the row the writer deleted stayed alive for good**. Every path that refuses a
   peer's delete now **names the writer's position** as one of the entries to ask for
   again, and the naming is bounded like every other hole. **R9** and **R10** say so,
   and **R27** — the record of an entry that can never be applied — is what will stop
   the peer from asking again for an entry that can never be applied.
2. **A skipped entry was counted as applied.** The recovery of a peer's delete the
   reader cannot apply logged it and moved on, and then the writer's key was recorded
   as applied: the reader's watermark moved over a position the reader did **not**
   apply, and the reader claimed an unbroken hold of that writer. The recovery says
   so by failing now, and the writer's key is not recorded.

**And the verdict.** The two are fixed in the fork. The contract is still Draft, and
the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is partly
landed.

**Round 14 — 2026-12-03.** The round that read the round 13 fix, and found that the fix
had broken something bigger than the thing it fixed.

| Lens                        | Result                                                                                        | Where it landed         |
| --------------------------- | --------------------------------------------------------------------------------------------- | ----------------------- |
| Verification over the fixes | **3 defects checked — 5 open — 1 CRITICAL and 4 HIGH** — the fix made the database unopenable | the fork, in one commit |

**The CRITICAL was the fix itself.** Round 13 made the recovery of an unapplicable
peer's delete an **error**, and the WAL replay propagates the error: one such entry in
the reader's own log made the **database unopenable** — and a reader that had already
marked itself open returned without replaying anything at all, which is the worst
shape of the failure. The recovery is **tolerant by design** — an entry it cannot apply
is skipped rather than fatal — and the round 13 fix had broken that. It is a skip
again, and the reader says the entry was not applied by **not recording it**: the
writer's key is not recorded as applied, so the reader's watermark does not move over
a position the reader did not apply.

**And three more, all of them the same mistake in a new place.** A **named position**
must be one the reader did not hold: naming a position at or below the reader's
watermark held the watermark below a position the reader holds, for good. The **naming
of a refused position** is bounded like every other hole, so a peer that names a new
epoch on every entry it refuses does not make the reader's memory grow. And the
**recovery skips that fall through** — the delete for a table the reader does not have,
the truncate, the alter — were recorded as applied, so the reader's watermark moved
over entries that were never applied.

**And the verdict.** All five are fixed in the fork. The contract is still Draft, and
the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is partly
landed.

**Round 15 — 2026-12-03.** The round that read the round 14 fix and found the last
shape of the same mistake.

| Lens                        | Result                                                                                      | Where it landed                        |
| --------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 1 open — 1 HIGH** — the run opened above a hole the reader knew about | the fork, in one commit, with one test |

**The run opened above a hole the reader knew about.** A position the reader refused
and named is a position it does **not** hold, and the run's opening was the first key
the reader applied — so the peer's first entry, refused and named, was below the run's
opening, and the watermark claimed a state the reader did not have. Worse, the named
position could never be cleared: the run had opened above it, so the position could
not arrive as the next of the run, and the reader advertised "missing" for a position
it held, for good. The run opens at the **lowest hole the reader knows about** now,
and the hole closes when the peer sends that position and the reader applies it.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 16 — 2026-12-03.** The round that read the round 15 fix, and found the gap the
fix left open.

| Lens                        | Result                                                                                               | Where it landed                        |
| --------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------- |
| Verification over the fixes | **3 defects checked — 1 open — 1 CRITICAL** — the run opened over positions the reader does not hold | the fork, in one commit, with one test |

**The run opened over positions the reader does not hold.** The round 15 fix made the
run open at the lowest hole the reader knows about, and it named **that** hole — but
not the positions **between** the hole and the key the reader applied. So when the
hole was filled later, the watermark walked over the positions in between, which were
never applied: the reader claimed a state it did not have, the peer saw a watermark
above those writes and never sent them again, and the writes were lost for good. The
span is named now, and the naming is bounded like every other hole.

**And the verdict.** The one is fixed in the fork, with a test. The contract is still
Draft, and the reason has not changed: **R23, R24, R26 and R27 are owed**, and R25 is
partly landed.

**Round 18 — 2026-12-03.** The round that closed the loop by checking the question the
whole programme kept circling: **what happens to an entry the reader refuses?**

| Lens                       | Result                                                                                | Where it landed                        |
| -------------------------- | ------------------------------------------------------------------------------------- | -------------------------------------- |
| The refusal, on every path | **1 HIGH found** — the insert and the update refused a peer's write without naming it | the fork, in one commit, with one test |

The **delete** named the position it refused. The **insert** and the **update** did
not: a peer's write that was refused was simply lost, with no record that it was ever
sent, and the peer never asked for it again. Every path that refuses a peer's write
names the position now. The paths that refuse an entry the reader **holds** — the
regression below the watermark, the equivocation — name nothing, because the position
is held and naming it would ask the peer for what the reader already has.

### Where the loop stands

Sixteen rounds of adversarial review ran against the apply path, and every CRITICAL and
every HIGH that a lens found is **fixed in the fork**, each with a regression test that
fails without the fix. The rounds did not converge on the first try, and the record
above says so: round 9 replaced a refusal with an eviction and round 10 withdrew it,
because an eviction made the reader's claim false; round 13 made the recovery fail and
round 14 restored its tolerance, because one unapplicable entry in a reader's own log
made the database unopenable. A review that reports only its hits is a review that
reports nothing; the rounds that found a mistake in the previous round's fix are the
rounds that made the contract true.

**What the contract's acceptance accepts.** It accepts the **contract**: the
twenty-eight requirements are stable, approved and ready for the fork to implement
under its own process. It does **not** accept the substrate's compliance with them,
and the ledger keeps the gap visible:

| Requirement | What is still owed                                                                                                                                                                                                                                                                                   |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **R23**     | ~~an **attested** opening of a run: the substrate cannot know one, and a peer that opens a run at a key it has one entry for can claim the writer's whole state~~ — **landed in v1.0.4**: the writer publishes where its run starts, the served range carries it, and the reader opens its run there |
| **R24**     | the **binding of an epoch to the peer that established it**: the substrate's bound on the writers it tracks refuses a writer beyond it, and the binding is what makes that bound harmless                                                                                                            |
| **R25**     | ~~the **verification of the entry's own check**: the adapter that holds the session key verifies it, and the substrate's own entry point does not~~ — **landed in v1.0.3**: the substrate verifies the check itself, and a substrate that holds no key refuses the entry                             |
| **R26**     | the **retained record of an applied position**: the equivocation window is in memory, and a restart forgets it                                                                                                                                                                                       |
| **R27**     | the **record of an entry that can never be applied**: the reader names a refused position and the peer asks again for an entry that will be refused again                                                                                                                                            |

**The contract is Accepted, the review is complete, and the gap is on the ledger.**
Those three statements are not in tension: a requirement that is written down and not
met is a gap, and the gap belongs in the ledger rather than in a promise. **RFC-0977's
Rule S9 stays blocking** until the substrate can answer for the three requirements
above — R24, R26 and R27, R23 having landed in v1.0.4 and R25 in v1.0.3 — and the
mission moves to `open` because the RFC is no longer pending.

## Adversary Analysis

### Decision Table

| #   | Decision                                                            | Who benefits from breaking it                                                        | Cost to them                         | What they gain                                                                                                 | Our defense                                                                                                 | Cost to legitimate operation                                                            | Residual risk                                                                              | Acceptable?                                                                   |
| --- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ------------------------------------ | -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| D1  | **The apply is keyed, and the key is the row's identity**           | An attacker who wants to overwrite a row the reader wrote                            | Nothing — the entries are ordinary   | The reader's own state, silently                                                                               | R1 and R4: the apply resolves the key and refuses a conflict it cannot order                                | A key resolution per entry, and a key index per replicated table                        | A table with no key cannot be protected by this rule                                       | Yes — and it is the substrate's decision how to key such a table              |
| D2  | **The ordering key is the writer's LSN**                            | An attacker who replays a stale row                                                  | Nothing                              | A revoked fact, alive again                                                                                    | R2: a row version carries the writer's LSN, and an older entry is refused                                   | One LSN per row version, and a comparison per apply                                     | Two writers on one table make the LSN a partial order                                      | Yes — the registry has one writer                                             |
| D3  | **Destructive operations are refused against an append-only table** | An attacker who wants to delete a revocation                                         | A peer can send the delete           | The revocation, gone at every peer                                                                             | R7: the table is declared append-only and the delete is refused                                             | A declaration per table, and a refusal the writer may find surprising                   | A table declared append-only that the writer genuinely needs to delete                     | Yes — a table that needs deletes is not declared append-only                  |
| D4  | **The replicated apply is separate from crash recovery**            | Nobody — this is a clarity requirement                                               | —                                    | —                                                                                                              | R16                                                                                                         | A second entry point, and some shared logic                                             | The two paths can drift apart                                                              | Yes — the separation is what lets each have the semantics it needs            |
| D5  | **The watermark advances only across a contiguous range**           | An attacker who wants a peer to believe it is caught up                              | Nothing — a dropped entry is free    | A reader that has a hole in its state and claims not to                                                        | R10 and Rule L2: the gap is recorded, and the watermark stays below the hole                                | A gap set per peer, and a re-request of each hole                                       | A hole that is never filled keeps the reader from claiming a completeness it does not have | Yes — the alternative is a watermark that lies                                |
| D6  | **The integrity check is cryptographic and covers the header**      | An attacker who wants to forge a row's ordering key                                  | Nothing — a header field is one byte | An entry the reader applies in the wrong order, or does not apply at all                                       | R15: the check covers the header and the payload, and the flags that select the parse are inside it         | One keyed verification per entry, and a session key the substrate already holds         | A peer that holds no session key cannot verify, and must refuse                            | Yes — a CRC over the payload is a corruption detector, not a forgery detector |
| D7  | **The entry's authority is verified before it is applied**          | An attacker who wants a forged revocation to propagate                               | A valid signature, if they have one  | The peers accept a revocation nobody signed, or refuse a real one                                              | R18: the signature is verified over the row's signed bytes, and the content address is checked against them | One verification per row, which the substrate does without knowing what a revocation is | The substrate must be told what the signed bytes are — the registry's own rule             | Yes — a revocation that nobody signed is not a revocation                     |
| D8  | **The entry is bound to its session, and the key carries an epoch** | An attacker who wants to inject from a stale session, or to confuse a rotated writer | Nothing — a replay is free           | A reader applying an entry from a peer that is no longer the writer, or refusing every entry from a new writer | R19 and R17: the entry is bound to the authenticated session, and a writer epoch resets the number space    | An epoch in the ordering key, and a session identifier per peer                         | A reader that replicates two writers carries two epochs                                    | Yes — the epoch is what makes a rotation a rotation rather than a regression  |

### Decision 1 — the apply is keyed

1. _Who benefits from breaking it?_ An attacker who wants a replicated write to land on
   a row the reader wrote, or on a row the reader will read.
2. _What does it cost them?_ Nothing — the entries are ordinary rows.
3. _What do they gain if successful?_ The reader's own state, silently overwritten.
4. _Our defense and its cost:_ the apply resolves the row's key and refuses a conflict
   it cannot order. The cost is a key resolution per entry and a key index per
   replicated table.
5. _Residual risk:_ a table with no key cannot be protected by this rule, and the
   contract says so rather than assuming every table has one.

### Decision 2 — the ordering key is the writer's LSN

1. _Who benefits from breaking it?_ An attacker who can replay a stale row.
2. _What does it cost them?_ Nothing — a replay is free.
3. _What do they gain if successful?_ A revoked capability, alive again at the peer.
4. _Our defense and its cost:_ a row version carries the writer's LSN, so an older
   entry cannot replace a newer one. The cost is one LSN per row version.
5. _Residual risk:_ two writers on one table make the LSN a partial order, and the
   registry's single writer is what makes the rule sufficient.

### Decision 3 — destructive operations are refused

1. _Who benefits from breaking it?_ An attacker who wants a revocation deleted.
2. _What does it cost them?_ Nothing.
3. _What do they gain if successful?_ The revocation, gone at every peer.
4. _Our defense and its cost:_ an append-only table refuses deletes, truncates and
   drops. The cost is a declaration, and a refusal the writer may find surprising.
5. _Residual risk:_ a table wrongly declared append-only cannot be cleaned up by the
   replication path at all.

### Decision 4 — the replicated apply is separate from crash recovery

1. _Who benefits from breaking it?_ Nobody — this is a clarity requirement, and it
   protects against a future change that would break recovery.
2. _What does it cost them?_ —.
3. _What do they gain if successful?_ —.
4. _Our defense and its cost:_ the separation is explicit, and the cost is a second
   entry point.
5. _Residual risk:_ the two paths can drift apart, and a shared helper is what keeps
   them from.

### Decision 5 — the watermark advances only across a contiguous range

1. _Who benefits from breaking it?_ An attacker who wants a peer to believe it has
   caught up when it has not — because a peer that believes it is caught up stops
   asking for what it is missing.
2. _What does it cost them?_ Nothing. A dropped entry is free, and the fork's serving
   path drops entries today without an error.
3. _What do they gain if successful?_ A reader that is permanently behind and does not
   know it. The fact it is missing is one nobody can prove is absent.
4. _Our defense and its cost:_ the gap set and Rule L2. The watermark advances only to
   the last contiguous applied entry, and a hole is recorded and re-requested. The cost
   is a gap set per peer and a re-request per hole.
5. _Residual risk:_ a hole that is never filled keeps the reader from claiming a
   completeness it does not have — which is the correct behaviour, and a liveness
   cost rather than a safety one.

### Decision 6 — the integrity check is cryptographic and covers the header

1. _Who benefits from breaking it?_ An attacker who wants to change an entry's
   ordering key, or its flags, without touching its payload.
2. _What does it cost them?_ Nothing. The header is thirty-two bytes and the flags
   are one byte of it.
3. _What do they gain if successful?_ The compressed flag selects the parse and the
   commit marker selects whether a transaction's rows are applied at all. A single
   flipped bit changes what the reader does with the entry.
4. _Our defense and its cost:_ R15. The check covers the header and the payload, and
   it is keyed with the session key the transport already holds. The cost is one
   verification per entry.
5. _Residual risk:_ a peer that holds no session key cannot verify, and must refuse
   rather than accept unverified. The substrate's design decides where the key lives.

### Decision 7 — the entry's authority is verified before it is applied

1. _Who benefits from breaking it?_ An attacker who wants a forged revocation to
   propagate, or who wants a real revocation to be rejected so that it never reaches
   the peers that would have honoured it.
2. _What does it cost them?_ A valid signature, if they have one. If they do not, the
   attack is a denial of propagation.
3. _What do they gain if successful?_ The peers accept a revocation nobody signed, and
   a capability holder loses it against a peer set that never saw the truth.
4. _Our defense and its cost:_ R18. The substrate verifies the signature over the
   row's signed bytes and checks that the row's content address matches those bytes.
   The cost is one verification per row, and the substrate needs no knowledge of what
   a revocation is — it needs to know which bytes are signed.
5. _Residual risk:_ the registry's rule about which bytes are signed has to reach the
   substrate. That is the registry's rule, and it is where it belongs.

### Decision 8 — the entry is bound to its session, and the key carries an epoch

1. _Who benefits from breaking it?_ An attacker who wants to inject from a session
   that is no longer the writer's, or who wants a rotated writer's every entry to be
   refused.
2. _What does it cost them?_ Nothing. A replay is free, and a stale session costs
   nothing to keep.
3. _What do they gain if successful?_ Either an injection, or a reader that refuses
   every entry from a new writer and never converges again.
4. _Our defense and its cost:_ R19 and R17. An applied entry is bound to the
   authenticated session's peer identity, and the ordering key carries a writer epoch
   so that a rotation resets the number space instead of looking like a regression.
   The cost is an epoch in the key and a session identifier per peer.
5. _Residual risk:_ a reader that replicates two writers carries two epochs, and the
   substrate's design decides where they are held.

## Economic Analysis

A capability is a bearer instrument, and a revocation is the instrument's death. The
economic attack this contract closes is the double-spend: a holder whose capability was
revoked on the writer spends it at a peer that has not applied the revocation, or that
had it cleared by a replayed stale row.

This RFC introduces no role and changes no stake requirement. For any future RFC that
puts participants behind this path, the dual-stake requirement applies: 1,000 OCTO
global stake plus the role-specific stake per `docs/04-tokenomics/token-design.md`.

### Token Economics Reference

The dual-stake model is unchanged by this RFC: no new role, no new stake requirement,
and no change to the existing role tokens.

## Compatibility

**The tree is pre-production**, and so is the fork's replication path: there is no
deployment to be compatible with.

The breaks this contract requires:

1. **The integrity check covers the header, and it is keyed.** An entry written by an
   older build does not verify against a newer build, and an entry written without a
   session key does not verify at all. A writer and a reader must agree before they
   replicate to each other, and the answer is a clean break with both sides rebuilt —
   not a dual-write window.
2. **A replicated `CreateTable` no longer replaces the reader's state** in that table.
3. **A replicated `Delete` no longer deletes a row the reader wrote.**
4. **A row version carries the ordering key and the writer's epoch**, so the version's
   layout changes.
5. **The replicated apply becomes a separate entry point**, and the recovery path keeps
   its own semantics.
6. **The relayed entry keeps the sender's ordering key**, so the reader's local LSN
   counter is no longer what the peer reads back. A peer that compared acked LSNs
   across a relay must now compare them in one number space.
7. **The reader's replication state gains a gap set and a per-peer key**, so the
   state a reader persists is not the state it keeps today.

**Forward-engineering guidance.** When the deployment arrives, the mechanism will be:
the writer streams its log; the reader applies it in the writer's ordering order and
advertises the watermark; a peer that missed the window installs a snapshot at one cut
and re-requests the gap. The cost is one index lookup, one comparison, one column-name
lookup per column, and one keyed verification per applied row, plus a snapshot's worth
of install when a peer falls behind. For it to be safe: the substrate must meet
R1–R28, the transport must authenticate the writer, and a reader whose watermark is
behind must not answer authoritatively. None of that is an obligation until a
deployment exists.

## Test Vectors

**The vectors are written over a TEXT-keyed table, and that matters.** v0.1's vectors
were specified over `INTEGER PRIMARY KEY` tables, where the physical row id **is** the
key — so a reader that installs the row at the row id passes them. The defect they were
meant to catch is invisible to them. A text key makes the row id and the key different
things, which is the condition the contract is about.

**The vectors are executable today, and they live in the mission.** The adapter trait
exposes a **writer-LSN
accessor** — `held_writer_state` — so a reader can be asked which writer LSN it
holds, and what it holds of that writer's state. R12's vectors are executable and are
executed: the fork refuses a replicated delete of a row the reader wrote, refuses a
replicated truncate and drop against a table that holds one, and refuses all three
against an append-only table. R8's are too: a replicated alter the reader's schema
cannot accept is reported as a drift, and the reader's schema is left alone. As of
v1.0.1 the trait also exposes the **reader-state read** — `reader_row`, a table and a
key's values, answered with the row the reader holds under them — so "the reader
holds the writer's state" can be asserted end to end by a test on this side, and as
of v1.0.2 it exposes the **snapshot install** — `install_snapshot`, the segments as
bytes, the cut they share, the writer they are the writer's. As of v1.0.4 it also
exposes the **attested opening** — `note_writer_start`, the point the writer
published for that epoch — and a served range carries the point the writer's run
starts at, so the reader can open its run there. The
vectors themselves live in mission `0978-the-replicated-apply-compliance`, in
`crates/octo-storage-core/tests/replicated_apply_compliance.rs`, over a text-keyed
table and a real adapter: **all twenty-five are executed**.

| ID         | Input                                                                                | Expected                                                                                                                                                          |
| ---------- | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0978-1  | A writer commits ten rows into a text-keyed table; a reader applies the range        | the reader's **contents** equal the writer's, looked up **by key**; the reader's watermark is the writer's LSN                                                    |
| TV-0978-2  | The same range applied twice                                                         | the state is unchanged and the watermark did not move                                                                                                             |
| TV-0978-3  | An older post-image applied after a newer one                                        | refused; the newer row stands                                                                                                                                     |
| TV-0978-4  | A replicated row whose key holds a local row                                         | the local row stands; the peer write does not overwrite it                                                                                                        |
| TV-0978-5  | A replicated row for a table the reader does not have                                | reported; the range **aborts** there; the watermark does not advance                                                                                              |
| TV-0978-6  | A replicated row whose payload does not decode                                       | reported; the watermark does not advance                                                                                                                          |
| TV-0978-7  | A replicated delete of a row the reader wrote                                        | refused                                                                                                                                                           |
| TV-0978-8  | A replicated delete of an append-only table                                          | refused                                                                                                                                                           |
| TV-0978-9  | A replicated `CreateTable` for a table the reader has, with a matching schema        | the reader's rows in that table survive                                                                                                                           |
| TV-0978-10 | A replicated `CreateTable` with a different schema                                   | reported as a drift; the reader's schema is left alone                                                                                                            |
| TV-0978-11 | A byte of the entry's header flipped                                                 | the integrity check fails; the entry is refused                                                                                                                   |
| TV-0978-12 | A snapshot installed into a live reader, then a log range applied                    | the reader holds the writer's state; the watermark is the snapshot's cut, and the gap is re-requested                                                             |
| TV-0978-13 | The reader's own local rows and the peer's rows, interleaved                         | neither collides; both are present                                                                                                                                |
| TV-0978-14 | A replicated entry at or below the applied watermark, with different content         | reported as a regression; the watermark does not move                                                                                                             |
| TV-0978-15 | The reader applies entries 1 to 10, then 12 to 20                                    | the watermark stops at 10; the hole is recorded; the reader does not claim to hold 20                                                                             |
| TV-0978-16 | A batch whose third entry names a table the reader lacks                             | the first two are applied; the third is reported; the watermark sits at the boundary; the failure is distinguishable                                              |
| TV-0978-17 | Two different entries arrive for one writer and one ordering key                     | reported as equivocation; neither is applied                                                                                                                      |
| TV-0978-18 | A row whose revoker's signature does not verify                                      | the row is not attributed, and is not applied as though it were                                                                                                   |
| TV-0978-19 | A row whose content address does not match its bytes                                 | refused                                                                                                                                                           |
| TV-0978-20 | The reader restarts                                                                  | the watermark is the one it had before the restart, not zero                                                                                                      |
| TV-0978-21 | The writer is rotated                                                                | the new writer's first entry is applied, not refused as a regression                                                                                              |
| TV-0978-22 | The peer's table has a column the reader's does not                                  | the entry is refused or mapped by name; it is never mapped by position                                                                                            |
| TV-0978-23 | A replicated table named `../../somewhere/else`                                      | refused as an invalid identifier; no directory is created outside the database's own                                                                              |
| TV-0978-24 | The reader joined the writer's stream at key 500, with nothing attesting the opening | the reader does **not** report that it holds the writer's state there; the keys below the opening are named as missing; the watermark after key 501 is 501        |
| TV-0978-25 | The writer published where its run starts, and the reader took that point            | the opening is **attested**: the reader reports that it holds the writer's state, and the keys below the opening are the writer's history, not the reader's holes |

**Where the vectors stand (v1.0.4).** **All twenty-five are executed**, in
`crates/octo-storage-core/tests/replicated_apply_compliance.rs`, over a text-keyed
table and a real adapter. Three of them needed work on both sides to get there, and
the work found what they were written to find:

| Vector       | What it needed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-12        | **R13**: the substrate's install existed, and the **trait** exposed no path to it. The trait now carries the install — the segments as bytes, the cut they share, the writer they are the writer's — and the fork implements it over the segment's own schema.                                                                                                                                                                                                                                                                                              |
| TV-20        | **R14**: the ledger said the watermark was rebuilt from the reader's own log, and it was not. The reader relays a peer's entry into its own log, and the recovery replays the entries of **committed** transactions; a relayed entry carries the **peer's** transaction id, so with no commit marker the recovery treated it as in-doubt and skipped it. The reader lost the peer's rows and its watermark on every restart. The reader now commits what it relays.                                                                                         |
| TV-24, TV-25 | **R23**: the reader opened its run at the first entry it received, and nothing attested that key. The reader told the peer it held the writer's whole state at that key, and it did not ask for the keys below — which the writer may have retired and cannot serve. The writer now publishes where its run starts, the served range carries it, and the reader opens its run there. An opening that is merely received is **not** attested: the keys below it are named as missing, and the reader does not report that it holds the writer's state there. |

**TV-17's wording disagrees with R20, and R20 governs.** The vector table says
"neither is applied"; R20 says the reader "**refuses** the second entry and **keeps**
the first". The first entry was applied before the second arrived, and a reader that
un-applied it would have to forget a fact it already holds. The vector is executed
against R20's rule and the disagreement is recorded in the test itself.

**TV-24's wording disagreed with R23, and R23 governs.** The vector table said "the
keys below it are not reported missing"; R23 says the keys below an opening the
reader **merely received** must be named as missing. The requirement governs, and
the table is restated. The two cases are now told apart by what attests the
opening: the keys below an opening the writer **attested** — a snapshot's cut, or
the point the writer published for that epoch — are the writer's retired history,
and the reader does not ask for them; the keys below an opening the reader assumed
are named, because the reader does not know that they are retired, and the reader
does not report that it holds the writer's state there. TV-24 and TV-25 are the
two halves of that, and the disagreement is recorded in the tests themselves.

## Alternatives Considered

| Approach                                                   | Pros                                                                                       | Cons                                                                                                                                      |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| **The substrate's apply path meets the contract** (chosen) | the protocol does not change; the trait's contract becomes true; the cost is one substrate | the fork must change; the reader's local path and the replicated path share the version store                                             |
| A consumer-side workaround (the registry's tombstone)      | no substrate change; the registry's revocation is protected                                | it protects one failure class; three others are unreachable from the consumer's side; the substrate stays broken for every other consumer |
| A new replication protocol with its own envelope           | full control over ordering and keying                                                      | a new wire format, a new session manager, a new consumer; a whole protocol to re-specify for a defect that is one keyed write             |
| Require an `INTEGER PRIMARY KEY` on every replicated table | the row id _is_ the key, so R1 is nearly free                                              | excludes every table with a composite or text key; the row id still differs between nodes for a text key                                  |
| Make the writer emit the key explicitly in the entry       | the reader need not derive it                                                              | a wire-format change to the log, and every existing writer must change together                                                           |

## Implementation Phases

The implementation is the substrate's, and it is external. The phases below are stated
as the contract's phases; the fork owns their design.

**These phases are blocking.** RFC-0977's Rule S9 says the missions do not start until
the substrate meets the requirements, and this RFC does not soften that: **the
cipherocto-side phases MUST NOT start until the substrate demonstrates R1–R28.** A
pointer to a set of requirements is not a prerequisite, and the first review round
found that the difference between those two things is the difference between a
guarantee and a hope.

### Phase 1 — the reporting order

The replicated apply becomes its own entry point; every failure is reported with a
distinguishable cause; the watermark becomes the writer's ordering key, per peer and
persisted; the integrity check covers the header and is keyed. (R9, R14, R15, R16, R17)

### Phase 2 — the key, the columns and the order

Rows are addressed by their key, their columns are mapped by the names the entry
carries, an entry carries a check that covers its header, and a row version carries
the ordering key and the writer's epoch. (R1, R2, R3, R4, R15, R19, R20)

**R1 and R2's slices of this phase have landed.** The columns are mapped by the
**names the entry carries**, and the rows are addressed by their **key**: the store
keeps a key index, and the replicated apply resolves the row through it rather than
through a physical row id.

**R15's slice of this phase has landed too.** The entry carries a **keyed** check
that covers its **header** as well as its payload: the serving side puts the check
on every entry it hands out, and the reading side verifies it before the entry is
applied. The flags that select the parse and the LSN that orders the entry are
inside the check, so neither can be changed without detection.

**R20's slice of this phase has landed as well.** Two different entries for the
same writer and the same ordering key are detected and reported as an
**equivocation**: the reader refuses the second entry, keeps the first, and never
resolves the conflict by arrival order.

**The writer epoch is on the wire now.** The chunk names the writer whose entries
it carries, and the serving side names it from the entries themselves, so the
reading side knows the number space it is holding without parsing them. The
session binds the peer to the writer the chunk names, and the reader's statement
of what it holds is made per peer, in that peer's session. What is left of this
phase is the statement's delivery on the wire.

### Phase 3 — the destructive operations and the atomicity

The append-only table kind; the refusal of deletes, truncates and drops against it; the
non-destructive DDL; the definition of a schema match; the all-or-nothing apply. (R5,
R7, R8, R11, R12)

**R12's slice of this phase has landed.** The append-only table kind is the schema's,
the three destructive operations refuse what they must not take, and the row's origin
is what lets them know. **R8's slice has landed too**: the schema match is the
contract's rule, and a change the reader's schema cannot accept is reported as a
drift rather than printed to stderr. What is left of this phase is the non-destructive
DDL (R7's second clause).

**R11's slice of this phase has landed too.** The batch apply stops **exactly**
at the first failure, the entries after it are not applied, and the reader's
watermark sits **at** the boundary rather than above it. A partial apply is
detectable: the failure says how much of the batch the reader holds and which
entry failed.

**Where the phases stand after the proofs.** RFC-0977's three missions are landed, and
the last of them — the proofs — ran the substrate over a **real adapter and a real
registry file** rather than over a stand-in: the writer's log is read through the
substrate's `read_wal_range` and applied at the peer through its `apply_wal_entry`. The
vectors are in `crates/octo-ident-storage/tests/revocation_proofs.rs`, one test each.

What that demonstrated, over the real path:

| requirement                                                                                        | what the proofs showed                                                                                                                      |
| -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| R1, R2 — the row is addressed by its key, the values by their names                                | **landed**: the peer's rows arrive under the writer's key and carry their column names                                                      |
| R3, R4 — the ordering key, and the refusal of an entry at or below the watermark                   | **landed**: the stale holder row of TV-0977-3 is **refused** as a regression, and the refusal is what keeps a revocation from being cleared |
| R5 — the apply is idempotent by content                                                            | **landed**: the replay of TV-0977-2 leaves one row and does not move the watermark                                                          |
| R8 — a difference of shape is a drift                                                              | **landed**: the peer whose table differs aborts with the drift error and holds no event row                                                 |
| R10, R11 — the watermark does not advance past a failure, and the prefix ends at the first failure | **landed**: the drifted entry does not advance the watermark                                                                                |
| R12 — the append-only table refuses the destructive operations                                     | **landed**, and the registry's own tables now use the kind, so a replicated `DELETE` on `revocation_events` is refused at the peer          |
| R15, R17 — the keyed check, and the reader's statement of what it holds                            | **landed**: the entries the peer applied were sealed, and the watermark the test compared is the adapter's own statement                    |
| R9 — a distinguishable cause                                                                       | **landed**: the drift and the destructive refusal are different causes, and the tests match on them                                         |

What the proofs did **not** demonstrate, and what is therefore still open:

| requirement                                                                | what is missing                                                                                                                                                                                                                                                               |
| -------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R13 — a snapshot installs into a live reader                               | **the reader has no public path that installs a snapshot into a live reader and advances its watermark to the snapshot's cut.** TV-0977-9 is marked blocked on it — the **substrate** has the path, and the trait now carries it (v1.0.2), so the tree's own vectors drive it |
| R14, R17's persistence and S10 — the peer tracks the writer's LSN per peer | **the cipherocto side does not track it.** TV-0977-10 is marked blocked on it                                                                                                                                                                                                 |
| R18 — the row's authority is checked                                       | **the registry's rows do not carry the `authority` column**, so this check does not reach them; the registry verifies the record when it reads the row instead (RFC-0977 Amendment 5). The trade-off is stated there                                                          |
| R6, R20 — the key conflict and the equivocation                            | **not demonstrated by these proofs**: they need a malicious writer, which an honest registry cannot produce. The fork's own tests cover them                                                                                                                                  |

**So the phases are not blocked on the substrate any more — they are blocked on the two
gaps above, and those gaps are named.**

### Phase 4 — the snapshot and the contiguity

A public install path, one cut across the tables of a snapshot set, the watermark that
names it, and the gap set that lets the watermark stop below a hole. (R10, R13)

### Phase 5 — the authority

The substrate verifies the revoker's signature over the row's signed bytes and checks
the content address against them, without needing to know what a revocation is. (R18)

**What this phase needed before it could start — and where it landed.** The substrate
checks two things: that the signature over the row's signed bytes verifies, and that
the content address matches those bytes. Both needed a rule that **both trees** can
read, and the rule landed on 2026-11-29 in the only place that works:

- the **signed bytes**: the record's canonical encoding with the signature slot zeroed
  and the address slot zeroed. RFC-0957-A2 Rule R6 defines the convention, and the
  canonical encoding now lives in `crates/octo-protocol`.
- the **content address function**: BLAKE3-256 over a domain-separated prefix, in the
  same crate. v0.10 named the type and not the function; v0.11 names the function.

**The cipherocto tree is the canonical reference, and the substrate reaches it.** The
fork depends on `octo-protocol` by git, the way it already depends on `octo-sync` and
`octo-determin`. Two homes were ruled out: the holder registry's crate depends on the
storage substrate, so a substrate depending on it would close a dependency cycle, and
the capability crate carries the ZK library, which a database has no business
inheriting to check a signature. `octo-protocol` is a leaf that carries neither.

**The signature primitive came with it.** The fork has no Ed25519 of its own and needs
none: the shared crate holds the verification, and the substrate hands over the row's
authority bytes and asks whether they verify. The dependency decision the fork was
faced with is therefore not the fork's to make.

### What has landed

The substrate cuts its own slices, and they do not line up one-for-one with this
document's phases: a slice is a run of code that stands on its own, and this
document's phases are ordered by dependency. The table below records what the
substrate has actually done, requirement by requirement.

| Requirement                                                                      | What the substrate now does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R9 — every failure is reported with a distinguishable cause                      | **landed.** the substrate's error surface carries a cause per failure, and the replicated apply returns it rather than dropping the entry — and the cause reaches the wire code that names it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| R16 — the replicated apply is separate from crash recovery                       | **landed.** the apply has two modes; recovery keeps the tolerant one, and the replicated apply aborts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| R7 — a replicated DDL does not destroy the reader's state                        | **landed.** a replicated `CreateTable` for a table the reader has is a no-op when the schema matches, and a reported drift when it does not                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| R21 — a peer's name never becomes a path                                         | **landed.** the substrate validates a table name against the lexer's own identifier rule, and refuses one that is not an identifier                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| R10, the reader's half — the watermark advances only over a contiguous run       | **landed.** the reader tracks the writer's keys per writer epoch, and the watermark it reports is the last **contiguous** key it applied; the holes are recorded beside it, and the watermark advances only after the apply succeeded and the entry was written                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R14 — the relay keeps the writer's key, and serves it under that writer's epoch  | **landed, both limbs.** The entry carries the writer's epoch and the writer's LSN beside this node's own LSN; a relayed entry keeps the key it was given, and a local entry is given the local one. **The persistence limb landed too — and it was broken until v1.0.2.** The recovered version carries the writer's key, so the ordering rule still protects a row after the reader restarts, and the watermark is rebuilt from the reader's own log rather than from a side file. The claim was true of the mechanism and false of the outcome: the reader relays a peer's entry into its own log, and the recovery replays the entries of **committed** transactions. A relayed entry carries the **peer's** transaction id, so with no commit marker for it the recovery treated the entry as in-doubt and skipped it — and the reader lost the peer's rows **and** its watermark on every restart, and asked the peer for the whole run again. The reader now commits what it relays, in its own log, and the watermark is rebuilt from there as the ledger said it was. **And the serving half has landed now.** The serving side is not always the writer: a node that holds another writer's entries has to serve them, and it has to serve them under **that** writer's epoch, in that writer's number space — because the local LSN space is the node's own, and a request for a writer's range cannot be answered by reading the local range. So the range is read **by writer**: the entries of the named writer, in the named writer's number space, and the holes in that space. The request names the writer it asks for, and a writer epoch of **zero** means "the writer you are" — it is how a reader that does not know the writer's epoch yet asks for it, and the chunk that comes back names it. Zero is never a writer's epoch, so it is free to carry that meaning. A writer the serving side does not hold is served as an **empty range that names that writer**, so the peer is told which writer it is about and that there is nothing of it — and where the range is read with its holes, the range it cannot serve is named as the hole it is, because a range the log does not reach is a gap and not a silent short read. **The claim the node makes about the writers it holds includes its own.** The applied window tracks the writers a node **replicated**, and the node's own entries are not a replication of anything — so a node that had written fifty rows said that it held nothing at all, and a peer that asked it for entries was told that there was nothing to ask for. The node holds its own writer's entries by writing them: they are in its own log, and it is the writer. So the own writer is answered alongside the replicated ones, with the cut this node's own LSN says. And the peer says **which writers it holds**, because a reader that does not know that a peer holds a writer would never ask it for that writer's entries; the statement is per peer, and it lives in that peer's session. |
| R3 — a row version carries the ordering key                                      | **landed.** the installed row version carries the writer's epoch and the writer's LSN of the write that produced it, and a version whose key is older than the installed one does not replace it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| R4 — an entry at or below the watermark is refused                               | **landed.** the replicated apply compares the entry's ordering key against the **applied watermark**, not only against the installed version's key. An entry at or below the watermark whose content the reader does not hold is refused and reported: the state the watermark claims was never there, and installing the entry would paper over that. An entry whose content **is** already installed is a replay, and a replay is a no-op. The rule applies to a delete as well as to a write                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R5 — the apply is idempotent by content                                          | **landed.** the same key with the same content is a replay and a no-op, and the same key with different content is reported as a conflict                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R10, the serving half — the serving side names its holes                         | **landed.** the writer reads a range and reports the holes in it: an entry it cannot read is a named gap, and the tail the log does not reach is a gap too. An aborted transaction's entries are not served; an in-doubt transaction's entries are                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| R13 — a snapshot installs into a live reader                                     | **landed, on both sides as of v1.0.2.** the reader has a public install path: the rows go in as the apply puts them in, the reader's own table is not replaced by the segment's, and every table of one set shares one cut — the cut the reader advertises afterwards. And the **trait** carries it: `install_snapshot` takes the segments as bytes, the cut they share and the writer they are the writer's, so a caller on this side can drive the install and check the watermark that follows it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| R18 — the row's authority is checked                                             | **landed.** The canonical encoding of the signed bytes lives in one place — `crates/octo-protocol` — and the substrate depends on it by git, so the two sides cannot compute different bytes for the same revocation. The substrate hands the row's authority bytes over and the shared tree does the rest: the signature over the signed bytes, and the carried content address against the derived one. The check runs **before** the install, not after it. The authority rides in a column named by the shared crate (`AUTHORITY_COLUMN`), and a table that declares it not nullable must arrive with one — so a peer cannot drop the authority out of a row to get past the check. A row whose authority does not verify is refused and reported, and the refusal reaches the wire as `E_SYNC_AUTH_FAIL` — the code that names a signature that does not hold. The bytes are pinned by a fixture both trees check (`tests/fixtures/revocation_tv_0957a2.hex`), so a change to the encoding breaks both sides at once                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R17 — the reader states which writer LSN it holds                                | **landed.** The substrate's half was in place first: the adapter trait carries `held_writer_state`, and the fork answers it — the writer LSN the reader holds, and separately whether it holds that writer's **state** or only a **cut** of it. The two travel together on purpose: the watermark is the last **contiguous** writer LSN applied, so a hole always sits **above** the cut, and a reader that reported only the cut would let a peer read it as completeness. `None` means the reader holds nothing of that writer at all, which is a different thing from holding a cut of it, and the accessor is keyed by the **writer's epoch** because a rotation resets that number space. RFC-0862 v1.8.1 records the trait's change. **What was missing was the other half: the statement the reader made was its local LSN, and the reader could not say which _writer_ it was talking about.** A reader that replicates two writers holds two cuts, and a statement that named neither of them — or named the wrong one for the peer it was made to — would tell a peer "you are behind" when it is not, or "you are caught up" when it is not. So the writer's epoch **travels with the entries**: the chunk names the writer whose entries it carries, and the serving side names it from the entries themselves, so the name is true. The reading side does not parse the entries — the substrate does that, and it is where the entry's format is known — so this is the only way the reading side can name the number space it is holding. A range that spans **two** writers has no single epoch and is **refused** rather than served under one of the two: a range that says "writer E" and carries another writer's entries says something false about what it holds. The session binds the peer to the writer the chunk names, and the reader's statement is the substrate's own claim about that writer, read in that peer's session — the statement is **per peer**, and it is made for the peer whose session established it. **The statement reaches the peer in the ack**: the ack carries the reader's own LSN _and_ the writer's cut, and says whether that cut is the writer's state or only a piece of it. The two claims are about two number spaces, and they travel together: a reader that reported only the cut would let a peer read it as completeness, when a hole above the cut means the reader's state is torn. The tests: the served range names the writer it belongs to, the session binds the peer to the writer the chunk names, the statement is made for the peer whose session established it, and the ack names the writer's cut and says whether it is a state                                                                                                                                                                                                                                                                                                                                                  |
| R2 — the values are mapped by the names the entry carries                        | **landed.** The apply maps the entry's column values by the **column names the entry carries**, and not positionally against the receiver's own catalog. The fork mapped them positionally, because the entry carried no names at all: a row version was a list of values, and nothing said which column each value belonged to. The two catalogs need not agree, and they stop agreeing the moment either side adds, drops or reorders a column — at which point a positional mapping puts every value in the wrong column, in a way no later check would catch. The entry now carries the names: a fifth row-version format holds them, one per value, in the entry's own order, and the writer's log writes it, so every entry the writer produces carries them. The relay copies the bytes without changing them. A payload written before the names existed decodes with no names, and the two paths treat that differently on purpose — the **replicated** apply refuses it, because mapping it would mean mapping it positionally, and the **recovery** path accepts it, because it is the reader's own log and the reader's own catalog. The mapping has two rules, and both follow from the entry being the row's post-image: a column the entry carries and the reader does not have is dropped, because the reader cannot store what it has no column for, and the schema difference was reported when the DDL arrived; a column the reader has and the entry does not carry holds null, because the entry is the whole row. The mapping happens **before** the authority check and before the watermark check, because both read the row's values against the reader's own catalog                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| R1 — the apply addresses the row by its key                                      | **landed.** The store keeps a **key index**: the table's key columns, taken as their values, mapped to the row that holds them. The replicated apply resolves a row through that index and not through a physical row id, so an insert or an update whose key is already present lands on the row that key names, and a replicated delete removes the row its key names. The reader's own row ids stay the reader's own — R1 changes how the apply **finds** a row, not how the reader **numbers** it. The index is maintained on every path that writes a row: the local single write, the local batch, and the replicated install. A schema change changes what the key is, so the index is rebuilt lazily on the next lookup rather than trusted across a change. A null in a key column is treated as a value rather than as an absence, because the fork's key columns are NOT NULL and the case does not arise in practice; the code says so where it decides it. Three tests say the rest: a replicated row lands on the row its key names, a replicated delete removes the row its key names, and the index holds every row every write path writes. The tests earned their place by **failing without the fix** — with the key lookup stubbed out, the reader held two rows under one key and the delete removed the wrong one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| R6 — a conflict is resolved by the ordering rule, never by a blind write         | **landed, all three clauses.** A conflict at one key is already resolved by the ordering rule and never by a blind write: an entry whose key is older than the installed one is a regression and is refused, an entry at the installed key is a replay when the content matches and a **conflict** when it does not, and an entry from another writer is not orderable and is reported. The indexes are updated through the **store's own path** rather than written around, and that is now pinned by a test: a replicated update that changes an indexed column's value leaves the index holding only the new value. Checking that clause found the path was already right — the index implementations replace a row's own entry when the row's values change — and the test earned its place by showing that the obvious fix, an explicit removal in the install path, changed nothing at all. The first clause was closed by **R1**: the apply resolves the row by its key, so two entries naming the same key land on the same row instead of creating two, and the conflict rule can now see them as one key                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| R11 — a batch is applied all-or-nothing, or the prefix ends at the first failure | **landed.** The adapter gained a batch apply: the entries go in the order they are given, and the batch stops **exactly at the first failure** — the entries after it are not applied. The failure carries the count that was applied, the index of the entry that failed, and the failure itself, so a partial apply is **detectable** rather than inferred: a peer that sent three entries and got an error back can tell whether the reader holds none of them, the first, or the first two. The reader's watermark therefore sits **at** the boundary — the last entry that was applied — and not above it, because the entry that failed was not applied and the reader does not hold it. The trait carries the method on the cipherocto side (RFC-0862 v1.9.0), and the fork's pin follows it. The test is the contract's own vector: a batch whose third entry names a table the reader lacks — the first two are applied, the third is reported as a schema drift, the fourth is not applied, and the watermark sits at the second entry's writer key, with the failed entry above the cut rather than in a hole                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| R15 — the entry carries a cryptographic check that covers its header             | **landed.** The serving side puts a **keyed** check on every entry it hands out, and the reading side verifies it before the entry is applied. The check is a keyed BLAKE3 hash over the entry's bytes, and it covers the **header** as well as the payload — the header holds the flags that select the parse and the LSN that orders the entry, so a check over the payload alone would leave both free to be changed without detection. A bare CRC cannot do this job: a peer that wants to change the header computes a valid CRC over the changed bytes as easily as over the original ones, so the check is a **MAC** and the comparison is constant-time. The check is **not stored in the log**: it is computed as the entry is served, so a change of key does not strand the entries the node wrote before it, and the log keeps the CRC it always had for its own corruption detection. The key is the transport's session key — this tree's mission `transport_key` — and the transport hands it to the substrate when the session is established, because the check is verified by whoever applies the entry. An adapter that holds **no key** refuses the entries it applies: a reader that cannot verify must refuse rather than accept, and an entry that arrives unverified is an entry whose flags and whose ordering key are the sender's to choose. The presence of the check is decided by the **length** and not by a flag: a flag that says "there is no check here" lives in the header, and a bit that can be flipped to skip the check is not a check. The transport stops parsing the entry's bytes altogether — the CRC it used to compute belonged to the substrate all along, and the substrate's own decode already checks the CRC over the header and the payload. The tests: a served entry carries the check and a reader that holds the key applies it, an entry whose **header** was changed does not verify, an entry without a check is refused, an entry sealed under another key is refused, and an adapter without a key refuses the entries it applies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| R20 — two entries at one writer position are an equivocation                     | **landed.** One writer has one entry at each position in its order, so two different entries for the same writer and the same ordering key are the writer contradicting itself about one place in its own log — and only one of them can be true. The reader **refuses** the second entry and keeps the first: it does not resolve the conflict by arrival order, because a reader that let the later entry win would hold a state that depends on the order the network happened to deliver the two entries in, and two readers that received them in opposite orders would hold different states of the same writer. The detection is at the **entry's** level and not only at the row's: the reader remembers the identity of the entries it applied, so two entries at one writer position that touch **different rows** are caught too, and the row-level rule alone would miss them. The identity is over the entry's **content** — the operation, the table and the payload — and not over its bytes, because the bytes carry this node's numbering, this node's knowledge of where the entry came from and the writer's clock reading: comparing the bytes would call a faithful relay an equivocation, and would call a replay one too. The cause is **distinguishable** and is its own: an equivocation is the peer's misbehaviour and not a storage failure, so it does not resolve by retrying, and it carries its own wire code (`E_SYNC_EQUIVOCATION`) and its own slash code (`SyncEquivocation`, `0x0024`), which names the position the peer contradicted itself about. The tests: two contents at one key are an equivocation and the first is kept, an equivocation on another row is caught, a relayed copy of an entry is not an equivocation, and the same entry applied twice is a replay and not an equivocation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| R19 — the entry is bound to its session, and the key carries an epoch            | **landed, both clauses.** The **ordering key's epoch** was the first half: a writer rotation resets the number space, so an LSN alone does not say which writer produced it, and the entry carries the writer's epoch beside the writer's LSN. The **session binding** is the second half, and it is a chain: the entry carries the writer's epoch, the epoch names the **peer that established that writer**, and that peer names the **authenticated session** it holds. The epoch travels with the entries, so the engine can make the binding without parsing them — the substrate is where the entry's format is known, and the transport does not parse. The peer that **first** delivers a writer's entries is the one that establishes it: a peer that delivers the same writer's entries later does not take the binding over, because the state the reader holds of that writer was established by the peer that first delivered it, and a reader that let a later peer take it over would be saying that a state it holds was established by whoever spoke last. The reader's statement of what it holds is made **in** that session and **for** that peer, and it names the writer's cut and says whether that cut is the writer's state or only a piece of it — so a writer can tell a reader with a hole from a reader that is caught up, and a reader that replicates two writers can say which cut belongs to which peer.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R8 — a difference of shape is a drift, and a drift is reported                   | **landed.** "The schema matches" now means exactly what this contract says it means: the same **key columns**, the same **column names**, and the same **types**, **in any order**. The rule was already there for the create-table path, and it was stricter than the contract in one way and looser in another. It compared the key columns **in order**, so a table whose key is (a, b) did not match a table whose key is (b, a) — and the order of a composite key is not part of the key. And it compared the **data type** alone, so two decimal columns with different scales matched, and two vector columns with different dimensions matched; a type's parameters are part of the type. The **alter** path was the bigger gap: an `ALTER TABLE` the reader could not apply was printed to stderr and the apply carried on, so the peer was told the change had been applied when it had not, and the drift was invisible. The change is now parsed before it is applied, checked against the reader's own schema, and a change the reader's schema does not accept is reported as a drift with the reader's schema left exactly as it was. The check asks the version store — the schema that is the source of truth — rather than the engine's cache of it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R12 — a destructive operation may not take the reader's own rows                 | **landed.** A row version now carries its **origin**: local, meaning this node wrote the row, or replicated, meaning a peer sent it. The origin is not the same fact as the ordering key — after a restart the reader's own rows and the rows a peer sent both carry the reader's local LSN, so the key cannot tell them apart and the origin is what does. The origin travels with the row in a fourth row-version format, and a version written before the origin existed is attributed to the reader, because the reader is the writer that cannot be ruled out. A relayed entry is marked remote in the log's header, so a restart rebuilds the same origins. A replicated delete of a row the reader wrote is refused and reported; a replicated truncate and a replicated drop are refused when the table holds a row the reader wrote. The tombstone a peer's delete installs carries the peer's key and the peer's origin, so the row stays in the writer's order and is not mistaken for the reader's own. The **append-only** table kind is the schema's, so that "a revocation is never cleared" is a property of the data and not of a write path: a table declared append-only refuses the three destructive operations whatever the peer asks for, and the kind travels with the schema, so a reader learns it from the replicated DDL                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| R22 — a replicated write may not take the reader's own row, number or key        | **landed.** A replicated write whose key names a row the reader wrote is **refused**: two writers wrote one key, and the reader says so rather than letting the peer's row win. A replicated write may not install onto the number a reader-written row holds, not even as a resurrection of a row the reader deleted, and a number the reader already gave to something else is not reused — the peer's row takes a free number from the reader's own counter instead. A **tombstone keeps its key** in the store's key index, so a peer's write under a key the reader deleted is refused by name and not only by number. The find, the number and the install are **one step** under the store's apply lock, so two applies that arrive together cannot each create a row under one key. A local commit may not take a peer's row's place as a new row, and the row a peer wrote is found even when it is invisible to the local transactions. The tests: the peer's row does not replace the reader's row, does not take the reader's number, does not take back a key the reader deleted, and the local commit does not take the peer's row **And the same rule reaches the delete.** A **restart** replays this node’s own log, and the relay put the peer’s entries into that log with the peer’s own row numbers: the peer’s **insert** was addressed by its key after the round 3 fix, and the peer’s **delete** was not, so a restart replayed a peer’s delete at the writer’s number, took out whatever the reader held at that number — very often a row the reader wrote — and lost the peer’s delete. A remote delete is addressed by its key now, it takes the reader’s own row, and it may not remove a row the reader wrote The recovery of a peer's delete takes the store's **apply lock**, so the find and the install are one step there too, and a peer's delete whose payload carries **no column names** names **no row**: a payload that cannot be mapped is not applied to whatever the reader holds at some other row                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| R23 — the opening of a run is a cut the writer attested                          | **landed.** The reader opened its run at the first key it applied, and a writer whose log was truncated left the reader holding one entry while telling the peer it held the writer's whole state at that key — and it did not ask for the keys below, which the writer may have retired and cannot serve. The **writer publishes the point its run starts at**, the **served range carries it**, and the **reader opens its run there**. An opening the reader merely received is not attested: the keys below it are **named as missing**, because the reader cannot tell "the writer's log does not go back that far" from "I have not received it yet", and the reader does **not** report that it holds the writer's state there. An opening the writer attested — a snapshot's cut, or the published start — is the reader's floor: the keys below it are the writer's retired history, and the reader does not ask for them. The contiguity of the hold is scoped to the run: a hole **below** the opening is not a hole of the run, and the reader's claim is about the run it holds. The **tests**: an opening the reader assumed names the keys below it and does not claim the writer's state (TV-0978-24), and the writer's published start attests the opening, retires the keys below it, and lets the reader claim the state (TV-0978-25). This also **restates** §The base of the run, which said the base may be the first entry the reader applied: that is the opening the reader assumed, and the requirement governs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R24 — the writer's epoch is bound to the peer that established it                | **owed.** The applied window is keyed by the epoch alone, so a peer that learned the epoch could send entries that install as the first writer's facts. The transport binds the epoch to the peer that established it today, and the substrate does not, so the binding belongs in the contract and in the substrate's own window **The resource half of it is landed.** The writer's epoch arrives from the peer and the reader's bookkeeping is per epoch, so a peer that named a new epoch on every entry made the reader hold a row of state for every epoch it never saw. The reader tracks a bounded number of writers now, and an entry for another one is refused and reported with its own cause. **The binding of the epoch to the peer that established it is still owed**, and that is the half that cannot be fixed in the substrate**The binding of the epoch to the peer that established it is still owed**, and that is the half that cannot be fixed in the substrate The bound **refuses** rather than forgets, and the refusal is reported: an eviction was tried and withdrawn, because a reader that forgets a writer's bookkeeping forgets what it was missing and then claims to hold the writer's state from the next key it sees — the writes below the forgotten run are never asked for again, and the snapshot's cut goes with it. The lockout the refusal implies is the price of an honest claim                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R25 — the replicated apply verifies the check before it touches the state        | **landed, both halves as of v1.0.3.** The adapter that holds the transport's session key verifies the keyed check before it hands the entry to the substrate, and refuses an entry whose check does not hold. And now the **substrate verifies it itself**: the engine holds the key and verifies the check before the entry touches the state, so a caller that reaches the substrate's own entry point directly cannot apply an unauthenticated entry. A substrate that holds no key cannot verify, and refuses the entry rather than applying it unverified — an unauthenticated entry is an entry whose flags and whose ordering key are the sender's to choose                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| R26 — the equivocation record is kept as long as it may be needed                | **owed.** The record of an applied position's identity is a window of sixty-four positions, in memory: a position older than the window can be contradicted without notice, and a restart forgets every position. The record has to be persisted and kept as long as the reader may be sent that position                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R27 — an entry the reader can never apply does not hold the run open             | **owed.** A replicated delete for a key the reader never received is refused, and the refusal is permanent: the writer's deletion is unreachable at the reader and the reader's watermark never advances past it. The refusal needs its own cause, and the inapplicability has to be recorded so that the run is not held open by it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| R28 — a length that arrives from a peer is bounded before the reader allocates   | **landed.** The row's length in a snapshot is the **sender's**, and the reader allocated what the sender said before it had read a byte: a peer that wrote four gigabytes into one row's length made the reader reserve four gigabytes. The compressed row's size prefix had the same problem the entry's prefix had. The length is bounded now, by the cap the serving side writes and by what the bytes that are actually present could expand to, and the bound is enforced **before** the allocation. And a row that cannot be read is **reported** rather than skipped: a snapshot installed without a row claims the writer's state at the cut and does not hold it, so the reader refuses the snapshot instead. The tests: a row whose length is over the cap is refused, and a reader does not install a snapshot it cannot read whole The snapshot's **schema length** and its **index size** are the sender's as well, and the reader allocated what the sender said: the row's length and the compressed prefix were bounded, and the file's own two other lengths were not. Both are bounded before the allocation now, and the whole-table read reports a row it cannot read rather than skipping it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

**The relay's serving half has landed, and it was the last requirement.** A
node that holds another writer's entries serves them under that writer's epoch,
in that writer's number space, and a range that spans two writers has no
single epoch — so the range is read **by writer**, and a served range always
names the one writer it belongs to. The request names the writer it asks for,
the peer says which writers it holds, and the session keeps the statement per
peer. That is R14's relay limb, and with it every one of the **twenty-two requirements
the review had found in the substrate** has landed.

**The five the devil's advocate added: one has landed, and the ledger says so.** R23
is **landed** — the writer publishes where its run starts, the served range carries
it, and the reader opens its run there, and an opening the reader merely received
names the keys below it and does not claim the writer's state. R24, R26 and R27 are
**owed** — they need a protocol the substrate does not have yet (an epoch bound to
the peer that established it, a persisted record of the applied positions, and a
distinguishable cause for an entry that can never be applied) — and R25 is **landed
in full as of v1.0.3**: the adapter that holds the transport's session key verifies
the entry's keyed check, and so does the substrate's own entry point. **That is why
RFC-0977's Rule S9 stays blocking**, and why the ledger says so: a requirement that
is written down and not met is a gap, and the ledger is where the gap is visible.
**The contract is Accepted** — it is the requirement that is stable — and the gap is
the substrate's, not the contract's.

**R17 is landed, and it took all three of its halves.** The writer-LSN accessor
asks the substrate what writer LSN the reader holds, and the substrate already
knows: it tracks the writer's keys per writer epoch and reports the last
contiguous one. The fork answers it, and the answer is on the trait. The
**reader-state read** needed the lookup **by key**, which the substrate could
not do when this was written (R1, R2); both have since landed, and the read is
written. As of v1.0.1 the **trait** carries it as well: `reader_row` takes a table
and a key's values and answers with the row the reader holds under them — its
values, its origin, and the writer's key of the write that produced it — so the
tree's own vectors can assert what the reader holds and not only where its cut
is. The third half is the **binding of the statement to the authenticated
session** that established it, and that is the engine's to hold, because the
engine is what knows which session established which peer's stream — and now the
statement is built from the substrate's claim, for the writer the peer's session
is bound to, and it reaches the peer in the ack.

**The statement is per peer, and it says which writer.** The substrate's accessor
is per writer epoch; the engine holds the peer-to-writer binding, and the epoch
travels with the entries so the engine can make the binding without parsing
them.

**The accessor's second claim was stated backwards in v0.17, and the substrate's
own model is what showed it.** v0.17 said "a reader with a hole **below** the
cut holds a cut but not the state". The substrate's model is the other way
round: the watermark is the last **contiguous** writer LSN applied, so a hole
always sits **above** the cut — the cut is what the reader holds, and the hole
is what it has not got. A reader that applied an entry past the hole holds a
**torn** state: the cut below the hole, plus a fragment above it, and not the
writer's state. The wording is corrected in v0.18, and RFC-0862 v1.8.1 records
the correction on the trait's side. The meaning of the flag did not change — it
still says "not merely a cut" — but an implementation that took v0.17's sentence
literally would have built the check the wrong way round.

The serving side's half of R10 landed with the substrate's fourth slice, and the
trait carries it: `read_wal_range_with_gaps` returns the entries **and** the holes,
and RFC-0862 v1.5.0 records the trait's change.

**R12 landed, and the row's origin turned out to be the whole of it.** The requirement
is that a replicated delete, truncate and drop may not remove a row the reader wrote.
The reader cannot answer that question from the ordering key, and the reason is worth
writing down: the key says where a write sits in a writer's order, and it says nothing
about **whose** write it was. After a restart the reader's own rows and the rows a peer
sent both carry the reader's local LSN — the recovery path stamps the local key onto
every version it recovers — so the two are indistinguishable by their key, and a reader
that tried to answer from the key would answer "the reader wrote it" about the peer's
rows and refuse every delete a peer sends.

So the row carries its **origin** as well as its key. The origin is stamped by the node
that **installs** the version, not by the node that wrote the entry: a row that arrives
from a peer is the reader's to hold, but it is not the reader's own. Two places carry
it. The row version carries it, in a fourth row-version format, and a version written
before the origin existed is attributed to the reader — the reader is the writer that
cannot be ruled out, and a row the reader may have written is a row the reader
protects. And the reader's own log marks a relayed entry **remote** in the log's
header, so a restart rebuilds the same origins; the mark is in the header and not in
the payload because the payload is the bytes a peer signed, and re-writing them would
break the integrity check that covers them.

The three destructive operations now refuse what they must not take, and the refusal is
**reported** rather than logged: the substrate already had the error for it and nothing
raised it. A replicated delete of a row the reader wrote is refused. A replicated
truncate and a replicated drop name no row at all — they take the table — so they are
refused when the table holds a row the reader wrote. One consequence is worth naming: a
peer's delete installs a **tombstone**, and the tombstone used to carry no key and no
origin, so it looked exactly like a row the reader had written. The tombstone now
carries the peer's key and the peer's origin, and the delete installs under the same
ordering rule as an insert.

The **append-only** table kind is the schema's, and that is the point of it: "a
revocation is never cleared" is then a property of the data and not of a write path.
The kind travels with the schema, so a reader learns it from the replicated DDL, and the
DDL clause that declares it is `APPEND ONLY`. A table declared append-only refuses the
three destructive operations whatever the peer asks for and whatever the rows are — the
refusal is about the table, not about whose rows they are. The local path is untouched:
a table wrongly declared append-only can still be cleaned up by the node that owns it,
which is the residual risk this contract already named.

**R8 lands, and the rule the contract states was stricter in one place and looser in
another.** The contract says "the schema matches" means the same key columns, the same
column names and the same types, **in any order**, and that any other difference is a
**drift**: reported, and leaving the reader's schema alone. The fork had a rule for the
create-table path, and it was not the contract's rule in either direction. It compared
the key columns **in order**: a table whose key is (a, b) did not match a table whose
key is (b, a), and the order of a composite key is not part of the key — two tables
with the same key columns in a different order have the same key. And it compared the
**data type** alone: two decimal columns with different scales matched, and two vector
columns with different dimensions matched. A type's parameters are part of the type,
and a schema that differs in one does not match.

The **alter** path was the bigger gap, and it is the gap the defect list names: an
`ALTER TABLE` the reader could not apply was printed to stderr, and the apply carried
on. The peer was told the change had been applied when it had not. The reader's schema
and the writer's schema had drifted, and from the outside the reader looked exactly
like one that had not drifted — which is the whole failure the requirement exists to
prevent. The change is now **parsed before it is applied** and checked against the
reader's own schema. A change whose result the reader's schema already holds is a
no-op; a change whose result the reader's schema cannot hold is a **drift**, and it is
reported and the reader's schema is left exactly as it was. The check asks the version
store, which holds the schema that is the source of truth, rather than the engine's
cache of it — a check that decides against a stale copy is a check that can be wrong.

Two side findings came out of the parsing, and both were real. The alter payload
carries a **quant scale** byte, and the reader never read it: for a quant column every
byte after it was read one place off, so the column's nullable flag was read as its
scale. And the apply dropped the scale, so a quant column added through the alter path
came out without it. The scale is a parameter of the type, and R8 compares types, so
both are fixed: the byte is read, and the scale is carried onto the column.

**R6 is fully landed, and R1 closed its last clause.** The requirement has three
clauses and they do not stand or fall together. A conflict at one key is already
resolved by the **ordering rule** and never by a blind write: an entry whose key is
older than the installed one is a regression and is refused, an entry at the
installed version's own key is a replay when the content matches and a **conflict**
when it does not, and an entry from another writer is not orderable at all and is
reported. The indexes are updated through the **store's own path** rather than
written around it, and that clause is now pinned by a test.

Checking the index clause found that the path was already right. The index
implementations track the row's own entry and replace it when the row's values
change, so an install that goes through the store never leaves a row's old value in
the index. The test earned its place by **failing the obvious fix**: writing an
explicit removal of the old value into the install path changed nothing at all,
because the index had already done it, and the code was put back. A fix that changes
no behaviour is a fix that was not needed, and this contract has been wrong before
about what the substrate already does.

The clause that was not landed was the first one: the apply must not create two rows
under one key. It could not be, because the apply addressed the row by its
**physical row id**, so two entries that name the same key under different row ids
created two rows — the conflict rule could not see them as one key, because the apply
never looked at the key.

**R1 has now landed, and that clause closes with it.** The store keeps a **key
index**: the table's key columns, taken as their values, mapped to the row that holds
them. The replicated apply resolves the row through that index, so an insert or an
update whose key is already present lands on the row that key names, and a
replicated delete removes the row its key names. This is a change in how the apply
**finds** a row, not in how the reader **numbers** one: the reader's row ids stay
the reader's own, and a row that arrives from a peer is numbered locally as any row
is.

The index is maintained on **every** path that writes a row — the local single
write, the local batch, and the replicated install — because an index that is
correct on one path and stale on another is an index that answers the wrong
question half the time. A schema change changes what the key **is**, so the index
is rebuilt lazily on the next lookup rather than trusted across a change. A null in a
key column is treated as a value rather than as an absence: the fork's key columns
are NOT NULL, so the case does not arise in practice, and the code says so where it
decides it rather than leaving it to be discovered.

The tests earned their place by **failing without the fix**. With the key lookup
stubbed out, the reader held **two** rows under one key — one its own and one from
the peer — and the replicated delete removed the wrong one of the two. A test that
cannot fail without the change is worth nothing, and this one did fail.

**R2 lands, and the requirement it states is one the fork could not have met in
principle.** The apply must map the entry's column values by the column names or ids
the entry carries, and must not map them positionally against the receiver's own
catalog. The fork mapped them positionally, and not by choice: the entry carried no
names at all. A row version was a list of values, and nothing said which column each
value belonged to. The two catalogs need not agree, and they stop agreeing the moment
either side adds, drops or reorders a column — at which point a positional mapping
puts **every** value in the wrong column, in a way no later check would catch. The row
is wrong, and it is wrong in a way that looks like a row.

So the entry now carries the names. A fifth row-version format holds them, one per
value, in the entry's own order, and the writer's log writes it — so every entry the
writer produces carries them, and the relay copies the bytes without changing them.
The two paths treat a payload that carries no names differently, and the difference is
deliberate: the **replicated** apply refuses it, because mapping it would mean mapping
it positionally, and a refusal that says what is missing is better than a row that is
wrong; the **recovery** path accepts it, because it is the reader's own log and the
reader's own catalog, and a log written before the names existed is still a log the
reader must be able to replay.

The mapping has two rules, and both follow from the entry being the row's
**post-image**. A column the entry carries and the reader does not have is dropped:
the reader cannot store what it has no column for, and the schema difference was
reported when the DDL arrived. A column the reader has and the entry does not carry
holds null: the entry is the whole row, so a column it does not carry is a column it
has no value for. The mapping happens **before** the authority check and before the
watermark check, because both read the row's values against the reader's own catalog.

One thing falls out of this that the next requirement needs, and it is worth naming
rather than leaving to be discovered: a **delete** entry's payload is the row version
of the row it removes, so a delete now carries the row's key values. The apply can
find the row to delete without being told which physical row the writer deleted —
which is half of R1, and the half that was hardest.

One thing is still open, and it is named rather than rounded away. R17: the
watermark is not yet **advertised** to a peer. The writer-LSN accessor landed on
the trait and the substrate answers it, so the substrate can be asked; what is
missing is the **reader-state read** (blocked behind R1 and R2) and the **binding
of the statement to the authenticated session** that established it (the
cipherocto engine's limb).

The dependency note is **resolved** (2026-11-29). The substrate's `octo-sync`
dependency was pinned to an old commit of this repository, so the substrate could not
see this repository's newer error surface until this repository's `next` moved. It has
moved, the pin has followed, and the substrate's adapter maps onto the two wire codes
RFC-0862 §Error Handling names for exactly these refusals —
`E_SYNC_WAL_APPEND_FAIL` and `E_SYNC_SCHEMA_DRIFT` — and onto `E_SYNC_LSN_REGRESSION`
for a regression.

### Phase 6 — the cipherocto side

The substrate's compliance is **verified** from this side: the test vectors above, run
against a substrate that claims R1–R28, plus the new adapter API they need. That is
the cipherocto-side mission, and it is the one this tree owns.

## Key Files to Modify

The substrate's files are listed as the contract's subject; the cipherocto-side files
are listed as this tree's.

| File                                               | Change                                                                                                                                                                                                                                                                                                                                                               |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-storage-core/src/database.rs`         | a sync-aware open that returns the adapter beside the newtype                                                                                                                                                                                                                                                                                                        |
| `octo-sync/src/adapter.rs`                         | the trait's doc-comment table now lists all fourteen declared methods, and the trait carries the **batch apply** (`apply_wal_entries`) and the **integrity key** (`set_integrity_key`) — and the trait carries the **writer-LSN accessor** (`held_writer_state`) — the **reader-state read** is still owed, and without it no test vector can be asserted end to end |
| `crates/octo-ident-storage/src/holder_registry.rs` | the registry's own file, its insert-only storage                                                                                                                                                                                                                                                                                                                     |
| `crates/octo-cap-macaroon/src/holder_registry.rs`  | the trait's `revoke` and `lookup_active`                                                                                                                                                                                                                                                                                                                             |
| `crates/octo-wallet/src/capability/gc.rs`          | the GC sweep's revocation input moves to the event rows                                                                                                                                                                                                                                                                                                              |
| _the fork's_ `src/storage/mvcc/engine.rs`          | the replicated apply, the error surface, the DDL arms, the relay's ordering, the destructive-operation refusals, the **equivocation check**                                                                                                                                                                                                                          |
| _the fork's_ `src/storage/mvcc/version_store.rs`   | the keyed install, the **key index**, the column mapping by name, the ordering key, the row's origin, the **equivocation outcome**                                                                                                                                                                                                                                   |
| _the fork's_ `src/storage/mvcc/wal_manager.rs`     | the integrity check's coverage, the ordering key's preservation, the log's write ordering, the remote mark, the entry's **content identity**                                                                                                                                                                                                                         |
| _the fork's_ `src/core/schema.rs`                  | the append-only kind                                                                                                                                                                                                                                                                                                                                                 |
| _the fork's_ `src/storage/mvcc/persistence.rs`     | the row-version format, the origin it carries, and the **canonical payload** the identity is taken over                                                                                                                                                                                                                                                              |
| _the fork's_ `src/storage/mvcc/applied_keys.rs`    | the **window of applied entry identities** the equivocation check compares against                                                                                                                                                                                                                                                                                   |
| _the fork's_ `src/storage/mvcc/registry.rs`        | the separation of the peer's commit sequence from the local one                                                                                                                                                                                                                                                                                                      |
| _the fork's_ `src/sync_adapter.rs`                 | the trait impl's contract, the serving range's contiguity, the batch apply's boundary, the **equivocation's cause**, the **per-writer serving**                                                                                                                                                                                                                      |
| _the fork's_ `src/storage/mvcc/wal_manager.rs`     | the **read by writer**: the named writer's entries, in the named writer's number space, and the holes in that space                                                                                                                                                                                                                                                  |
| _the fork's_ `tests/l2_adapter_integration.rs`     | the state assertions the suite lacks, the inverted assertion at the missing table, the **equivocation and the replay**                                                                                                                                                                                                                                               |

## Future Work

- **F1 — where the ordering key lives.** On the row version, or in a parallel per-row
  structure, is the substrate's design decision, and this contract does not make it.
- **F2 — a table with no key.** R1 assumes a replicated table has a key. The
  substrate's answer for a keyless table is not stated here, and the registry's tables
  all have one.
- **F3 — multi-writer.** R3 assumes one writer per replicated table. Two writers make
  the ordering key a partial order; R19's writer epoch is what makes a rotation safe,
  and a genuine two-writer table is further out.
- **F4 — the dependency's shape.** The fork declares `octo-sync` as a git dependency,
  so a consumer carrying `octo-sync` as a path member resolves two packages unless it
  patches the git URL. This tree's workspace already does; the substrate's dependency
  must remain patchable, and the fork's own suite must run against a patched trait.
- **F5 — the vector log operations.** Their apply handlers are placeholders. They are
  out of scope here, and named so they are not forgotten.
- **F6 — the substrate's key for the integrity check.** R15 requires a keyed check and
  leaves the key's home to the substrate. The transport's session key is the obvious
  candidate, and the substrate's decision is recorded here so it is a decision rather
  than an accident.
- **F7 — the peer set's own bounds.** The number of peers, the size of a batch, and
  the retention of a replicated log are the substrate's and the transport's to bound.
  The contract states that they must be bounded; it does not set the bounds.
- **F8 — the fork's own RFC process.** The requirement is written down here. The fork's
  process has not adopted it, and until it does, Rule S9 holds the missions back.

## Rationale

The tree had two answers to one question, in two repositories, at two seams. The
review of the first draft of RFC-0977 established that the **row channel is
byte-agnostic**, so the row alone can carry both the state and the authority, and that
a second channel bought nothing but a second health check.

That answer left one question open: the substrate's apply path cannot make the
guarantee the model depends on. The model says a revocation is a row and that the row
arrives; it does not say the row arrives _correctly_. The apply path drops rows
silently, applies them in no order, and addresses them by physical slot. So the
model's guarantee is a promise about a substrate that does not keep it.

This RFC closes that gap by stating the contract the substrate must meet, in the
terms the substrate can implement: a keyed apply, an ordered apply, an idempotent
apply, a reporting apply, and a watermark that is the writer's ordering key. The
requirements are the substrate's to design against; this document says what they must
achieve and what a peer may then believe.

The first review round found that this document was itself part of the problem, and
the finding is worth stating plainly. **A contract is only as good as the requirements
it states, and twelve requirements were not enough.** A conforming implementation
could satisfy all twelve and still step its watermark over a dropped entry, could
still apply a forged row, and could still resolve an equivocation by arrival order —
because none of those behaviours were ruled out. The requirement set grew to twenty
because the review found twelve ways to satisfy the old set and lose a fact.

The second finding is the one that shaped this document most: **the amendment would
have emptied the contract.** RFC-0977's Rule S9 makes the missions wait for the
substrate, and v0.1's Amendment 1 would have replaced it with a pointer to a set of
requirements that were not themselves blocking. The tree would have kept a guard whose
guard was a document, and the document would have said the requirements were met. That
is why Amendment 1 replaces S1–S8 only, and why §Implementation Phases says the
cipherocto-side phases MUST NOT start until the substrate demonstrates R1–R28.

The third: **the fork's own test suite pins the defect.** A reader applying a
writer's rows to a reader that has no such table is asserted to succeed, so a
conforming implementation would fail the fork's suite. The suite is not a witness to
the contract; it is a witness to the behaviour, and the behaviour is the defect.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.4   | 2026-12-03 | **The opening of a run is a cut the writer attested, and R23 is landed.** The reader opened its run at the first key it applied, and nothing attested that key: a writer whose log was truncated left the reader holding one entry while it told the peer it held the writer's whole state at that key, and the reader did not ask for the keys below — which the writer may have retired and cannot serve. The **writer publishes the point its run starts at**, the **served range carries it**, and the **reader opens its run there**. An opening the reader merely received is **not** attested: the keys below it are named as missing, because the reader cannot tell "the writer's log does not go back that far" from "I have not received it yet", and the reader does **not** report that it holds the writer's state there. An opening the writer attested — a snapshot's cut, or the published start — is the reader's floor: the keys below it are the writer's retired history, and the reader does not ask for them. The contiguity of the hold is scoped to the run: a hole **below** the opening is not a hole of the run, and the reader's claim is about the run it holds. **TV-0978-24 is restated and TV-0978-25 is added**, and the disagreement is written down: the vector table said the keys below the opening are not reported missing, and R23 says the keys below an opening the reader merely received must be named as missing. **R23 governs**, §The base of the run is restated with it, and the disagreement is recorded in the tests themselves. **R24, R26 and R27 remain owed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.0.3   | 2026-12-03 | **The substrate verifies the check itself, so R25 is landed in both halves.** The adapter in front of the substrate verified the keyed check and refused an entry whose check did not hold, but a caller that reached the substrate's own entry point directly could still apply an unauthenticated entry — and an unauthenticated entry is an entry whose flags and whose ordering key are the sender's to choose. The engine now holds the key and verifies the check **before** the entry touches the state, on both entry points: the apply and the relay. A substrate that holds **no key** cannot verify, and refuses the entry rather than applying it unverified — the same rule the adapter already followed, now enforced where it matters. The fork's own tests had to change with it: they applied unsealed entries, which is exactly the thing the substrate now refuses.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.0.2   | 2026-12-03 | **The last two vectors are executed, and the substrate had a defect they were written to find.** The mission's twenty-four vectors are over a **text** key and a **real adapter**, and two of them needed work on both sides. **TV-12 (R13):** the substrate's snapshot install existed and the **trait** exposed no path to it, so the tree could not drive it and could not say whether the watermark after an installation is the snapshot's cut. The trait now carries `install_snapshot` — the segments as bytes, the cut they share, the writer they are the writer's — and the fork implements it over the segment's own schema, because the reader cannot ask the writer's machine for a path. **TV-20 (R14):** the ledger said the watermark was rebuilt from the reader's own log, and it was not. The reader relays a peer's entry into its own log, and the recovery replays the entries of **committed** transactions; a relayed entry carries the **peer's** transaction id, so with no commit marker for it the recovery treated the entry as in-doubt and skipped it. The reader therefore lost the peer's rows **and** its watermark on every restart, and asked the peer for the whole run again — the reader's statement about what it holds was true of nothing. The reader now commits what it relays, in its own log, and the watermark is rebuilt from there as the ledger said it was. **All twenty-four vectors are now executed, and none is blocked.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.0.1   | 2026-12-03 | **The trait exposes the reader-state read, and the vectors are executed.** The contract's twenty-four vectors are written over a **text** key and over a **real adapter**, and until now the adapter trait exposed no way to ask a reader what it holds: the writer-LSN accessor says where the reader's cut is, and nothing said which rows the reader holds under a key. So the vectors could not be written at all, and the tree was asserting a contract it could not falsify. The trait now carries `reader_row` — a table and a key's values, answered with the row the reader holds under them, its origin, and the writer's key of the write that produced it — and the read is **by key** on purpose: a read by row number would answer a different question, and over a table whose key is the row number the two questions coincide, which is the coincidence the vectors exist to break. The default implementation **refuses** rather than answering with an empty row, because an adapter that cannot answer must say so. The fork implements it over the key index the replicated apply itself uses, and the mission's vectors live in `crates/octo-storage-core/tests/replicated_apply_compliance.rs`: **twenty-two of the twenty-four are executed**, and two are **blocked** with the requirement named in them — TV-12 on **R13** (the trait exposes no path to the substrate's snapshot install) and TV-20 on **R14** (the watermark is kept in memory, so a restarted reader holds nothing of the writer). The vectors also recorded a disagreement: TV-17's wording says "neither is applied", and R20 says the reader keeps the first entry and refuses the second. R20 governs, and the disagreement is written down rather than papered over.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.0.0   | 2026-12-03 | **Promoted to Accepted.** Sixteen rounds of adversarial review ran against the landed substrate, and every CRITICAL and every HIGH a lens found is fixed in the fork with a regression test. The contract is stable and approved: the twenty-eight requirements are what a peer must be able to believe. **Acceptance is of the contract, not of the substrate's compliance with it.** Five requirements stay owed in §What has landed — R23 (an attested opening of a run), R24 (the binding of an epoch to the peer that established it), R25 (the verification of the entry's own check, partly landed), R26 (the retained record of an applied position) and R27 (the record of an entry that can never be applied) — and RFC-0977's Rule S9 stays blocking until they are met. The mission moves from `deferred` to `open`, because the RFC is no longer pending                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.52    | 2026-12-03 | **Round 18: the insert and the update refused a peer's write without naming it.** The round that closed the loop checked the question the whole programme kept circling: **what happens to an entry the reader refuses?** The **delete** named the position it refused, and the **insert** and the **update** did not — a peer's write that was refused was simply lost, with no record that it was ever sent, and the peer never asked for it again. Every path that refuses a peer's write names the position now; the paths that refuse an entry the reader **holds** — the regression below the watermark, the equivocation — name nothing, because the position is held and naming it would ask the peer for what the reader already has. One test. The section now says where the loop stands: every CRITICAL and every HIGH a lens found is fixed in the fork, with a regression test, and the five owed requirements are named with the reason each is owed. **The contract is Draft, and the review is complete**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.51    | 2026-12-03 | **Where the loop stands.** Fifteen rounds of adversarial review ran against the apply path, and every CRITICAL and every HIGH a lens found is **fixed in the fork**, each with a regression test that fails without the fix. The rounds did not converge on the first try, and the record says so: round 9 replaced a refusal with an eviction and round 10 withdrew it, because an eviction made the reader's claim false; round 13 made the recovery fail and round 14 restored its tolerance, because one unapplicable entry in a reader's own log made the database unopenable. A review that reports only its hits is a review that reports nothing. What the loop did **not** do is close the contract, and the ledger says why: R23 (an attested opening of a run), R24 (the binding of an epoch to the peer that established it), R25 (the verification of the entry's own check, partly landed), R26 (the retained record of an applied position) and R27 (the record of an entry that can never be applied) are owed. **The contract is Draft, and the review is complete** — a requirement that is written down and not met is a gap, and the gap is visible in the ledger rather than hidden in a promise. RFC-0977's Rule S9 stays blocking until the substrate can answer for the five                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.50    | 2026-12-03 | **Round 16: the run opened over positions the reader does not hold.** The verification pass over the round 15 fix found **one CRITICAL** still open. The round 15 fix made the run open at the lowest hole the reader knows about, and it named **that** hole — but not the positions **between** the hole and the key the reader applied, so when the hole was filled later the watermark walked over the positions in between, which were never applied: the reader claimed a state it did not have, the peer saw a watermark above those writes and never sent them again, and the writes were lost for good. The span is named now, and the naming is bounded like every other hole. One test. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.49    | 2026-12-03 | **Round 15: the run opened above a hole the reader knew about.** The verification pass over the round 14 fix found **one HIGH** still open, and it was the last shape of the same mistake. A position the reader refused and named is a position it does **not** hold, and the run's opening was the first key the reader applied — so the peer's first entry, refused and named, was below the run's opening and the watermark claimed a state the reader did not have. Worse, the named position could never be cleared: the run had opened above it, so the position could not arrive as the next of the run, and the reader advertised "missing" for a position it held, for good. The run opens at the **lowest hole the reader knows about** now, and the hole closes when the peer sends that position and the reader applies it. One test. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.48    | 2026-12-03 | **Round 14: the fix broke something bigger than the thing it fixed.** The verification pass over the round 13 fix found **one CRITICAL and four HIGH** still open. The **CRITICAL was the fix itself**: round 13 made the recovery of an unapplicable peer's delete an **error**, and the WAL replay propagates the error, so one such entry in the reader's own log made the **database unopenable** — and a reader that had already marked itself open returned without replaying anything at all, which is the worst shape of the failure. The recovery is **tolerant by design**, and the fix had broken that; it is a skip again, and the reader says the entry was not applied by **not recording it**, so the writer's key is not recorded as applied and the reader's watermark does not move over a position the reader did not apply. And three more, all the same mistake in a new place: a **named position** must be one the reader did not hold, or the watermark is held below a position the reader holds for good; the **naming of a refused position** is bounded like every other hole; and the **recovery skips that fall through** — the delete for a table the reader does not have, the truncate, the alter — are not recorded as applied. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.47    | 2026-12-03 | **Round 13: a refused entry is named, and a skipped one is not counted.** The verification pass over the round 12 fix asked the question the whole programme had been circling — **what happens to an entry the reader refuses?** — and found **two HIGH** still open. **A refusal that named nothing was a loss**: the delete had **seven** paths that refuse it and only two named the hole, so the other five — the append-only table, the authority that does not verify, the payload with no names, the payload that cannot be read, and the row the reader wrote — refused and named nothing, the peer never asked for that entry again, and **the row the writer deleted stayed alive for good**. Every path that refuses a peer's delete now **names the writer's position** as one of the entries to ask for again, and the naming is bounded like every other hole; **R27**, the record of an entry that can never be applied, is what will stop the peer from asking again for an entry that can never be applied. And **a skipped entry was counted as applied**: the recovery of a peer's delete the reader cannot apply logged it and moved on, and then the writer's key was recorded as applied, so the reader's watermark moved over a position the reader did **not** apply and the reader claimed an unbroken hold of that writer; the recovery says so by failing now. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.46    | 2026-12-03 | **Round 12: the two paths that carry a peer's write still disagreed.** The verification pass over the round 11 fix read the insert and the delete side by side and found **three HIGH** still open. **One refusal path still said nothing**: the delete had two paths that refuse it — the one that finds the row and the one that does not — and only the first named the hole, so the second kept a base the reader had evidence was too high, told its peers it held the writer's state unbroken, and never asked for the keys below; every path that refuses a delete names the hole now, the way the insert does. **The snapshot's bound was checked too late**: the install checked the writer's bound after it had installed the tables and every row, so a refused install left rows behind for a writer the reader refused to track — the reader served those rows while telling the peer it held nothing of that writer, and every later entry for that writer was refused; the bound is checked **before** anything is installed now. And **the replay of a local log was exempt**: the bound was checked on the apply path and not on the recovery, so a peer that named a new epoch on every entry grew the reader's per-writer state across every restart; the replay checks the bound now, and a writer beyond it is not tracked, so the reader claims less than it holds. One test. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.45    | 2026-12-03 | **Round 11: the delete's refusal said nothing, and the snapshot's writer was unbounded.** The verification pass over the round 10 fix found **one CRITICAL and one HIGH** still open, and the CRITICAL was the one defect the whole programme had been carrying since round 3. The **insert** says it as loudly as it can when an entry arrives below the run the reader opened — the run opens lower, the hole is named, the watermark drops below it — and the **delete** said nothing: a peer's delete below the opening was refused and lost, and the reader kept claiming to hold the writer's state above a hole it had just found, so the writer's delete was lost for good. The delete names the hole now, the same way the insert does. And the **snapshot's writer** was unbounded: the bound on the writers a reader tracks was checked on the apply path, and the snapshot install created the reader's state for a writer without checking it, so a peer that named a new epoch on every snapshot grew the reader's per-writer state however many epochs it named and locked the reader out of legitimate writers at the same time; the install is refused rather than half-done now. Two tests. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.44    | 2026-12-03 | **Round 10: the eviction was worse than the defect it fixed.** The verification pass over the round 9 fix found **two HIGH** still open, and the round withdrew the fix rather than patch it. Round 9 had replaced the reader's refusal of a writer beyond its bound with an **eviction** — the reader forgets the least recently used writer's bookkeeping, so a writer that rotates its epoch is not locked out — and the round found the two things the eviction costs. **The reader's claim became false**: forgetting a writer's bookkeeping loses the record of what the reader was **missing**, so the next entry for that writer opened a fresh run and the reader told the peer it held the writer's state from that key on, while the writes below the forgotten run were never asked for again — a reader that forgets what it was missing lies about what it holds. And **the snapshot's cut was lost with it**, so an entry at or below the cut became a hard error instead of a replay, for good. The reader **refuses** a writer beyond its bound again, reports the refusal with its own cause, and creates **no state** for the writer it refuses. The lockout the refusal implies is the price of an honest claim, and the round says so rather than hiding it: a reader that has seen a thousand writers has seen a thousand peers' worth of epochs, and the answer is R24 — the epoch must be bound to the peer that established it, and then a peer establishes one. **R24** now says that a bound **must not** be met by forgetting a writer. Two tests. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.43    | 2026-12-03 | **Round 9: the reader's writer bound was wrong in three ways, and the review found all three.** The verification pass over the round 8 fix found **three HIGH** still open. The **per-writer state was created before the cap was checked** — the claim is what creates the reader's bookkeeping for a writer, and it ran first, so a peer that named a new epoch on every entry grew the reader's map of writers anyway; the writer is tracked **before** the claim now. The **cap counted the wrong thing**: it counted the writers the reader had **observed**, and a reader with a log enabled never observes them on that path, so the cap never engaged there; it counts the writers it **tracks** now, whichever path they arrived on. And the cap **locked writers out**: it refused a writer beyond the bound, so after a thousand writers the reader refused every writer that arrived next — and a writer that rotates its epoch when it restarts is exactly the writer that arrives next. The reader now **forgets** the least recently used writer's bookkeeping instead: it keeps its bound, no writer is locked out, and the peer that owned the forgotten writer asks for its entries again and the idempotent apply answers them. **R24** says so, and the refusal's own error is gone with the refusal. Two tests. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.42    | 2026-12-03 | **Round 8: the reader tracked a writer for every epoch a peer named.** The verification pass over the round 7 fixes took up the two caveats the round 7 sweep had recorded rather than dismissed, and found **one HIGH** still open. The writer's epoch arrives from the peer and the reader's bookkeeping is per epoch, so a peer that named a new epoch on every entry made the reader hold a row of state for every epoch it never saw — the reader's memory grew with the number of entries the peer sent and nothing bounded it. The reader tracks a **bounded** number of writers now, and an entry for another one is refused and reported with its own cause. That bound is the resource half of **R24**, whose wording says so: the epoch must be bound to the peer that established it — the part that is owed — and until it is, the reader must at least bound how many epochs it will hold. The jump path's naming of holes uses the same total budget as the rest, so the named holes of an epoch stay inside it. Two tests. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.41    | 2026-12-03 | **Round 7: the cut is a floor, and the sweep finds nothing else open.** The verification pass over the round 6 fix found **one HIGH** still open, and a final sweep of the whole apply path found no CRITICAL and no further HIGH. The **cut** — the watermark a reader advertises after it installs a snapshot — was a floor in one path and not in the other: the ordinary path said that a key below the cut is a replay, and the refusal path did not, so it opened the run below the cut, named a hole over keys the snapshot already carries, and dropped the watermark below the cut. The hole could never close, because every key below the cut is a replay, so the reader's watermark stayed frozen below the cut for good and it asked the peer for the same entries again and again. **The cut is a floor and it does not move** now. The sweep read the peer's insert, update, delete and DDL, the recovery replay, the watermark and the hole bookkeeping, the snapshot install and the relay against the five ways a peer can hurt a reader — losing a row the reader wrote, holding two rows under one key, claiming to hold the writer's state at a position it does not hold, allocating without bound, and writing outside the database's own directory — and none of the five is open. One caveat is recorded rather than dismissed: a peer can still drive the reader's watermark down to zero and keep it there, which is a denial of the reader's own progress and not a loss of its state, and the reader that is owed a snapshot's attested cut is exactly what R23 is about. One test. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.40    | 2026-12-03 | **Round 6: the hole too wide to name was not a hole at all.** The verification pass over the round 5 fixes found **one HIGH** still open. The reader refused a gap wider than four thousand keys, and the key was refused like any other key at or below the watermark: the run did **not** move lower, the watermark did **not** drop, and the hole was not recorded in any form — so the reader kept claiming an unbroken hold of the writer's state while the writes between the key and the run's opening were never asked for again. The gap is a hole whatever its width, and the range mechanism round 5 built for exactly this shape of hole is what a gap too wide to name needs: the run opens lower, the watermark drops, and the reader says the truth about what it holds. One test. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.39    | 2026-12-03 | **Round 5: two of round 4's four fixes were only partly fixed.** The verification pass over the round 4 fixes found **one CRITICAL and one HIGH** still open. The bound on the **naming of a hole** was on the width of one gap and not on the total: the reader refused a gap wider than four thousand keys and named the keys of a narrower one, but a peer that sent one key below the run's opening after another made the reader name a **fresh** set of keys every time — the reader's memory grew with the number of entries the peer sent, and the watermark was dragged down with it. The named holes of an epoch are bounded **in total** now, and what does not fit is recorded as a **range**. And the **snapshot's schema length and its index size** were the sender's, and the reader allocated what the sender said: the row's length and the compressed prefix had been bounded, and the file's own two other lengths had not. Both are bounded before the allocation now, and the whole-table read reports a row it cannot read rather than skipping it. Three tests. The contract is still Draft, and the reason has not changed: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.38    | 2026-12-03 | **Round 4's last two fixes, read once more.** The round 4 fix that made a restart replay a peer's **delete** by its key had two loose ends that the round's own reviewer found when the fix was read again. The **recovery** of a peer's delete did not take the store's **apply lock**, so a replicated apply arriving at the same time could interleave with the find and the install — the two steps that R6 says are one step. And a peer's delete whose payload carries **no column names** cannot be mapped, so the key cannot be read: a positional read against the reader's own catalog is a read of the wrong row, so such a delete names no row and is not applied to whatever the reader holds at some other row. Both are fixed in the fork. The contract's own wording is unchanged — R22 already says that a replicated write may not remove a row the reader wrote and may not install onto a number such a row holds — and the contract is still Draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.37    | 2026-12-02 | **Round 4: the fixes are read again, and three of them had a twin.** The round that read the round 3 fixes found **four open defects — three CRITICAL and one HIGH** — and three of them were the same thing in different clothes: **the peer's own numbering, the peer's own key, and the peer's own numbers**, taken at face value. A **restart replayed a peer's delete at the writer's row number** — the insert had been addressed by its key after round 3 and the delete had not — so the replay took out whatever the reader held at that number, very often a row the reader wrote, and the peer's delete was lost; a remote delete is addressed by its key now. A **peer's delete below the watermark was refused** where the same case for an insert yields to the ordering rule, so a delete the writer made after a snapshot's older key was lost and the reader held a row the writer had deleted for good; the delete yields now, and **R4** says so instead of leaving the conflict between R3 and R4 to the reader. A **jump named every key it skipped**, and the width of the jump is the peer's choice: a peer that chose a key of two to the sixty-fourth power made the reader name two to the sixty-fourth power keys; the naming of a hole is bounded now, a hole too wide to name is recorded as a **range**, and **R10** says so. And a **snapshot row's length was the sender's**, allocated before a byte had been read, with the compressed row's size prefix carrying the same problem the entry's prefix had in round 3; the length and the prefix are bounded now, and a row that cannot be read is **reported** rather than skipped, because a snapshot installed without a row claims the writer's state at the cut and does not hold it — **R28 is new** and is the requirement the round 3 fix had no home in. All four are fixed in the fork, each with a test. **The contract is still Draft**, for the reason it has been Draft since round 3: R23, R24, R26 and R27 are owed, and R25 is partly landed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.36    | 2026-12-02 | **The round that owed two lenses runs them, and the contract grows five requirements.** The **security-and-resources lens** found **one CRITICAL**, and it was the simplest thing in the round: the **size prefix** of a compressed entry is the sender's, and the decompressor reserved against it before a byte had been decompressed or checked — a prefix of four gigabytes would make the reader reserve four gigabytes for one entry, and a peer that holds the transport's session key can write one. The prefix is read and bounded now, by the cap the serving side writes and by what the bytes actually present could expand to. The lens also found that the **index's name** arrives from the peer and becomes a path component, and the name is held to the identifier rule now. The **devil's advocate** attacked the contract itself and made **eight attacks — five CRITICAL and three HIGH** — and two of them were **the contract's own gaps**: the requirements did not reach what the code did. A **restart replayed a peer's row over the reader's own**, because a recovered remote entry was addressed by the writer's row number; a remote entry is now addressed by its key, takes a reader-local number, and may not replace a row the reader wrote. The **watermark's refusal took away the ordering rule's answer**, so a write the writer made after one of a snapshot's rows' keys was refused and the reader held the older row for good; the refusal now yields to the ordering rule. **The run may open at any key the reader first sees**, so the reader could claim to hold the writer's whole state at a key it had one entry for — the opening of a run must be a cut the writer attested, and the substrate cannot know one, so **R23 is new and owed**. The **writer's epoch is not bound to the peer that established it**, so a second peer that learned the epoch could install as the first writer's facts — **R24 is new and owed**. The **replicated apply authenticates nothing by itself** — the keyed check is verified by the adapter that holds the session key, and the contract never said who must verify it — **R25 is new and partly landed**. The **equivocation record is a window of sixty-four positions in memory**, so a restart forgets every position — **R26 is new and owed**. An **entry the reader can never apply holds the run open forever** — **R27 is new and owed**. And the **content identity did not say whether the row's existence is part of it**, so R5's wording is fixed. **The requirements are now twenty-seven**, the ledger names the four that are owed and the one that is partly landed, and **the contract stays Draft**: a requirement that is written down and not met is a gap, and the ledger is where the gap is visible.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.35    | 2026-12-02 | **Round 3 of the adversarial review: the reader's own rows, the reader's own numbers, and the writer's own cut.** The round that owed the lenses round 2 did not finish ran the **concurrency** lens, because it is the lens that reads the code the way the network runs it — two things at once. It found **three CRITICAL and three HIGH**, and every one was about the **reader's own state**: a peer's insert could land on a row the reader wrote; two applies that arrived at the same time could each find the row missing and each create a row, leaving **two rows under one key**; the node advertised the **file's LSN** as its own writer's cut, which overshoots the writer's true position and leaves the peer resuming past the writer's last entry forever; the watermark could claim a completeness the reader did not have, because a key arriving **below** the run the reader opened said the run had started earlier; the equivocation check and the record of the writer's position were **two steps**, so two entries at one position that arrived together both passed; and a **local commit** could replace a row a peer wrote, losing the peer's fact without a word. All six are fixed in the fork, each with a regression test. **A verification pass over the fixes found two of the seven partial, and both were real**: the peer's insert was refused by the **number** a reader-written row held, and a deleted row held no key in the index — so a peer's write under a key the reader had deleted took the key back and undid the reader's own delete; and the writer's own position was recovered from the log, which a checkpoint **truncates**, so the position went with the entries that carried it and the writer re-used a position it had already used — which a peer reads as an equivocation. The tombstone keeps its **key** now, and the writer's position is written **beside** the log before the truncation takes the entries away. **The requirements grew with the findings**: R6 now says that finding the row, choosing its number and installing its version are **one step**; R10 says that a key below the run's opening moves the opening lower, names the hole and drops the watermark below it; R14 says that a node's cut for its own writer is its own position in its own number space and not the log's LSN; R20 says that the check and the record are one step and that a failed apply gives the position back; and **R22 is new**: a replicated write may not replace a row the reader wrote, may not install onto the number such a row holds, may not take back a key the reader deleted, and a local commit may not replace a row a peer wrote. **The data-loss lens read the apply path against the landed substrate and found three HIGH**: a row whose content was already installed kept its **old** key, so an entry between the old key and the new one passed the ordering rule and the reader held a row older than the writer's state it had already applied; a key **below** the run the reader opened was refused as a regression and the hole was never named, so the write was lost for good; and a **snapshot** was installed under the writer's own row ids, so the writer's rows landed on whatever the reader held at those numbers and a row the reader wrote was replaced by the peer's. All three are fixed in the fork, each with a test. **Two lenses still have not run against the landed substrate** — the security-and-resources lens and the devil's advocate — and the round names them rather than counting them. |
| 0.34    | 2026-12-02 | **Round 2 of the adversarial review, and the first round against the landed substrate.** The contract's requirements had all been implemented by then, so the question was no longer what the contract missed but whether the code that claims to meet it does. The wire lens found **four CRITICAL and three HIGH**, all in one place — the replicated apply's row addressing: a replicated delete fell back to the writer's row id, a replicated insert was installed at the writer's row id, an entry with no writer's key bypassed the ordering rule and overwrote whatever was installed, and the relay renumbered such an entry into its own writer space. Three HIGH followed: the delete path did not check the row's authority, an aborted transaction's slot was held but never served, and the writer's own number space carried holes because the writer's position was the file's LSN. All are fixed in the fork, each with a test. **One finding was rejected**, with the reason recorded: the entry's content identity omits the row id on purpose, because the row id is the reader's own numbering and provenance does not make two statements of the same fact look like two facts. **Three of the five lenses did not complete** — their budget ran out before they read the code — and the round names them rather than counting them. The contract is not promoted on one lens.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.33    | 2026-12-02 | **The phases are reconciled against what the proofs actually showed.** RFC-0977's three missions are landed, and the last of them ran the substrate over a **real adapter and a real registry file** rather than over a stand-in. §Implementation Phases now carries two tables: what the proofs demonstrated over the real path — R1, R2, R3, R4, R5, R8, R9, R10, R11, R12, R15 and R17 — and what they did **not** demonstrate, with the gap named each time: R13 (the snapshot installs into a live reader), R14's persistence and S10 (the peer tracks the writer's LSN per peer), R18 (the registry's rows do not carry the `authority` column, so this check does not reach them — RFC-0977 Amendment 5 says why and says what the trade-off is), and R6 and R20 (they need a malicious writer, and the fork's own tests cover them). **So the phases are no longer blocked on the substrate: they are blocked on two named gaps.** R18 also gains a note that says which rows it covers — a row that **carries** an authority — and that the registry's rows deliberately do not.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.32    | 2026-12-01 | **The node holds its own writer, and says so.** The claim a node makes about the writers it holds was missing the node's **own** writer, because the applied window tracks the writers a node **replicated** — and the node's own entries are not a replication of anything. So a node that had written fifty rows said that it held nothing at all, and a peer that asked it for entries was told that there was nothing to ask for. The node holds its own writer's entries by writing them: they are in its own log, and it is the writer. So the own writer is answered alongside the replicated ones, with the cut this node's own LSN says. **This is what makes the chain relay work end to end**: a reader asks a relay for a writer's entries by name, and the relay says which writers it holds — its own included — so the reader learns that the relay is a writer at all.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.31    | 2026-12-01 | **R14's relay limb lands: the serving side names the writer it serves.** The serving side is not always the writer. A node that holds another writer's entries has to serve them, and it has to serve them under **that** writer's epoch, in that writer's number space — because the local LSN space is the node's own, and a request for a writer's range cannot be answered by reading the local range. So the range is read **by writer**: the entries of the named writer, in the named writer's number space, and the holes in that space. The **request** names the writer it asks for, and a writer epoch of **zero** means "the writer you are": it is how a reader that does not know the writer's epoch yet asks for it, and the chunk that comes back names it. Zero is never a writer's epoch — it is reserved for "this entry carries no writer key" — so it is free to carry that meaning. A writer the serving side does not hold is served as an **empty range that names that writer**, so the peer is told which writer it is about and that there is nothing of it; an error would say less, and a range with no writer in it would leave the peer unable to tell an empty writer from a writer it never heard of. And the peer says **which writers it holds**, because a reader that does not know that a peer holds a writer would never ask it for that writer's entries; the statement is **per peer**, and it lives in that peer's session. With this, **every one of the twenty-one requirements has landed**. The landing ledger is reconciled at the same time: the rows whose limbs had landed without carrying the marker now carry it, and R10's two halves are labelled as the two halves they are.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.30    | 2026-12-01 | **R19 lands: an applied entry is bound to the session that established it.** The ordering key's epoch was the first half of R19, and it was in place before this document's phases: a writer rotation resets the number space, so an LSN alone does not say which writer produced it. The session binding is the second half, and it is a **chain**: the entry carries the writer's epoch, the epoch names the **peer that established that writer**, and that peer names the **authenticated session** it holds. A reader that holds a writer's state can therefore say which peer's session established it, and a refusal of one of that writer's entries is attributable to that peer rather than to whoever spoke last. The epoch travels with the entries, so the engine can make the binding without parsing them — the substrate is where the entry's format is known, and the transport does not parse. The peer that **first** delivers a writer's entries is the one that establishes it, and a peer that delivers the same writer's entries later does not take the binding over: the state the reader holds of that writer was established by the peer that first delivered it, and a reader that let a later peer take it over would be saying that a state it holds was established by whoever spoke last. The reader's statement of what it holds is made **in** that session and **for** that peer, and it names the writer's cut and says whether that cut is the writer's state or only a piece of it — so a writer can tell a reader with a hole from a reader that is caught up, and a reader that replicates two writers can say which cut belongs to which peer. **What is left is the relay's serving half**: a node that holds another writer's entries has to serve them under that writer's epoch, and a range that spans two writers has no single epoch and is refused. That is R14's relay limb.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.29    | 2026-12-01 | **R17 lands: the reader's statement names the writer's cut, and the statement is made per peer, in that peer's session.** The substrate's half of R17 was already in place — the trait carries the accessor and the fork answers it — and what was missing was the other half. The statement the reader made was its **local** LSN, and the reader could not say which **writer** it was talking about. A reader that replicates two writers holds two cuts, and a statement that named neither of them, or named the wrong one for the peer it was made to, would tell a peer "you are behind" when it is not, or "you are caught up" when it is not. So the writer's epoch travels with the entries — that was v0.28 — and **the statement reaches the peer**: the ack now carries the reader's own LSN _and_ the writer's cut, and says whether that cut is the writer's **state** or only a piece of it. The two claims are about two number spaces and they travel together, because a reader that reported only the cut would let a peer read it as completeness when a hole above the cut means the reader's state is torn. The session builds the statement from the substrate's own claim, for the writer the peer's session is bound to: the statement is **per peer**, and it is made for the peer whose session established it. The reader can now say, to each peer, which writer LSN it holds of that peer's writer, and whether it holds the writer's state there. **What is left is R19's second clause**: the applied entry bound to the authenticated session's peer identity.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.28    | 2026-12-01 | **The writer epoch travels with the entries, and the session binds the peer to the writer it serves.** R17's substrate half was already in place — the trait carries the accessor and the fork answers it — and what was missing was the other half: the statement the reader made was its **local** LSN, and the reader could not say which **writer** it was talking about. A reader that replicates two writers holds two cuts, and a statement that named neither of them, or named the wrong one for the peer it was made to, would tell a peer "you are behind" when it is not, or "you are caught up" when it is not. So the epoch travels with the entries. The chunk names the writer whose entries it carries, and the serving side names it from the entries themselves — the reading side does not parse the entries, because the substrate is where the entry's format is known, so this is the only way the reading side can name the number space it is holding. A range that spans **two** writers has no single epoch and is **refused** rather than served under one of the two: a range that says "writer E" and carries another writer's entries says something false about what it holds, and a reader that cannot name the writer cannot say which writer's cut it holds. The session binds the peer to the writer the chunk names, and the reader's statement is the substrate's own claim about that writer, read in that peer's session: the statement is **per peer**, and it is made for the peer whose session established it. The chunk's old shape is deleted in the same change — the tree is pre-production, so there is nothing to be compatible with. **What is left of R17 is the statement's delivery**: the reader states it and the statement is bound to the session, but the shape that carries it to the peer still says only the local LSN.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.27    | 2026-12-01 | **R20 lands: two entries at one writer position are an equivocation, and the equivocation is its own cause.** One writer has one entry at each position in its order, so two different entries for the same writer and the same ordering key are the writer contradicting itself about one place in its own log — and only one of them can be true. The reader **refuses** the second entry and keeps the first. It does not resolve the conflict by arrival order: a reader that let the later entry win would hold a state that depends on the order the network happened to deliver the two entries in, and two readers that received them in opposite orders would hold different states of the same writer. The detection had to be at the **entry's** level and not only at the row's, because the row-level rule cannot see two entries at one position that touch **different rows** — and the reader would then hold both. The reader therefore remembers the identity of the entries it applied, per writer epoch, in a bounded window. The identity is over the entry's **content** — the operation, the table and the payload — and **not** over its bytes, and that distinction is the substance of the limb: the bytes carry this node's numbering, this node's knowledge of where the entry came from, and the writer's clock reading, so comparing the bytes would call a faithful relay an equivocation and would call a replay one too. Comparing the content keeps **R5** intact — the same write applied twice is a replay and a no-op — while a different statement at the same position is caught. The cause is **distinguishable**, as R9 asks: an equivocation is the peer's misbehaviour and not a storage failure, so it does not resolve by retrying. It carries its own wire code (`E_SYNC_EQUIVOCATION`, `0x0C`) and its own slash code (`SyncEquivocation`, `0x0024`), and the slash names the position the peer contradicted itself about — the writer epoch in the high 16 bits and the ordering key in the low 16 bits. The row-level rule now says the same thing: the same writer, the same key and a different content is an **equivocation** and not a conflict between two writers, which is a different fault with a different repair. The tests: two contents at one key are an equivocation and the first is kept, an equivocation on another row is caught, a relayed copy is not an equivocation, the same entry applied twice is a replay, and the trait carries the cause to the peer as `E_SYNC_EQUIVOCATION`. The requirement count moves from four remaining to three.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.26    | 2026-11-30 | **R15 lands: the entry carries a keyed check that covers its header.** The entry's integrity check was a CRC, and a CRC is a corruption detector and not a forgery detector: a peer that wants to change an entry's flags or its ordering key computes a valid CRC over the changed bytes as easily as over the original ones. The check is now a **keyed** one — a BLAKE3 keyed hash over the entry's bytes — and it covers the **header** as well as the payload, because the header holds the flags that select the parse and the LSN that orders the entry. The serving side puts the check on every entry it hands out; the reading side verifies it before the entry is applied, in constant time. The check is **not stored in the log**: it is computed as the entry is served, so a change of key does not strand the entries the node wrote before it, and the log keeps the CRC it always had for its own corruption detection. The key is the transport's session key — this tree's mission `transport_key` — and the transport hands it to the substrate when the session is established, because the check is verified by whoever applies the entry. An adapter that holds **no key** refuses the entries it applies: a reader that cannot verify must refuse rather than accept, and an entry that arrives unverified is an entry whose flags and whose ordering key are the sender's to choose. The presence of the check is decided by the **length** and not by a flag: a flag that says "there is no check here" lives in the header, and a bit that can be flipped to skip the check is not a check. The transport stops parsing the entry's bytes altogether: the CRC it used to compute belonged to the substrate all along, and the substrate's own decode already checks the CRC over the header and the payload — so a corrupted entry is now **refused** rather than skipped, and the applied prefix ends exactly at the failure. The requirement count moves from five remaining to four.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.25    | 2026-11-30 | **R11 lands: a batch apply stops at the first failure, and the watermark sits at that boundary.** The apply path had no notion of a **batch**. The peer sends entries in a chunk, the chunk is applied one entry at a time, and a failure in the middle is a failure of the chunk — but nothing said where the chunk stopped. The peer that sent three entries and got an error back could not tell whether the reader holds none of them, the first, or the first two, and a reader whose state is a matter of interpretation is a reader whose interpretation can be wrong in the reader's favour. The requirement allows two shapes, and the substrate takes the second: the applied prefix ends **exactly** at the first failure, and the watermark sits **at** that boundary. The trait now carries `apply_wal_entries`: the entries go in the order they are given, the batch stops at the first failure, the entries after it are not applied, and the failure carries the count that was applied, the index of the entry that failed, and the failure itself. The watermark sits at the boundary and **not above it** — the entry that failed was not applied, so the reader does not hold it, and a watermark that claimed it would advertise a state the reader does not have and would never ask for that entry again. The method is **required** rather than defaulted: a substrate that cannot state its batch semantics says so by not implementing it, and not by implementing it in a way that leaves the boundary to the caller. The contract's own vector is the test: a batch whose third entry names a table the reader lacks — the first two are applied, the third is reported as a schema drift, the fourth is not applied, and the watermark sits at the second entry's writer key with the failed entry above the cut rather than in a hole. The requirement count moves from six remaining to five.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.24    | 2026-11-30 | **R1 lands: the apply addresses the row by its key.** The apply must address a row by its **key** — the table's key columns, as their values — and must not address it by a physical row id. The fork addressed it by the row id, and the row id is the **reader's** number for a row: a row that arrives from a peer is numbered locally, so the number the writer knew is not the number the reader holds. Two entries naming the same key therefore landed on two different rows, and the conflict rule could not see them as one key, because the apply never looked at the key — which is why R6's first clause could not land no matter how the ordering rule was written. The store now keeps a **key index**: the key columns, taken as their values, mapped to the row that holds them. The apply resolves the row through it, so an insert or an update whose key is already present lands on the row that key names, and a replicated delete removes the row its key names. R1 changes how the apply **finds** a row, not how the reader **numbers** one; the reader's row ids stay its own. The index is maintained on every path that writes a row — the local single write, the local batch, and the replicated install — and is rebuilt lazily after a schema change, because a changed schema changes what the key is. A null in a key column is treated as a value rather than as an absence: the fork's key columns are NOT NULL, the case does not arise in practice, and the code says so where it decides it. The tests earned their place by **failing without the fix**: with the key lookup stubbed out the reader held **two** rows under one key, and the replicated delete removed the wrong one. R6's last clause closes with this, and the requirement count moves from seven remaining to six.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.23    | 2026-11-30 | **R2 lands: the values are mapped by the names the entry carries.** The apply must map the entry's column values by the column names or ids the entry carries, and must not map them positionally against the receiver's own catalog. The fork mapped them positionally, and not by choice: the entry carried no names at all. A row version was a list of values, and nothing said which column each value belonged to. The two catalogs need not agree, and they stop agreeing the moment either side adds, drops or reorders a column — at which point a positional mapping puts **every** value in the wrong column, in a way no later check would catch. The row is wrong, and it is wrong in a way that looks like a row. The entry now carries the names: a fifth row-version format holds them, one per value, in the entry's own order, and the writer's log writes it, so every entry the writer produces carries them and the relay copies the bytes without changing them. A payload written before the names existed decodes with no names, and the two paths treat that differently on purpose — the **replicated** apply refuses it, because mapping it would mean mapping it positionally, and a refusal that says what is missing is better than a row that is wrong; the **recovery** path accepts it, because it is the reader's own log and the reader's own catalog. The mapping has two rules, and both follow from the entry being the row's **post-image**: a column the entry carries and the reader does not have is dropped, because the reader cannot store what it has no column for; a column the reader has and the entry does not carry holds null. The mapping happens **before** the authority check and before the watermark check, because both read the row's values against the reader's own catalog. One thing falls out of this that the next requirement needs: a **delete** entry's payload is the row version of the row it removes, so a delete now carries the row's key values, and the apply can find the row to delete without being told which physical row the writer deleted — half of R1, and the half that was hardest. The requirement count moves from eight remaining to seven.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.22    | 2026-11-30 | **R6 is two thirds landed, and the third is R1's work.** The requirement has three clauses and they do not stand or fall together. A conflict at one key is already resolved by the **ordering rule** and never by a blind write: an entry whose key is older than the installed one is a regression and is refused, an entry at the installed version's own key is a replay when the content matches and a **conflict** when it does not, and an entry from another writer is not orderable at all and is reported. The indexes are updated through the **store's own path** rather than written around it, and that clause is now pinned by a test. Checking the index clause found the path was already right — the index implementations track the row's own entry and replace it when the row's values change, so an install through the store never leaves a row's old value in the index — and the test earned its place by **failing the obvious fix**: an explicit removal written into the install path changed nothing at all, because the index had already done it, and the code was put back. A fix that changes no behaviour is a fix that was not needed. The clause that is **not** landed is the first one: the apply must not create two rows under one key, and the apply addresses the row by its **physical row id**, so two entries naming the same key under different row ids still create two rows — the conflict rule cannot see them as one key, because the apply never looks at the key. That is R1's work. The requirement count does not move: eight remain.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.21    | 2026-11-30 | **R8 lands: a difference of shape is a drift, and a drift is reported.** The contract says "the schema matches" means the same key columns, the same column names and the same types, **in any order**, and that any other difference is a drift — reported, and leaving the reader's schema alone. The fork had a rule for the create-table path, and it was not the contract's rule in either direction: it compared the key columns **in order**, so a table whose key is (a, b) did not match a table whose key is (b, a), and the order of a composite key is not part of the key; and it compared the **data type** alone, so two decimal columns with different scales matched, and two vector columns with different dimensions matched. A type's parameters are part of the type. The **alter** path was the bigger gap and the one the defect list names: an `ALTER TABLE` the reader could not apply was printed to stderr and the apply carried on, so the peer was told the change had been applied when it had not, and the drift was invisible from the outside — which is the failure the requirement exists to prevent. The change is now parsed before it is applied and checked against the reader's own schema: a change whose result the reader's schema already holds is a no-op, and a change whose result it cannot hold is reported as a drift with the reader's schema left exactly as it was. The check asks the version store, the schema that is the source of truth, rather than the engine's cache of it. Two side findings came out of the parsing and both were real: the alter payload's **quant scale** byte was never read, so for a quant column every byte after it was read one place off and the nullable flag was read as the scale; and the apply dropped the scale, so a quant column added through the alter path came out without it. The requirement count moves from nine remaining to eight.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.20    | 2026-11-30 | **R12 lands: the destructive operations may not take the reader's own rows, and an append-only table refuses all three.** The requirement could not be answered from what the substrate already knew, and the reason is the substance of this slice: the ordering key says where a write sits in a writer's order and says nothing about **whose** write it was. After a restart the reader's own rows and the rows a peer sent both carry the reader's local LSN, so the key cannot tell them apart, and a reader that answered from the key would refuse every delete a peer sends. The row therefore carries its **origin** — local or replicated — stamped by the node that **installs** the version, in a fourth row-version format; a version written before the origin existed is attributed to the reader, because the reader is the writer that cannot be ruled out. The reader's own log marks a relayed entry **remote** in the log's header, so a restart rebuilds the same origins, and the mark is in the header rather than the payload because the payload is the bytes a peer signed and re-writing them would break the integrity check that covers them. A replicated delete of a row the reader wrote is refused and reported; a replicated truncate and a replicated drop name no row, so they are refused when the table holds one. One consequence is named here because it was a trap: a peer's delete installs a **tombstone**, and the tombstone used to carry no key and no origin, so it looked exactly like a row the reader had written — the tombstone now carries the peer's key and the peer's origin, and the delete installs under the same ordering rule as an insert. The **append-only** table kind is the schema's, so that "a revocation is never cleared" is a property of the data and not of a write path: the kind travels with the schema, the DDL clause that declares it is `APPEND ONLY`, and a table declared append-only refuses the three destructive operations whatever the peer asks for. The local path is untouched, so a table wrongly declared append-only can still be cleaned up by the node that owns it — the residual risk this contract already named. The requirement count moves from ten remaining to nine.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.19    | 2026-11-30 | **The substrate implements the accessor, so R17's substrate half is done rather than merely declared.** The trait carried `held_writer_state` from v0.17, but nothing answered it. The fork now does: the reader's own tracking already had the answer — the writer's keys per writer epoch, and the last **contiguous** one — so the statement is read off that and mapped onto the trait's `WriterState`. `None` for a writer the reader has never seen, and the cut and the unbroken flag otherwise. The run is scoped to the epoch's **base**, the cut a snapshot installed or the first entry the reader applied, so the keys below the base are not missing: a reader that joined a writer's stream partway through does not hold them and must not ask for them. Two tests say it — one at the engine, one through the trait on the adapter — and both check the case that matters: a reader with a hole reports the cut **below** the hole and says its hold is not unbroken, so a peer cannot read the cut as completeness. The fork's `octo-sync` pin follows this repository's `next`, which is the only way the fork sees a new required trait method. R17's remaining limbs are unchanged: the **reader-state read** (blocked behind R1 and R2, because it is looked up by key) and the **binding of the statement to the authenticated session** (the cipherocto engine's).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.18    | 2026-11-30 | **The accessor's second claim is corrected, and the substrate's own model is what showed it.** v0.17 said "a reader with a hole **below** the cut holds a cut but not the state". The substrate's model is the other way round: the watermark is the last **contiguous** writer LSN applied, so a hole always sits **above** the cut — the cut is what the reader holds, and the hole is what it has not got. A reader that applied an entry past the hole holds a **torn** state: the cut below the hole, plus a fragment above it, and not the writer's state. An implementation that took v0.17's sentence literally would have built the check the wrong way round, so the wording is corrected here and in RFC-0862 v1.8.1. The meaning of the flag did not change — it still says "not merely a cut" — and no signature, wire format or method count changed. The rest of v0.17 stands: the accessor is keyed by the writer's epoch, `None` means the reader holds nothing of that writer at all, and the reader-state read and the session binding are still the open limbs of R17.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.17    | 2026-11-30 | **R17's substrate half lands: the reader can be asked which writer LSN it holds.** The trait gained `held_writer_state`: given a writer's epoch, the adapter reports the writer LSN the reader holds and, separately, whether it holds that writer's **state** at that cut. Two decisions came out of writing it. First, the two claims travel **together**: a reader with a hole below its cut holds a cut but not the state, and a reader that reported only the cut would let a peer read it as completeness. Second, the accessor is keyed by the **writer's epoch**, not by peer — a writer rotation resets the number space, so a cut from one rotation cannot be compared against a cut from another; the per-peer binding is the cipherocto engine's, because the engine is what knows which session established which peer's stream. `None` means the reader holds nothing of that writer at all, which is a different thing from holding a cut of it. The **reader-state read** — the other half of R17 — is blocked behind R1 and R2, because it is looked up by key and the substrate cannot look up by key yet. A side finding: RFC-0862's trait-surface block omitted `regenerate_snapshot`, so its method count read 9 while the trait declared 10; it is corrected in RFC-0862 v1.8.0.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.16    | 2026-11-29 | **R14's persistence limb lands, and the claim this document made about it was not true until the test existed.** The limb said the substrate "makes it possible" — a relayed entry is written to the reader's own log with its key intact — and that no test exercised it. Writing the test showed it did not, in fact: the reader's rows came back from the restart **without their writer's keys**, so the ordering rule had nothing to compare against, and a reader that restarted could let an older entry replace a newer version. The recovery path now carries the writer's key onto the version it recovers, and the watermark itself survives the restart. Two things had to be true for the test to be honest: the reader must be given the **relay** path (the peer path does not write the entry to the reader's log, so the watermark does not advance over an entry that is not durable), and the stream must carry the **commit marker** the two-phase recovery looks for (a transaction with no marker never committed, and the reader is right to skip it). Both were found by writing the test, not by reading the code. The open limbs are one: R17.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.15    | 2026-11-29 | **R4's refusal limb lands.** The substrate's replicated apply compared an entry's key against the **installed version's** key and not against the **watermark**, so an entry below the watermark whose row the reader did not hold was still applied — and the reader then held a state it had never had, while advertising a watermark that claimed it. The apply now compares against the watermark: an entry at or below it whose content the reader does not hold is **refused and reported**, and an entry whose content is already installed is a replay, and a replay is a no-op. The rule applies to a delete as well as to a write. The requirement count moves from eleven remaining to ten, and the open limbs from three to two.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.14    | 2026-11-29 | **The summary block is rebuilt.** The prose summary of what each version added had been damaged by an editing pass: several paragraphs had lost their opening, so three of them began mid-sentence, and two paragraphs had been written three times over. The **version history** was intact, and it was the record the summary was rebuilt from — v0.4 through v0.13, in the order they landed, each with the wording the history carries. The paragraph that named the remaining requirements had been left with three overlapping sentences; it now says once what it says, and the count it gives is the true one: eleven requirements remain, ten have landed. No requirement, algorithm, test vector or amendment changes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.13    | 2026-11-29 | **The authority refusal reaches the wire.** A forged row is not a storage failure and not a backpressure signal — it is a signature that does not hold, and the wire already has a code that says exactly that. `SyncError` gains `AuthorityInvalid { table, reason }` and maps onto `E_SYNC_AUTH_FAIL`, so the peer is told the row was forged instead of being told "slow down and retry" for a failure that will never resolve. **No new wire code was needed and no code value changed**: the cause was one the code already covered, and what was missing was the route to it. RFC-0862 moves to v1.7.0 for the same change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.12    | 2026-11-29 | **The authority check lands.** The substrate's replicated apply now finds the row's authority — by the column name the shared crate publishes — and hands the bytes to the shared tree, which checks both of R18's clauses: the signature over the signed bytes, and the carried content address against the derived one. The check runs **before** the install, because an installed row is a fact the peer holds and a check that comes after the install comes too late. The column may be empty only where the table says it may be, so a peer cannot drop the authority out of a row to get past the check. The bytes are pinned by a **fixture both trees check** (`tests/fixtures/revocation_tv_0957a2.hex`): the cipherocto tree asserts that these bytes are what a signed record encodes to, and the substrate asserts that its copy is the bytes the shared crate publishes, that a row carrying them is accepted, and that a tampered copy is refused. A change to the encoding breaks both trees at once. The substrate's dependency on the shared crate is **not optional**: the replicated apply is reachable without the `sync` feature, and a requirement that can be switched off is not a requirement. RFC-0957-A2 moves to A2.2 for the fixture.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.11    | 2026-11-29 | **The authority check's blocker is closed.** The revocation record's canonical encoding has **one home** — `crates/octo-protocol`, a leaf carrying neither the storage substrate nor the ZK library — and the substrate depends on it by git, the way it depends on everything else the two trees share. The holder registry's crate was ruled out (it depends on the storage substrate, so a substrate depending on it would close a cycle) and the capability crate was ruled out (it carries the ZK library, and a database has no business inheriting it to check a signature). The **content address function** is pinned at the same time — it was the last unnamed thing: BLAKE3-256 over a domain-separated prefix, in the shared crate. A record's signed bytes are its canonical encoding with **two** derived slots zeroed, the signature and the address, because a derived value cannot live inside its own preimage. R18's two clauses are both checkable and neither is vacuous: the signature covers the signed bytes, the carried address is covered by being derived from them, and a changed address is caught by the second clause. RFC-0957-A2 moves to A2.1 for the same change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.10    | 2026-11-29 | **The dependency moved, and the refusals reach the wire.** The fork's pin on this repository now points at this branch, so the substrate sees the trait's range read and the two refusal codes, and the substrate's adapter maps its refusals onto the wire codes that **name** them: a schema drift reaches `E_SYNC_SCHEMA_DRIFT`, a failed WAL append reaches `E_SYNC_WAL_APPEND_FAIL`, and an ordering regression reaches `E_SYNC_LSN_REGRESSION`. Until now every refusal was reported as `E_SYNC_RATE_LIMIT` — "slow down and retry" — for failures that do not resolve by retrying. The dependency note in §Implementation Phases is resolved rather than carried. RFC-0862 moves to v1.6.0 for the same change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.9     | 2026-11-29 | **The last requirement in the plan needs a rule that both trees can read.** R18 — the authority check — asks the substrate to verify a signature over the row's signed bytes and to check the content address against those bytes. Both need a rule the fork can see: the signed bytes are the record's canonical encoding with the signature slot zeroed (RFC-0957-A2 Rule R6, on the cipherocto side), and the content address function is not named at all. The fork has SHA-2 and BLAKE3 and no Ed25519, so a signature primitive is a dependency decision for the fork's own process. v0.9 says so, names what the shared rule has to be, and says what the substrate needs in order to check it. Guessing at the encoding is worse than waiting: a revocation whose address the fork computes differently is refused, and that failure looks exactly like a forgery.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.8     | 2026-11-29 | **The substrate's fifth slice landed: a snapshot installs into a live reader.** A reader could be given a snapshot file and hold it as a file — the rows never reached the reader's state, so the reader held neither the snapshot nor the writer's state at its cut, and it could not say which of the two it held. There is now a public install path: the rows go in exactly as the apply puts them in, so a segment and a log range cannot disagree about a row's identity; the reader's own table is not replaced by the segment's, and a schema that differs is a drift; and every table of one snapshot set shares **one cut**, which is what the reader advertises afterwards — never the writer's current LSN. A segment whose own cut is not the set's cut is refused, because a reader that holds two cuts does not hold the writer's state at any of them.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.7     | 2026-11-29 | **The substrate's fourth slice landed: the serving side names its holes.** The writer reads a range and reports the holes in it — an entry it cannot read is a named gap, and the tail the log does not reach is a gap too. The rule for what is served is the honest one: an entry of a transaction that **aborted** is not served, because the writer knows it will never commit, and an entry of a transaction with **no marker yet** **is** served, because the writer does not know that it will not commit, and dropping it would lose a fact that nobody can prove absent. The trait carries both: `read_wal_range_with_gaps` returns the entries **and** the holes, and RFC-0862 v1.5.0 records the trait's change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 0.6     | 2026-11-29 | **The substrate's third slice landed: the install is ordered, and idempotent by content.** The row version carries the ordering key of the write that produced it (R3), and the replicated apply installs under the ordering rule: an older key does not replace a newer version, the same key with the same content is a replay and a no-op (R5), and the same key with different content is reported as a conflict. The rule applies to a delete as well, and a delete for a table the reader lacks is reported rather than dropped. Writing the slice sharpened the algorithm: v0.5's step 8 checked the content before the key, so a late row that happened to agree was swallowed and a late row that disagreed was called a conflict rather than a regression. v0.6 checks the key first, and says that a key from another writer is not orderable at all.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.5     | 2026-11-29 | **The substrate's second slice landed, and it closed a gap in this contract.** The reader now tracks the writer's keys per writer epoch: the watermark it reports is the last **contiguous** key it applied, the holes are recorded beside it, and it advances only after the apply succeeded and the entry was written (R10). The entry carries the writer's epoch and the writer's LSN beside this node's own LSN, and a relayed entry keeps the key it was given (R14's relay limb). Writing that slice exposed a gap in v0.4: the contract said how the watermark advances but never said what the applied LSN **starts** at. v0.5 states the base of the run — the snapshot's cut, or the first entry the reader applied — and says that the keys below it are not missing, because a reader that joined a writer's stream partway through does not hold them and must not ask for them. It also states that the entry carries two ordering numbers in two different spaces, and that the watermark moves after the durability rather than before it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.4     | 2026-11-29 | **The substrate's first slice landed.** Four of the twenty-one requirements are now met by the fork's own code: the apply reports what it refused instead of dropping the entry and reporting success (R9), the crash-recovery path and the replicated apply are separate modes rather than one behaviour with a flag on it (R16), a replicated create-table no longer destroys the reader's own table (R7), and a peer's table name is refused unless it is an identifier under the fork's own naming rule (R21). The remaining seventeen are wire-format and state-shape changes, and they are Phases 2 to 5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 0.3     | 2026-11-29 | The security and resource lens of the first round did not deliver, and its scope was covered first-hand instead. That pass found the one defect that reaches outside the database: a peer-supplied table name is joined into a filesystem path with no validation anywhere in the fork, so a replicated `CreateIndex` reads an arbitrary path and a snapshot of a peer-created table creates directories outside the database's own. That is defect 39, R21, and TV-0978-23, and the requirement count goes from twenty to twenty-one.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.2     | 2026-11-29 | The first adversarial review round's findings: twenty requirements instead of twelve, thirty-nine defects instead of fourteen, the gap set and Rule L2, the serving algorithm, the authority and session-binding requirements, the corrected error surface, twenty-two test vectors written over a text key, and Amendment 1 re-cut to replace S1–S8 only so that S9 and S10 survive.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.1     | 2026-11-29 | Initial draft: the substrate's apply contract as twelve requirements, the fourteen defects that make them necessary, the apply and snapshot algorithms, the error surface, the test vectors, and the amendment to RFC-0977's §Substrate Requirements.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

## Related RFCs

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel and the trait
- RFC-0977 (Networking): The Propagation Model — the model this contract serves
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope
- RFC-0957-A1 (Economics): Holder Registry and Catalog Storage — the registry whose
  revocation this contract carries

## Related Use Cases

- [A replicated apply that cannot lose a fact](../../../docs/use-cases/replicated-apply-guarantees.md)
- [Stoolap Data Sync via CipherOcto Network](../../../docs/use-cases/stoolap-data-sync-via-cipherocto-network.md)

## Appendices

### A. The correspondence with RFC-0977

**Rules S9 and S10 are not replaced.** They stay where they are, and this table records
what each rule contributes and where it lands. The last column is the honest answer:
five of the ten rules do not map cleanly, and the table says so rather than rounding
them up.

| RFC-0977's rule                                   | This RFC's requirement       | Maps cleanly?                                                                                                                           |
| ------------------------------------------------- | ---------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| S1 — the apply is addressed by key                | R1, R2, R5, R6               | Yes                                                                                                                                     |
| S2 — the apply is LSN-guarded                     | R3, R4, R14                  | Yes                                                                                                                                     |
| S3 — the apply is idempotent by content           | R5                           | Yes — and R5 **defines** the word "content", which S3 left open                                                                         |
| S4 — the apply checks the key                     | R1, R6                       | Partly — R6's second clause carries S4's "MUST NOT blind-write the indexes"; R6 does not restate it                                     |
| S5 — the DDL is non-destructive                   | R7, R8                       | Yes — and R8 defines what a schema match is                                                                                             |
| S6 — a missing table is an error                  | R9                           | Partly — S6 named a specific error code, and the substrate has no such variant to produce                                               |
| S7 — a snapshot install exists, with a common cut | R13                          | Yes — R13 carries S7's third limb, that the watermark advertised with a snapshot is the snapshot's cut and not the writer's current LSN |
| S8 — destructive operations are refused           | R12                          | Yes — R12 is stricter, refusing outright rather than allowing an administrative path                                                    |
| S9 — the requirements are blocking                | —                            | **Not replaced.** It stays in RFC-0977, and §Implementation Phases carries its blocking semantics forward                               |
| S10 — the peer tracks the writer's LSN            | R14, R17                     | **Not replaced.** It stays in RFC-0977; R14 and R17 state the substrate-side limbs of it, and the cipherocto-side limbs stay with S10   |
| —                                                 | R10, R11, R15, R18, R19, R20 | The six requirements RFC-0977 did not name, plus R2, R5, R6, R7, R8, R9, R13, R14, R17                                                  |

**The rules that do not map cleanly are S4, S6, S7, S9 and S10** — and S9 and S10 do
not map at all, because they are not replaced. S7's third limb and S6's error code are
carried, but the substrate has no error variant for the latter, and the contract says
so rather than pretending the code exists.

### B. The defects, by the requirement that closes them

| Defect                                                       | Closed by          |
| ------------------------------------------------------------ | ------------------ |
| 1, 2 — a failure is swallowed                                | R9, R16            |
| 3 — the row lands at the writer's row id                     | R1                 |
| 4, 5 — the peer's columns are mapped by position             | R2, R6             |
| 6 — an older version overwrites a newer                      | R3                 |
| 7 — a relayed row is visible before its commit               | R16, R3            |
| 8, 10, 11 — the DDL destroys the reader's rows               | R7, R12            |
| 9 — the reader's store is replaced outright                  | R7                 |
| 12 — no schema-drift detection                               | R8, R9             |
| 13 — the vector operations are no-ops                        | — (Future Work F5) |
| 14 — the apply is not atomic                                 | R11                |
| 15 — a row's origin is not recorded                          | R12                |
| 16, 17 — the peer's ordering key is discarded                | R14, R19           |
| 18 — the relay is not idempotent                             | R4, R5             |
| 19 — a re-append failure is non-fatal                        | R9, R11            |
| 20 — memory is reached before the log                        | R11                |
| 21 — a relayed entry is never fsynced                        | R11                |
| 22 — the relay's promise is broken                           | R11, R14           |
| 23 — the log is written in reverse order                     | R3                 |
| 24, 25 — the chain link is assigned before the bytes         | R3, R14            |
| 26, 27 — the integrity check misses the header               | R15                |
| 28, 29 — the lengths are truncated                           | R15, R2            |
| 30, 31, 34 — a hole is stepped over                          | R10, Rule L2       |
| 32 — the range is served by the recovery path                | R16                |
| 33 — the documented idempotence check does not exist         | R5                 |
| 35 — a log file that cannot be opened is skipped             | R10                |
| 36 — the peer's commit sequence is merged into the local one | R14                |
| 37 — the peer's transaction id shares the namespace          | R19                |
| 38 — the table id is 32 bits wide                            | R17                |
| 39 — a peer's table name becomes a filesystem path           | R21                |

**Defects with no requirement behind them.** Two of the thirty-nine are not closed by
any requirement in this document, and the table says which: **defect 13**, the vector
operations that are placeholders, is Future Work F5. **Defect 30's** own consequence —
a peer that is handed a short range with a hole in it and no error — is closed by R10
and Rule L2, but the **serving** algorithm's obligation to report the hole is stated in
§Algorithms rather than in a requirement, because it is an obligation on the range
rather than on a single entry.

## Amendments

Stated once, here.

### Amendment 1 — RFC-0977 (Networking): The Propagation Model

| amended section                           | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| §Substrate Requirements, Rules S1–S8      | _Rules S1–S8 are **replaced** by a pointer: "The substrate's apply path MUST meet RFC-0978's requirements R1–R21, which state this contract in full: the keyed apply and the column mapping (R1, R2), the ordered apply and the epoch (R3, R4, R19), the idempotent apply (R5), the conflict rule (R6), the non-destructive DDL and the definition of a schema match (R7, R8), the reporting apply (R9), the contiguity of the watermark (R10), the atomicity of an apply (R11), the destructive-operation refusals (R12), the snapshot install and its cut (R13), the writer's ordering key as the watermark (R14), the integrity check's coverage (R15), the separation from crash recovery (R16), the reader's statement of what it holds (R17), the relayed row's authority (R18), the detection of equivocation (R20), and the name that never becomes a path (R21)."_ |
| §Substrate Requirements, Rules S9 and S10 | **Not amended.** Rules S9 and S10 remain in force as written.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

**Why S9 and S10 are carved out.** The first review round's sharpest finding was that
v0.1's amendment would have replaced all ten rules with a pointer, and a pointer to a
set of requirements that are not themselves blocking is not a blocking prerequisite.
Rule S9 is the tree's only guard on the substrate, and Rule S10 carries the per-peer
and persistence limbs that a substrate-side requirement cannot state — the adapter has
one global LSN counter and no peer dimension, so no requirement placed on the
substrate can discharge it. Replacing either with a pointer would have dropped the
guarantee without saying so.

**What the amendment does not do.** It does not restate S9's blocking semantics inside
a requirement here, because a requirement on the substrate cannot make the
cipherocto-side missions wait; only RFC-0977's own rule can do that, and it still
stands. §Implementation Phases carries the same sentence on this side, so the
blocking is stated in both documents rather than in one and implied in the other.
