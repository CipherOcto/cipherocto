---
name: 0977c-the-staleness-gate
description: "A peer that has fallen behind the writer answers a lookup with what it holds, and what it holds may be older than the revocation. The reader tracks the writer's LSN and the writer advertises its watermark — but the two are not yet in the same number space, so the comparison the gate needs cannot be made until that is fixed. Until it can, the answer is served as authoritative and a revoked capability is served as active."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-04T00:00:00.000Z
  v: "2.0"
  depends_on:
    - RFC-0977
---

# Mission: the staleness gate

> **Open — RFC-0977 is Accepted, and the substrate's condition is met.**
>
> RFC-0977's Rule S9 held the phases back until the substrate met Rules S1–S8. It
> does now: RFC-0978 is at v1.1.1 with every one of its twenty-eight requirements
> landed, proved by mission `0978` — archived as completed — whose thirty-one vectors
> are executed over a text-keyed table and a real adapter, none blocked. What is left
> is the two items that were never substrate requirements: the **cipherocto-side** limb
> of Rule S10 and Rule F7's gate itself. This mission carries both.

## Status

Open (2026-12-04) — Rule S10's cipherocto-side limb and Rule F7's staleness gate are
the remaining work in RFC-0977's Phase 4, and they are the two halves of one thing: a
peer that knows it is behind, and a peer that says so instead of answering.

**The two decisions are taken, and then revised (2026-12-04).** The analysis is at
v2 after **two independent reviewers returned FAIL on its first version**. The
analysis and both review artifacts are local scratchpads under `docs/reviews/`,
which this repository does not commit: `2026-12-04-the-staleness-gate-fault-tolerance.md`,
`2026-12-04-staleness-gate-adversarial-review.md` and
`2026-12-04-staleness-gate-second-pass.md`.

- **The verdict reaches `lookup_active` by changing its return type.** Rule F7
  names `lookup_active`, and its signature has no channel to carry a mark; an
  additive method that no caller calls is not compliance. The change is tree-only
  — the pinned fork does not implement `HolderRegistry`.
- **Nothing refuses in the first cut.** The refusal trigger v1 chose — a torn
  hold — is wrong: `holds_state` is `is_contiguous && opening_is_attested`, and
  nothing in the tree ever calls `note_writer_start`, so an ordinary caught-up
  reader has `holds_state == false` forever. Refusing on it would be a permanent
  self-inflicted outage.
- **The store persists the value, the owner and the retired epochs**, not a
  marker alone. Rule S10 says the peer MUST persist the writer's LSN across
  restarts, and a mission cannot narrow an Accepted MUST.
  **The retired epochs are a set and not a floor (corrected 2026-12-04).** A
  writer epoch is a **random number**, not a counter: the substrate draws a fresh
  random `u64` per writer and never hands out zero. So epochs from two writers are
  unrelated, and "every epoch at or below the highest retired one" is not a rule
  that can be applied — it would retire another writer's live epoch because a
  first writer happened to draw a larger number. The set is also what makes
  retirement survive a restart; a scalar floor would not have.
- **Only admissible advertisements are recorded** — ones in the named writer's
  number space. See the blocking dependencies below; today the summary's
  watermark is the node's own counter and a relay's `to_lsn` is its own cut.

**The decision on the blocking dependencies: the narrowed first cut (2026-12-04).**
C2 and C3 touch the fork and the wire, and C1 amends an Accepted RFC. This mission
does **not** wait for them and does **not** claim what it cannot do. It lands the
part that is sound on its own:

- `lookup_active` returns a **verdict-carrying answer** — a tree-only clean break,
  since the pinned fork does not implement `HolderRegistry`;
- the gate is wired as an **injected freshness source**, with the verdict type in
  `octo-protocol`, so the registry stays ignorant of sync;
- the verdicts are `Authoritative`, `Stale`, `Torn`, `Unknown` and `NeverSeen`,
  with `NeverSeen` and `Unknown` distinct and `Unknown` never authoritative;
- **nothing refuses**, and the comparison is epoch-scoped in the substrate's epoch
  space, taking the worst verdict when several epochs contribute rows;
- the **advertisement comparison is deferred**, not faked. Until C2 lands, no
  advertisement is admissible, so the gate never claims a node is level on a number
  it cannot compare.

