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
> does now: RFC-0978 is at v1.3.5 with every one of its thirty requirements landed,
> R29 on both sides included, proved by mission `0978` — archived as completed — whose
> thirty-one vectors are executed over a text-keyed table and a real adapter, none
> blocked. What is left
> is the two items that were never substrate requirements: the **cipherocto-side** limb
> of Rule S10 and Rule F7's gate itself. This mission carries both.

## Status

**Closed 2026-12-27** — Rule S10's cipherocto-side limb and Rule F7's staleness gate
are landed and every acceptance criterion below is met. The original opening statement
is kept as the record: the two halves are the work this mission carried.

**Where it stands (2026-12-05).** Every acceptance criterion below has landed and
none is blocked on the substrate. C1, C2, C3 and C4 are closed; the advertisement
record is persisted and expires; the two compared numbers are distinct types.
What is left is **outside** this mission and filed as two missions of its own:
the composition root that would make a node consult the gate at all,
and the summary MAC that binds the mission rather than the sender. The paragraphs
that follow are the record of how the design got here and read as history.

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

**No code outside tests constructs the source — and the reason has changed
(corrected 2026-12-14).** This paragraph used to say the remaining reason was
that **no crate in the tree can compose a session and a registry**. That is no
longer true: `crates/octo-network/src/sync/composition.rs` composes both and
calls `octo_sync::freshness::for_session`, and the three composition-root
missions are archived as completed. The reason that remains is that **nothing
invokes the root**: `open_replicating_registry` and `open_unsynced_registry` are
called only from `crates/octo-network/tests/composition_root.rs`, so every
`SyncSessionManager::new` site that reaches a registry is still a test. Choosing
the binary that owns both is a Layer C / RFC-level decision, not a mission-level
one. The gate fails **open** until then: a registry built without a freshness
source answers `Authoritative`, exactly as before.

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
  repository as RFC-0978 and is met: RFC-0978 is at v1.3.5 with every one of its
  thirty requirements landed, proved by mission `0978`. The fork's own RFC filing of
  the requirement is still outstanding, and this programme cannot make it.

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
  **The record is persisted (2026-12-05).** The earlier note here said the record
  was in memory and that persisting it needed a data path `octo-sync` did not have.
  Neither is true any more: `SyncConfig::with_advertisement_path` is the data path,
  `AdvertisementStore::open` reads the record back, the write is atomic, and a file
  that does not decode is **refused** rather than read as empty. A restarted node
  keeps its verdict, which `the_staleness_gate_survives_a_restart` proves over a
  real adapter and a real registry file.
  **Still owed:** the freshness source is still not constructed by any code
  outside tests — see the wiring note below. **Expiry is no longer owed**: an
  advertisement now expires, `with_advertisements_expiring` answers `Unknown`
  for one past the caller's maximum age, and `AdvertisementStore::get_live`
  will not hand back an older one — which this mission's own checked criterion
  records as landed (2026-12-05).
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

- **C4 — a per-node table was being replicated, and the lint that forbids it
  could not see it. LANDED (2026-12-04), both sides.** Found by the end-to-end
  proof over a real adapter, **restated the same day** (the first framing named
  the substrate, and the substrate was not where the defect was), and resolved
  the same day.

  **The fact.** The registry's file holds **three** tables — `holder_registry`,
  `revocation_events` and `registry_schema_version` — and the file is the unit
  the row channel replicates (RFC-0977 Rule T2). The third is the migration
  **tracker**: per-node bookkeeping, recording the version **this** node
  applied. Every node that opens the registry applies the migrations itself, so
  every node writes its own tracker rows, and the writer's tracker entries then
  name keys the reader already wrote. R22 refuses a peer's write that would
  replace a row the reader wrote, and those refusals are permanent. Each left a
  hole that could never be filled, so the substrate reported the hold as **not
  contiguous for good** and the gate answered `Torn` at every such peer, for
  ever — a wallet denying every capability verification at every peer.

  **Why the allowlist did not catch it.** `scripts/lint-sync-allowlist.py`
  exists for exactly this. It passed clean because it read **SQL catalogs** and,
  for DDL declared in Rust, scanned **only `crates/octo-audit`**, and the tracker
  is created by `octo_storage_core::_legacy_apply_pending` through
  `ApplyConfig::with_tracker_table` — Rust, in a crate the lint did not read.
  `tv_0977_16` compounded it by **exempting** the tracker by name from its own
  "nothing else" check, so the disagreement was already inside a passing test.

  **What landed — fork.** `TableKind` gains `NodeLocal`, declared in the DDL as
  `NODE LOCAL` and carried with the schema, so a reader learns it from the
  replicated DDL. A replicated entry naming such a table is **consumed as
  permanently inapplicable** — the watermark moves over it, the reader does not
  ask for it again, and the run is not held open. The writer still **serves**
  the entry: a reader must learn the position exists, or the writer's run would
  have a hole in it, so filtering on the serving side would have traded one hole
  for another. A peer may not create a node-local table at a reader, and a node
  does not apply a relayed node-local entry from its own log. An unknown kind
  byte is **not** read as node-local. Two engine tests and a parser test carry
  it, and the R22/R27 tests still pass.

  **What landed — tree.** The tracker's DDL declares `NODE LOCAL`. The lint
  reads the crates that can create a table in a synced file, excludes
  `#[cfg(test)]` modules and test crates, reads DDL only inside string
  literals, and **a `CREATE TABLE` whose name is not a literal must declare
  `NODE LOCAL`** — a table the lint cannot name is a table nobody has thought
  about. The lint was verified by mutation: removing `NODE LOCAL` from the
  tracker's DDL turns it red, and restoring it turns it green. RFC-0978 gains
  **R30**.

  **Why the first framing was wrong.** It proposed consuming the position under
  R27 and adding a distinguishable cause under R9. The cause already existed —
  `SyncError::EntryInapplicable`, RFC-0978 v1.0.5 — so R9 was already met for
  the class R27 covers, and consuming the position alone would have made a
  reader claim completeness over an entry it does not hold, papering over a
  table that should never have been on the replication path. What the second
  framing added was the **kind**: the refusal is right because the table is
  per-node, and the kind says so once for every such table.

  **The proof, before and after.** `a_peer_that_wrote_its_own_tracker_holds_an_unbroken_state`
  in `crates/octo-ident-storage/tests/revocation_proofs.rs` is the same topology
  the finding was proved on. Before, it asserted `Some(false)` and `Torn`; now it
  asserts `Some(true)` and `Authoritative`.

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
  dev-dependency of `octo-ident-storage`, and no registry outside tests has an adapter.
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

**C2 and C3 have landed (2026-12-04), and every criterion below is met.** The
sentence this section used to open with — that C2 and C3 gate the criteria
comparing the two numbers, so those criteria cannot be satisfied and no vector
may claim them — was true when the analysis was written and is **no longer
true**. See §Correction — the analysis measured at HEAD for the measurement.

- [x] The writer's advertised watermark **survives a restart** as a persisted
      per-epoch value, with the owning peer id and the retired epochs beside it.
      **Landed** — the write is atomic (temporary file, synced, renamed), and a
      record that does not decode is **refused** rather than read as empty, because
      starting with no memory of a record this node wrote would turn a corrupt file
      into a fail-open gate.