**What this first cut does not do, stated plainly:** it does **not** satisfy Rule F7
on its own. C3 has since landed — contiguity is observable — but without C2 there is
no advertisement to compare against. It lands the mechanism and the **seam**; the rule
is met when C2 lands, and the criteria that depend on it stay marked blocked.

**The gate is composed and proved end to end (2026-12-04), over a real adapter and a
real registry file.** `octo_sync::freshness::for_session` is the whole wiring in one
call, and the `Gate` fixture in `crates/octo-ident-storage/tests/revocation_proofs.rs`
proves the three claims that matter over a real adapter and a real registry file:
a node behind the writer's own tip answers `Stale` and its safe read yields nothing;
a node level with it answers `Authoritative`; and a relay's chunk cannot promote a
behind node. `the_staleness_gate_survives_a_restart` proves the verdict outlives the
process. **TV-0977-10 is executed**, because its stated reason — "the registry has no
watermark to compare" — stopped being true.

**Nothing constructs the source in production**, and the reason is now **C4**, not the
record's persistence (which landed). C4 was restated the same day it was found: it is
not a substrate defect but a **per-node table on the replication path**, which the
sync allowlist forbids and its lint cannot see. The gate fails **open** until C4 is
fixed: a registry built without a freshness source answers `Authoritative`, exactly
as before.

- `octo_protocol::staleness` carries [`Staleness`] and [`FreshnessSource`] —
  `Authoritative`, `Stale`, `Torn`, `Unknown`, `NeverSeen`, with `Unknown` and
  `NeverSeen` distinct because they require opposite behaviour, and a `worst`
  that takes the worse of two verdicts for a node holding more than one writer.
- `HolderRegistry::lookup_active` now returns a `LookupAnswer` — the record **and**
  the verdict. The signature changed, which is a tree-only clean break: the pinned
  fork does not implement `HolderRegistry`, so there is no pin bump.
- `LookupAnswer::authoritative_record` is the safe read: it yields the record only
  when this node may speak for the writer, and the wallet's verify path uses it, so
  a stale answer resolves as not-active rather than as active.
- `StoolapHolderRegistry` takes an injected source — `from_database_with_freshness`
  or `with_freshness` — and a registry with no source answers `Authoritative`,
  because it replicates nothing and has no writer to be behind.
- `octo_sync::freshness::HeldStateFreshness` implements the source over the
  adapter: a node holding no writer is `Authoritative`, and a node holding one is
  `Unknown`, because it cannot tell whether it is behind.

**What is already in the tree, and what is not.**

- **The substrate-side limbs of Rule S10 have landed** (RFC-0978's R14 and R17): the
  reader's apply path tracks the **writer's** keys rather than deduplicating by a byte
  hash, and the watermark it holds survives a restart. `held_writer_state` answers it.
- **The session's tracker advances.** `LsnTracker` moves on the LSN ack, and the
  watermark it holds is per peer. RFC-0977's note that it "exists but is never
  advanced" was true when it was written and is not true now.
- **The advertised watermark is not kept.** The summary response carries it and the
  chunk carries `to_lsn`, and both are decoded for the anti-entropy comparison — the
  watermark is **logged**, not held — so there is nothing to compare the reader's hold
  against, and a peer cannot say whether it is behind.
- **The writer advertises its watermark.** The summary carries `lsn_watermark` and the
  WAL tail chunk carries `to_lsn`, and Rule S10 names those as the fields the peer
  takes it from. **But the peer does not keep it**: the summary response is decoded
  for the anti-entropy comparison and the watermark is logged, not tracked, and
  nothing holds it afterwards.
- **The gate does not exist.** Nothing compares the tracked writer-LSN against the
  writer's advertised watermark, and `lookup_active` answers as authoritative whatever
  the node holds.

**The two numbers are supposed to be comparable, and today they are not.** The
tracked writer-LSN is in the writer's number space — `held_writer_state` answers
the reader's hold over the writer's keys. The advertised watermark is **not**: the
summary's `lsn_watermark` is filled from the adapter's own file-LSN counter, a
relay's chunk `to_lsn` is that relay's own cut, and a node holding nothing of an
epoch echoes the requester's own number back with `is_last: true`. Comparing them
makes a behind node look level. Fixing that is a wire-semantics change, and it is
one of this mission's blocking dependencies.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state and the
authority

## Dependencies

Missions that must be completed before this one:

- **The substrate meets RFC-0977's Rules S1–S8** (**external** — the Stoolap fork,
  under its own RFC and mission process). The requirement is written down in this
  repository as RFC-0978 and is met: RFC-0978 is at v1.1.1 with all twenty-eight
  requirements landed, proved by mission `0978`. The fork's own RFC filing of the
  requirement is still outstanding, and this programme cannot make it.

**Blocking dependencies found by the second review (2026-12-04).** This mission is
**not completable as a tree-only change**, which is what it assumed until the
review:

- **C1 — an RFC-0977 amendment.** RFC-0977 says the actors are stateless per node
  **Landed (2026-12-04) as RFC-0977 v0.13.** §Data Structures defines the verdict and
  the answer, §Lifecycle Requirements names the gate's per-epoch advertisement
  record, and Rule F7 carries the note that the comparison is not yet possible and
  why.
  and that it "adds no state and no transition"; the gate adds a durable store and
  a verdict. RFC-0977 also defines neither `Staleness` nor `LookupAnswer`.
- **C2 — the advertisement must be in the writer's number space.** The writer must
  advertise its own writer-LSN rather than its file LSN, and the relay branch and
  the empty-hold echo must stop presenting a local cut as the writer's watermark.
  This is a wire-semantics change to RFC-0862 and RFC-0978, plus the fork.
  **Tree limb landed (2026-12-04) as RFC-0862 v1.20.0 and RFC-0978 v1.2.0 (R29).**
  The trait gains `own_writer()`, which states the node's own writer epoch and its
  watermark in its own number space, with a refusing default. `is_last` now means
  **the named writer's own tip** and only the writer may set it: a relay serves with
  the flag false, the empty-hold echo says false, and a node that is not a writer
  names no writer and advertises nothing. A summary's watermark is the node's own
  writer's position; a node with no writer carries none. **No envelope field,
  discriminator, framing or wire code changed** — the fields were already on the
  wire, and what changed is what they mean and who may set them.
  **Fork limb landed (2026-12-04).** The fork implements `own_writer` over the two
  counters its engine already held, an epoch of zero meaning the node is not a
  writer at all; the tree's pin moves to it and all 31 RFC-0978 vectors pass.
  **The store and the comparison landed (2026-12-04).** `octo_sync::advertisement`
  records an advertisement only when it is admissible — the writer is real, the
  sender is the writer, and the chunk claims the writer's own tip — and
  `HeldStateFreshness::with_advertisements` compares an unbroken hold against it:
  a hold at or above the advertised watermark answers `Authoritative`, a hold
  below it answers `Stale`. A relay's chunk and an empty-hold echo record nothing
  and therefore cannot promote a behind node. **The gate now discriminates**, which
  is what the first cut could not do.
  **Still owed:** the record is **in memory**, so a restarted node has no
  advertisement and answers `Unknown`; persisting it needs a data path `octo-sync`
  does not have. And the freshness source is still not constructed in production —
  see the wiring note below.
- **C3 — contiguity must be observable.** `held_writer_state` exposes
  `is_contiguous && opening_is_attested`; the gate needs `is_contiguous` alone, and
  `holds_state` must not be used as a torn signal.
  **Tree limb landed (2026-12-04).** RFC-0862 v1.19.0 adds
  `held_writer_is_contiguous(writer_epoch) -> Result<Option<bool>, SyncError>` to
  `DatabaseSyncAdapter`, with a **refusing default** (`ReaderStateUnavailable`) so
  the pinned fork still compiles and an adapter that cannot answer never lets a
  caller read an unanswered question as a clean hold. `HeldStateFreshness` now
  derives the verdict per writer — `NeverSeen` for a node with no writer, `Torn`
  when any writer's hold is not contiguous, `Unknown` otherwise — and takes the
  **worst** over the writers it holds, because an answer that depends on rows from
  two writers is only as good as the worse hold. `Unknown` outranks `Torn`: a torn
  hold is a bounded, known defect, while a node that cannot compare may be behind
  on anything. The trait now carries **21 methods, 13 of them required and 8
  with defaults** — `held_writer_is_contiguous` and `own_writer` are among the
  defaults, and both refuse rather than answer.
  **Fork limb landed (2026-12-04).** The engine answers the question alone —
  `None` for a writer the reader holds nothing of, `Some(false)` for a torn hold —
  and the fork's adapter implements the trait method over it. The node's own
  writer is answered the way `held_writer_state` answers it, because the node
  holds its own writer's entries by writing them. The tree's `stoolap` pin moves
  to the fork commit, and all **31** RFC-0978 compliance vectors pass against it.