- [x] An advertisement is recorded **only when it is admissible** — in the named
      writer's number space, from the recorded owner, and only when the chunk
      claims the writer's own tip. **Landed** with C2, in `octo_sync::advertisement`:
      a relay's chunk, an empty-hold echo, an epoch of zero, a second peer
      claiming one writer and a retired epoch are each refused with their own
      cause, and a record that cannot be written down is **rolled back** rather
      than held in memory. **The summary is still struck from the gate's
      sources, and the reason is no longer the number space** — `build_summary`
      now carries the node's own writer's watermark — **it is C4**: nothing
      verifies a received summary and its MAC binds the mission rather than the
      sender, so a summary is a hint from any mission member.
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
- [x] The comparison is in the **substrate's** epoch space and reads nothing from
      the election's term. **Landed** — `HeldStateFreshness` compares a hold of
      epoch E only against an advertisement of epoch E, and
      `an_advertisement_for_one_writer_says_nothing_about_another` proves a
      second writer's advertisement cannot speak for a first writer's hold. The
      two gate modules name no election type at all: neither `freshness.rs` nor
      `advertisement.rs` reads a term, a lease or a raft role, so the verdict
      cannot drift with an election it was never meant to depend on.
- [x] A peer that is level with the writer's advertised watermark answers as
      authoritative, and the verdict says so. **Landed**, and proved twice: over
      the source (`a_hold_level_with_the_writers_tip_is_authoritative`, and a
      hold **above** the advertisement as well as level with it), and end to end
      over a real adapter and a real registry file
      (`a_node_level_with_the_writers_own_tip_answers_authoritatively`, whose
      safe read yields the record).
- [x] The two numbers are in the **writer's** number space on both sides, as
      distinct types, so they cannot be confused with the node's own LSN.
      **Landed (2026-12-05).** `octo_sync::types::WriterLsn` is the position in
      one writer's own number space, and it has **no `From<Lsn>`**: a conversion
      into it is a claim about where the number came from, so it is named —
      `from_held_position` for what the substrate says this node holds, and
      `from_writers_own_watermark` for a tip the writer itself advertised. An
      advertisement is recorded only as a `WriterLsn` and the comparison is made
      only between two of them, so the gate cannot compare a hold against the
      node's file LSN by accident — which is the mistake that reads a behind
      node as level.
      **The trait boundary still speaks `Lsn`, and that is deliberate.**
      `WriterState::held_lsn` and `OwnWriter::writer_lsn` keep their type because
      the pinned fork implements `DatabaseSyncAdapter`, and changing a field's
      type in the trait would break its compile. The distinctness is enforced
      where the gate lives, and the two named conversions are the only places
      the claim is made.
- [x] An advertisement that **expires** degrades to `Unknown` and never restores
      `NeverSeen`; only an observed **epoch rotation** retires an epoch, and a
      retired epoch stays retired. **Landed (2026-12-05).** A record carries the
      instant it was made and `get_live` will not hand back one older than the
      caller's maximum age; an expired record is **not deleted**, because a
      record that vanished would read as a writer this node never heard from.
      The store keeps a **heard** set beside the records — persisted, and
      untouched by expiry and by retirement — so `Unknown` can never decay into
      `NeverSeen`. Retirement stays explicit: a writer epoch is a random number,
      so there is no ordering to infer a rotation from, and retiring an epoch
      that was never heard does not invent a hearing. The clock is **injected**
      (`AdvertisementExpiry`), because an expiry that cannot be tested is an
      expiry nobody can trust; `for_session` takes the session's configured
      maximum age, so the gate cannot be composed with the right record and the
      wrong expiry.
- [x] When more than one epoch contributes rows, the verdict is the **worst** over
      them. **Landed** in `HeldStateFreshness`, with `Unknown` outranking `Torn`
      because ignorance may hide anything while a torn hold is a bounded defect.
- [x] A vector that the substrate or a blocking dependency does not yet meet is
      **marked blocked** with the requirement it is blocked on written in it.
      **Landed** — `tv_0977_9_the_snapshot_catch_up_is_blocked_on_rule_s7` asserts
      the blocked state and carries the reason **inside the test**, so the reason
      cannot drift away from the claim; it names RFC-0977's Rule S7 and RFC-0978's
      R13. The snapshot-restore half of TV-0977-10 names the same requirement,
      and the marking half is executed rather than called blocked, because a
      vector that says _blocked_ when it is met is as false as one that passes
      for the wrong reason. **No vector claims the summary path**: the summary is
      struck from the gate's sources, and a source that is not used needs no
      blocked vector — it needs the reason it is not used, which is C4 below.