- **C4 — a per-node table is being replicated, and the lint that forbids it
  cannot see it.** Found by the end-to-end proof over a real adapter
  (2026-12-04), and **restated the same day**: the first framing named the
  substrate, and the substrate is not where the defect is.

  **The fact.** The registry's file holds **three** tables — `holder_registry`,
  `revocation_events` and `registry_schema_version` — and the file is the unit
  the row channel replicates (RFC-0977 Rule T2). The third is the migration
  **tracker**: per-node bookkeeping, recording the version **this** node
  applied. Every node that opens the registry applies the migrations itself, so
  every node writes its own tracker rows, and the writer's tracker entries then
  name keys the reader already wrote. R22 refuses a peer's write that would
  replace a row the reader wrote, and those refusals are permanent — a tombstone
  the reader wrote keeps its key, so the peer's write under it is refused for
  good. Each refusal leaves a hole that can never be filled, so the substrate
  reports the hold as **not contiguous for good** and the gate answers `Torn`
  at every such peer, forever.

  **Why the allowlist did not catch it.** `scripts/lint-sync-allowlist.py`
  exists for exactly this — the allowlist for the registry file is
  `{holder_registry, revocation_events}` and the lint's own header says a
  synced file "replicates every row of every table in it". It passes clean
  because it reads **SQL catalogs** and, for DDL declared in Rust, scans
  **only `crates/octo-audit`**. The tracker table is created by
  `octo_storage_core::_legacy_apply_pending` through
  `ApplyConfig::with_tracker_table(REGISTRY_SCHEMA_VERSION_TABLE)` — Rust, in
  `octo-storage-core` — so it is invisible to the lint. `tv_0977_16` compounds
  it: the file-contents proof **exempts** `registry_schema_version` by name from
  its "nothing else" check. The disagreement is therefore already inside a
  passing test.

  **What is not wrong.** The gate's verdict is right: a hold with permanent
  holes in it _is_ torn. The substrate is right to refuse: R22 is a safety rule
  and the reader's own row is the reader's. The lint is right about the rule and
  wrong about its coverage. Nothing here is a substrate bug in R22 or in R27's
  landed delete-below-the-opening rule, which does not cover this case and was
  never written to.

  **Why the first framing was wrong.** It proposed consuming the position as
  permanently inapplicable under R27 and giving the refusal a distinguishable
  cause under R9. The cause already exists — `SyncError::EntryInapplicable`,
  landed in RFC-0978 v1.0.5 — so R9 is already met for the class R27 covers.
  And consuming the position would make a reader claim completeness over an
  entry it does not hold, to paper over a table that should never have been on
  the replication path. That treats the symptom and leaves the cause: every
  future per-node table would need the same patch.

  **The recommended resolution.** A table that is **not replicated** must be
  expressible, because the substrate has no such notion today — Rule T2 says the
  WAL is table-agnostic and the subscription list is "a subscription hint, not
  an enforcement boundary". The tracker is the first per-node table to meet a
  synced file, and it will not be the last. This is a Layer C / RFC-level
  decision, not a mission-level one: a table kind that the writer does not serve
  and the reader does not expect, amended into RFC-0978 and RFC-0862, with the
  fork changed to honour it. The alternative — moving the tracker to a second,
  local file — needs a new `octo-storage-core` API, because `apply_pending`
  takes one database and creates the tracker in it.

  **The shape it would take.** The fork's `TableKind` (`core/schema.rs`) is
  exactly the right home and already has the right precedent: it carries
  `Mutable` and `AppendOnly`, and its own comment says the kind "is a property
  of the **schema**, so that 'a revocation is never cleared' is a property of
  the data rather than of a write path: the reader refuses the destructive
  operations against an append-only table whatever the peer asks for". A third
  kind with the same character — the writer does not serve the table's entries
  and the reader refuses a replicated entry naming it — is the same rule applied
  to a different question, and it needs no new wire code: the refusal is a
  refusal the reader already knows how to report.

  **What lands with the fix, not before it.** The lint's `RUST_DDL_CRATES` must
  be widened to the crates that can create a table in a synced file, or the
  blind spot stays open for the next table. Widening it alone turns CI red
  without the fix, so the two land together.

  **Why this blocks the wiring.** `Torn` is never authoritative, so the wallet's
  safe read would deny **every** capability verification at every peer that
  applied the registry's own migrations, permanently. That is the outage the
  gate must not cause, reached by a different route than the one the first
  review found. It is proved, not assumed:
  `a_peer_that_wrote_its_own_tracker_holds_a_torn_state` in
  `crates/octo-ident-storage/tests/revocation_proofs.rs`.

Missions that build on this one:

- None. This is the last of RFC-0977's phases.

## Scope

### In Scope

- **The advertised watermark's tracking and persistence.** The peer holds, per writer,
  where the **writer** says it is, and keeps it across a restart. It is written down
  in a tree-side store in `octo-sync`, keyed by writer epoch, holding the value, the
  owning peer id and the retired epochs. The store needs new configuration
  plumbing: `octo-sync` had never touched the filesystem and `SyncConfig` had no
  data path — both now exist (`SyncConfig::with_advertisement_path`).
- **The staleness gate.** A peer that is behind does not answer `lookup_active` as
  authoritative. The verdict travels **on `lookup_active`'s return type**, which
  changes; nothing refuses in the first cut, because no forge-proof refusal trigger
  exists in the tree. The verdicts are `Authoritative`, `Stale`, `Torn`, `Unknown`
  and `NeverSeen`, and `NeverSeen` and `Unknown` are distinct because they require
  opposite behaviour.
- **The two answers' plumbing.** Where the tracked writer-LSN is read from, where the
  advertised watermark is held, and how the comparison reaches the answer path.
- **The wiring.** A freshness-source trait beside the verdict type, injected into
  `StoolapHolderRegistry` at construction and implemented on the `octo-sync` side.
  The registry stays ignorant of sync; `octo-sync` is currently only a
  dev-dependency of `octo-ident-storage`, and no production registry has an adapter.
- **The proof.** The gate is stated as a rule, so it is proved as one: a peer that is
  behind is marked; a peer that is level answers.

### Out of Scope

- **The fork's apply semantics.** They meet S1–S8 now, and the fork owns their design.
- **The fork's own RFC process.** RFC-0978's fork-side filing is the fork's business.
- **The registry's own file and the signed record.** Missions `0977` and `0977a`, both
  archived as completed.
- **Multi-writer.** The registry has one writer, and the model says so (RFC-0977's
  Future Work F3). The gate compares one writer's watermark against one writer's
  advertisement.
- **The convergence metric.** RFC-0957-A1's inherited metric measures a fleet; the
  tree has no fleet to measure it on.

## Acceptance Criteria

**Blocked.** C2 and C3 gate the criteria that compare the two numbers; until they
land, those criteria cannot be satisfied and no vector may claim them.

- [x] The writer's advertised watermark **survives a restart** as a persisted
      per-epoch value, with the owning peer id and the retired epochs beside it.
      **Landed** — the write is atomic (temporary file, synced, renamed), and a
      record that does not decode is **refused** rather than read as empty, because
      starting with no memory of a record this node wrote would turn a corrupt file
      into a fail-open gate.
- [ ] An advertisement is recorded **only when it is admissible** — in the named
      writer's number space, from the recorded owner, and not from the summary
      until `build_summary` carries the writer's own watermark. **Blocked on C2.**
- [x] `lookup_active`'s return type **carries the verdict**, and a peer that is
      behind does not answer it as authoritative. Tree-only; the fork does not
      implement `HolderRegistry`. **Landed** — the wallet's caller-policy test
      proves an unrevoked, unexpired record does not verify when the node is behind.