## What is still open

Every acceptance criterion has landed, and none is blocked on the substrate.
What remains is outside this mission:

- **The composition root's caller.** The root itself has **landed** — the three
  composition-root missions are archived as completed, and
  `crates/octo-network/src/sync/composition.rs` builds a session and a registry
  together, calling `octo_sync::freshness::for_session`. What has not landed is
  a **caller**: `open_replicating_registry` and `open_unsynced_registry` are
  invoked only from `crates/octo-network/tests/composition_root.rs`, so no
  binary in the tree constructs a freshness source and the gate still fails
  **open** on every real path. The blocker has changed from _no crate can
  compose this_ — which is false now — to _nothing invokes the root_, which is
  a wiring decision about which binary owns both, and that is a Layer C /
  RFC-level decision rather than a mission-level one.
- **The summary, which the gate does not use.** Receive-path verification does
  not exist and the summary's MAC binds the mission rather than the sender, so
  the summary stays struck from the gate's sources. Filed as
  `a-received-summary-is-a-hint-from-any-mission-member`.

**C5 is resolved, and by construction rather than by migration.** The registry's
rows carry no writer epoch and `lookup_active` takes none, so the answer path
cannot say which epoch an answer depends on. The alternative the review offered
was to define the verdict over `held_writers()` as the worst case, and that is
what the gate does: the verdict is the **worst** over every writer this node
holds, so an answer that depends on rows from two writers is only as good as the
worse hold. Adding an epoch column to the registry's rows would buy a narrower
verdict — a node behind one writer but level with another would answer for the
rows of the second — at the cost of a migration on a replicated table and a
second source of truth for the epoch. That is not worth it while the registry
has one writer (RFC-0977's Future Work F3), so C5 is closed and the worst-verdict
rule stands as the invariant.

## Type Coverage

| Type           | Implemented By                                 | Notes                                                                 |
| -------------- | ---------------------------------------------- | --------------------------------------------------------------------- |
| `Staleness`    | **RFC-0977** §Data Structures; `octo-protocol` | the verdict: `Authoritative`, `Stale`, `Torn`, `Unknown`, `NeverSeen` |
| `LookupAnswer` | **RFC-0977** §Data Structures; `octo-protocol` | the answer, carrying the verdict                                      |

**Both types are now defined by RFC-0977, and this table used to say the
opposite.** C1 landed as RFC-0977 v0.13, whose version-history row names
`LookupAnswer` and `Staleness` as defined in §Data Structures; the enum and the
struct are at `rfcs/accepted/networking/0977-the-propagation-model.md` §Data
Structures. The review's instruction — _the Type Coverage table is wrong and
must be corrected: `Staleness` and `LookupAnswer` are not RFC-0977 types_ — is
therefore **discharged**, and the code location it recommended, `octo-protocol`,
is where both live.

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

Unclaimed; closed directly on 2026-12-27.

## Pull Request

None — closed directly after all acceptance criteria landed.

## Notes

The gate is the last piece of RFC-0977 that is not the substrate's. Everything the
substrate owes is landed and proved in this repository, and the two items this mission
carries are the ones that were always the tree's own.

**The review record.** The first pass was run by the analysis's own author, because
all six lens subagents terminated on the platform's token limit. The **second pass
was independent** — two reviewers, on implementability and on internal consistency —
and **both returned FAIL**. Their convergent findings are why the analysis is at v2
and why this mission now has blocking dependencies it did not have.

**One owed question is answered, and the audit was re-run (2026-12-05).** There
are no fail-open callers of `lookup_active` today. Every call site in the tree:

- the wallet's capability verification is the **only** caller outside tests, and it
  reads through `authoritative_record()`, so a non-authoritative verdict resolves
  as not-active rather than as active;
- the issuer-node's call sites are inside `#[cfg(test)] mod tests`;
- quota-router's two `HolderRegistry` implementors — `TestRegistry` and
  `NoopHolderRegistry` — are both inside `#[cfg(test)] mod tests`.

**The invariant, not the fact — and it is now held by a gate (2026-12-09).**
A caller of `lookup_active` that needs authority MUST read through
`authoritative_record()`. A caller that reaches for `LookupAnswer::record`
directly is answering from a node that may be behind, and the fact that no such
caller exists today stops being true the moment one lands.

That sentence was a convention with nothing behind it: `record` and
`authoritative_record` are both reachable on `LookupAnswer`, so the compiler
cannot tell them apart, and no guard in the tree looked.
`every_lookup_active_caller_reads_through_the_authoritative_record` in
`crates/octo-cli/tests/security_regressions.rs` now holds it, with
`lookup_active_discovery_reaches_the_wallet_verify_path` asserting the rule
still reaches the wallet's capability verification.

**Measured.** Exactly one production file calls `.lookup_active(`:
`crates/octo-wallet/src/capability/verify.rs`, which chains
`.authoritative_record()`. The issuer-node's two call sites in
`crates/octo-capability-issuer-node/src/handlers/revoke.rs` sit after
`#[cfg(test)] mod tests` at line 209 and are excluded, as the mission already
recorded.

**The check is per call site, not per file, and the difference is measured.** A
whole-file check would pass a file holding one safe call and one raw `.record`
read — the exact defect the guard exists to catch. The guard therefore inspects
the 300 bytes following each call. That window is load-bearing, and the
mutation proves it: a raw `.record` call injected **before** the wallet's safe
call fails the guard at 300 bytes and **passes** when the window is widened to
100_000, because the later safe call satisfies a whole-file check.

**Mutation-checked.** The wallet reading `.record`; a second raw call site in
the same file; discovery narrowed to `lib.rs`; and the window widened to
whole-file each fail the guard, the third failing both tests. The unmutated
tree passes 76 of 76.

**The limit, stated rather than hidden.** A caller that binds the answer to a
variable and reads it more than 300 bytes later falls outside the window and
will fail this guard. That is deliberate: a guard that cannot see the read
cannot certify it. Such a caller needs a baseline entry saying why, not a wider
window that would also hide the bad shape.

**Still owed, and it is not this mission's to close.** Receive-path verification
of a summary does not exist, and the summary MAC binds the mission rather than
the sender; until both are fixed the summary is a hint from any mission member
and is struck from the gate's sources. That is key-derivation and wire work owned
by RFC-0853's mission key hierarchy and RFC-0862's envelope, and it is filed as
its own mission rather than carried here — the gate is correct without the
summary, and a source it does not use cannot make it wrong.

## Correction — the analysis measured at HEAD

Recorded 2026-12-14. The analysis this mission is built on is
`docs/reviews/2026-12-04-the-staleness-gate-fault-tolerance.md` (v2, local — this
repository does not commit review scratchpads). It was written before C2 and C3
landed, and a claimant reading it today would conclude the gate is unbuildable
when the two changes it names as decisive are both in the tree. Every row of its
§1 fact table and §4 dependency table was re-measured against HEAD.

### §1 — what the code actually carries

| #   | Claim                                                         | At HEAD                                                                                                                    |
| --- | ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| 1   | The summary's `lsn_watermark` is the node's own file LSN      | **No longer holds** — `build_summary` reads `adapter.own_writer()`; the doc comment records it used to be the file LSN     |
| 2   | A relay's chunk `to_lsn` is that relay's own `held_lsn`       | **Holds** — and the chunk now carries `advertises = false`                                                                 |
| 3   | An empty hold echoes `to_lsn = from_lsn` with `is_last: true` | **Partly** — the echo remains, `is_last` is now `false`                                                                    |
| 4   | `is_last` is hardcoded `true` in every constructor            | **No longer holds** — it is computed; every remaining `is_last: true` literal is inside a test module                      |
| 5   | The writer's own run is served under epoch 0                  | **No longer holds** — the own-writer branch serves the writer's own epoch; epoch 0 is only the request convention          |
| 6   | `held_writer_state(own_epoch).held_lsn` is `own_writer_lsn()` | **Not checkable here** — fork-side                                                                                         |
| 7   | `held_writer_state` returns `None` for a writer never applied | **Not checkable here** — fork-side; the trait doc asserts it and the method has no default                                 |
| 8   | `holds_state` is `is_contiguous && opening_is_attested`       | **Not checkable here** — fork-side; corroborated by the trait doc and RFC-0862's v1.19.0 row                               |
| 9   | `note_writer_start` has no production caller                  | **Holds** — every caller is a test helper or an integration test                                                           |
| 10  | `to_lsn` and `writer_lsn` are plaintext                       | **Holds**                                                                                                                  |
| 11  | The summary MAC is keyed with the mission-wide transport key  | **Holds** — `node_id` is appended as data, so the key is per mission and not per node                                      |
| 12  | `SyncSummary::verify_hmac` has no receive-path caller         | **Holds** — every caller is inside `#[cfg(test)]`                                                                          |
| 13  | The registry rows carry no writer epoch                       | **Holds** — no `WriterEpoch` symbol occurs in the crate's sources at all                                                   |
| 14  | Every production registry is in-memory with no adapter        | **Partly** — a non-test composition root now exists, and it has **no non-test caller**                                     |
| 15  | RFC-0977 says the actors are stateless and adds no state      | **Holds textually, and is qualified in place** — the v0.13 amendment names the gate's state immediately after the sentence |

### §4 — what must change outside this mission

| #   | Change                                                 | Status at HEAD                                                                                                                            |
| --- | ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| C1  | An RFC-0977 amendment                                  | **Landed** — v0.13 and v0.14; `Staleness` and `LookupAnswer` are RFC-0977 types                                                           |
| C2  | The advertisement must be in the writer's number space | **Landed** — `own_writer()` exists with a **refusing** default; the relay branch and the empty-hold echo no longer claim the writer's tip |
| C3  | Contiguity must be observable                          | **Landed** — `held_writer_is_contiguous(writer_epoch) -> Result<Option<bool>, SyncError>` exists with a **refusing** default              |
| C4  | Receive-path summary verification, sender-bound MAC    | **Not landed** — rows 11 and 12 both hold; this is the mission `a-received-summary-is-a-hint-from-any-mission-member`                     |
| C5  | The registry's rows need a writer epoch                | **Closed by construction** — the verdict is the worst over every writer held, which the mission records as the invariant                  |

**A naming collision worth knowing.** This mission's own §Dependencies numbers a
**different** C4 — the node-local tracker table that was being replicated, and
the lint that could not see it. The analysis's C4 is receive-path summary
verification. Two documents number the same slot differently, and a claimant who
reads "C4 has landed on both sides" in this mission's Status and concludes the
summary is verified would be wrong.

**What the measurement does not cover.** No non-mock `DatabaseSyncAdapter`
implementation exists in this tree — the only implementations are test-scoped — so
rows 6, 7 and 8 and the runtime behaviour of `held_writer_state` are fork-side
and were not verified here. The gate's discrimination depends on an adapter this
repository cannot exercise.

## Closed 2026-12-27

Every acceptance criterion above is met and none is blocked on the substrate. The
remaining work stays outside this mission: the composition root in
`crates/octo-network/src/sync/composition.rs` still has no non-test caller, which
is a Layer C / RFC-level wiring decision, and receive-path summary verification
with a sender-bound MAC is open as `a-received-summary-is-a-hint-from-any-mission-member`.