- [x] The **registry** never refuses: `Torn` degrades like `Stale`, and no verdict
      denies an answer. **Landed on both sides** — the tree's verdict degrades, and the
      fork's engine now reports a torn hold on its own. A caller that requires
      authority denies, and that is the caller's policy: the wallet reads through
      `authoritative_record` and treats anything else as not active.
- [x] `NeverSeen` and `Unknown` are **distinct** verdicts, and `Unknown` is never
      authoritative.
- [ ] The comparison is in the **substrate's** epoch space and reads nothing from
      the election's term.
- [ ] A peer that is level with the writer's advertised watermark answers as
      authoritative, and the verdict says so.
- [ ] The two numbers are in the **writer's** number space on both sides, as
      distinct types, so they cannot be confused with the node's own LSN.
      **Blocked on C2.**
- [ ] An advertisement that **expires** degrades to `Unknown` and never restores
      `NeverSeen`; only an observed **epoch rotation** retires an epoch, and a
      retired epoch stays retired.
- [x] When more than one epoch contributes rows, the verdict is the **worst** over
      them. **Landed** in `HeldStateFreshness`, with `Unknown` outranking `Torn`
      because ignorance may hide anything while a torn hold is a bounded defect.
- [ ] A vector that the substrate or a blocking dependency does not yet meet is
      **marked blocked** with the requirement it is blocked on written in it.

## Type Coverage

| Type           | Implemented By | Notes                                                                 |
| -------------- | -------------- | --------------------------------------------------------------------- |
| `Staleness`    | This mission   | the verdict: `Authoritative`, `Stale`, `Torn`, `Unknown`, `NeverSeen` |
| `LookupAnswer` | This mission   | the answer, carrying the verdict                                      |

**Neither type is defined by RFC-0977.** The earlier version of this table claimed
both as RFC types; they are not, and defining them is part of blocking dependency
C1. The verdict type should live in `octo-protocol`, which both `octo-cap-macaroon`
and `octo-sync` depend on.

## Implementation Guide

RFC-0977's §Algorithms is the specification. The mechanics of the binding are in the
tree, and the first cut added these:

- `crates/octo-protocol/src/staleness.rs` — the verdict and the seam, shared by the
  registry and the sync substrate without either depending on the other.
- `crates/octo-cap-macaroon/src/holder_registry.rs` — `LookupAnswer` and the
  changed `lookup_active`.
- `crates/octo-ident-storage/src/holder_registry.rs` — the injected source, and the
  verdict read **before** the record so it rides on every answer, including the ones
  that carry none.
- `octo-sync/src/freshness.rs` — the node's own statement of where it stands.

The rest of the binding is in the tree:

- `octo-sync/src/session.rs` — `SyncSessionManager` holds the per-peer `LsnTracker`,
  and the session is where the protocol's own fields arrive.
- `octo-sync/src/summary.rs` — the summary carries `lsn_watermark`.
- `crates/octo-ident-storage/src/holder_registry.rs` — `lookup_active` is the answer
  path Rule F7 names.
- `octo-sync/src/adapter.rs` — `held_writer_state` answers the tracked writer-LSN,
  and RFC-0978's R17 landed it.

## Claimant

Unclaimed.

## Pull Request

None yet.

## Notes

The gate is the last piece of RFC-0977 that is not the substrate's. Everything the
substrate owes is landed and proved in this repository, and the two items this mission
carries are the ones that were always the tree's own.

**The review record.** The first pass was run by the analysis's own author, because
all six lens subagents terminated on the platform's token limit. The **second pass
was independent** — two reviewers, on implementability and on internal consistency —
and **both returned FAIL**. Their convergent findings are why the analysis is at v2
and why this mission now has blocking dependencies it did not have.

**One owed question is answered.** There are no fail-open callers of `lookup_active`
today: the wallet path propagates the error and denies, the issuer-node call sites
are tests, and quota-router's two implementors are `#[cfg(test)]` stubs. The
invariant should be stated rather than the current fact, because it stops being true
the moment a caller lands.

**Still owed.** Receive-path verification of a summary does not exist, and the
summary MAC binds the mission rather than the sender; until both are fixed the
summary is a hint from any mission member and is struck from the gate's sources.
