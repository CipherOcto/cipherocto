---
name: 0978-the-replicated-apply-compliance
description: "The substrate's apply path drops rows silently, applies them in no order, addresses them by physical slot, and serves a peer a range with a hole in it and no error. RFC-0978 states twenty-eight requirements that close thirty-nine defects, and this mission is the proof that the substrate meets them: the thirty-one test vectors, the adapter API they need, and the fork's own suite's inverted assertion. RFC-0978 is Accepted, and the substrate's work is external: the mission is open, and what remains is the substrate's compliance."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "3.0"
  depends_on:
    - RFC-0978
---

# Mission: the replicated apply's compliance

> **Completed (2026-12-04) — the proof is landed, and nothing is owed.**
>
> RFC-0978 was promoted to Accepted on 2026-12-03 after sixteen rounds of adversarial
> review against the landed substrate. The contract this mission verifies is now a
> commitment, and the acceptance criteria below are a statement about the substrate
> rather than about the tree.
>
> What it moved to `open` with is the substrate's compliance, and the ledger names
> what is still owed: **nothing**. The mission's thirty-one vectors
> are all executed, and none is blocked.

## Status

**Completed (2026-12-04).** Every one of RFC-0978's twenty-eight requirements is
landed, all thirty-one vectors are executed, and none is blocked. RFC-0978 was
promoted to Accepted after sixteen rounds of adversarial review against the landed
substrate, and the substrate's compliance with its requirements — the fork's work —
is now proved. The mission was `deferred` while the RFC was pending; the RFC is not
pending now, and what remains here is the proof.

**The tree's side has landed (2026-12-03).** The adapter trait now carries the
**reader-state read** — `reader_row`, a table and a key's values, answered with the
row the reader holds under them, its origin, and the writer's key of the write that
produced it — so "the reader holds the writer's state" can be asserted at all. The
read is **by key** on purpose: a read by row number answers a different question,
and over a table whose key is the row number the two questions coincide, which is
the coincidence the vectors exist to break. The default implementation **refuses**
rather than answering with an empty row, because an adapter that cannot answer must
say so; the fork implements it over the key index the replicated apply itself uses.

With the read in place, the **twenty-four vectors** are written, in
`crates/octo-storage-core/tests/replicated_apply_compliance.rs`, over a text-keyed
table and a real adapter. **Twenty-two are executed.** Two are **blocked**, and the
block names the requirement: TV-12 on **R13** (the trait exposes no path to the
substrate's snapshot install) and TV-20 on **R14** (the watermark is kept in memory,
so a restarted reader holds nothing of the writer and advertises no cut). The
vectors also recorded a disagreement in the contract itself: TV-17's wording says
"neither is applied", and R20 says the reader keeps the first entry and refuses the
second. R20 governs, and the disagreement is written down rather than papered over.

**The last two vectors are executed (2026-12-03, later the same day).** Both needed
work on both sides, and the work found a defect the vectors were written to find.

- **TV-12, on R13.** The substrate's install existed and the **trait** did not
  expose it, so the tree could not drive it and could not say whether the
  watermark afterwards is the snapshot's cut. The trait now carries the install —
  the segments as bytes, the cut they share, the writer they are the writer's —
  and the fork implements it over the segment's own schema: the reader cannot ask
  the writer's machine for a path, so the table a segment belongs to is read from
  the segment.
- **TV-20, on R14.** The contract's ledger said the watermark was rebuilt from the
  reader's own log, and it was not: the reader relays a peer's entry into its own
  log, and the recovery replays the entries of **committed** transactions. A
  relayed entry carries the **peer's** transaction id, so with no commit marker
  for it the recovery treated the entry as in-doubt and skipped it. The reader
  lost the peer's rows **and** its watermark on every restart, and asked the peer
  for the whole run again. The reader now commits what it relays, in its own log,
  and the watermark is rebuilt from there — as the ledger said, and as it now does.

**All twenty-four vectors are executed, and none is blocked.**

**R25's remaining limb landed (2026-12-03, later still).** The adapter verified the
keyed check and refused an entry whose check did not hold, but a caller that reached
the **substrate's** own entry point directly could still apply an unauthenticated
entry — and an unauthenticated entry is an entry whose flags and whose ordering key
are the sender's to choose. The substrate verifies the check itself now, on both of
its entry points, and a substrate that holds no key refuses the entry rather than
applying it unverified.

**R23's attested opening landed (2026-12-03, later still).** The reader opened its run
at the first key it applied, and nothing attested that key: a writer whose log was
truncated left the reader holding one entry while it told the peer it held the
writer's whole state at that key, and the reader did not ask for the keys below —
which the writer may have retired and cannot serve. The fix was a protocol change on
both sides, and it is made. The **writer publishes the point its run starts at**, the
**served range carries it**, and the **reader opens its run there**. An opening the
reader merely received is **not** attested: the keys below it are named as missing,
because the reader cannot tell "the writer's log does not go back that far" from "I
have not received it yet", and the reader does **not** report that it holds the
writer's state there. An opening the writer attested — a snapshot's cut, or the
published start — is the reader's floor: the keys below it are the writer's retired
history, and the reader does not ask for them.

**TV-0978-24 is restated and TV-0978-25 is added**, and they are the two halves of
the requirement. The restatement recorded a disagreement in the contract: the vector
table said the keys below the opening are not reported missing, and R23 says the keys
below an opening the reader merely received must be named as missing. R23 governs,
and the disagreement is written down rather than papered over.

**All twenty-seven vectors are executed, and none is blocked.**

**R27's inapplicable entry landed (2026-12-03, later still).** A replicated delete
for a key the reader never received was refused, and the refusal was permanent: the
writer's deletion was unreachable at the reader, and the reader's watermark never
advanced past it. The reader's run was held open over an entry that could never be
applied.

The reader now tells the two apart. An entry that names a row the reader does not
hold **and may not hold** — one the writer's run will never create, because the run
begins above it — is **permanently inapplicable**: the position is consumed, it is
recorded as inapplicable, it is not named as a hole, and the reader does not ask for
it again. The refusal has a **cause of its own**, so a peer can tell it from a
missing entry: a missing entry may arrive and is asked for again, and one that can
never be applied is not.

What the reader may not hold it knows from R23 — the opening is a cut the writer
attested — and the point is written down, so a restart keeps it and the recovery
reaches the same decision from the reader's own log. **TV-0978-26 and TV-0978-27
are added**, and they are the two halves: the delete is consumed and the run is not
held open, and the same delete without the attested opening is a hole that is asked
for again.

**R26's retained record landed (2026-12-04).** The record of an applied position's
identity — the digest that tells a **replay** from an **equivocation** — was a window
of sixty-four positions, in memory. A position older than the window could be
contradicted without notice, and a restart forgot every position: a reader that
restarted could not tell the two apart, and would accept a second entry at a position
it had already applied.

The identity is now kept for as long as the reader may receive an entry for that
position, and the **retention floor** says where that ends: the point the writer
published for that epoch, which is the lowest position the writer may still serve. A
log is truncated and never un-truncated, so the floor only rises; below it the writer
will not serve the position again, the reader releases the identity, and an entry
that arrives there **cannot be verified** — it may be a replay and it may be an
equivocation, and the reader cannot tell the two apart. The entry is refused, with a
**cause of its own**, and never applied.

The identity is **persisted across restarts**: it is rebuilt from the reader's **own
log**, which is where the reader's state is persisted already. A position the reader
never applied is not refused on this ground — it is a hole, and the peer is asked for
it again. **TV-0978-28 and TV-0978-29 are added**, and they are the two halves: the
entry for a retired position is refused as unverifiable, and the identity of an
applied position survives a restart, so an equivocation is still seen after it.

**The tension R23 and R26 had between them is settled, and the settlement is
recorded in the RFC.** R23's naming puts the keys below an opening the reader merely
received into the ask-list, and the ask-list reaches down to the epoch's first key —
so a retention window measured from it would never close. The floor is **not** the
ask-list. A named key is a **question**, not a promise that the writer can answer it:
what ends the retention is the writer's published floor, which is the answer to "what
will you still serve?". RFC-0978 v1.0.6 says so in the requirement itself and in
§The retention of an applied position's identity.

**R24's binding of the epoch to the peer that established it landed (2026-12-04,
later still).** The reader's window is keyed by the writer's epoch, and the epoch
arrives from a peer. A peer that learned the epoch could send entries that install as
the first writer's facts, and the reader's state would then depend on which peer
spoke first.

The peer now travels with the entry. The trait's apply carries it, the adapter hands
it to the substrate, and the substrate's window records **the peer that established
each writer epoch** and refuses an entry for an epoch another peer established. The
owner is **written down**, so a restart keeps it.

The **relay** is the exception, and it is why the exception exists: in a chain relay
(A → B → C) the reader at C receives writer W's entries from B, and the epoch was
established by A. A faithful relay carries **the same content**, and the reader's own
record of the applied position says so — so the entry is allowed. A peer that sends
something else under that epoch is refused. The refusal has a **cause of its own**,
and it reaches the wire through the authentication failure: the peer is not the one
the reader bound the epoch to, and the binding is an authorization fact.

**TV-0978-30 and TV-0978-31 are added**, and they are the two halves: the entry from
a peer that did not establish the writer is refused, and the relay of the same entry is
allowed.

**Nothing is owed.** Every one of RFC-0978's twenty-eight requirements is landed, and
all thirty-one vectors are executed.

**As of RFC-0978 v1.3.1 (2026-12-06), one requirement is owed again: R29's fork limb.**
R29 and R30 were added to the contract after this mission completed. R30 is landed on
both sides and R29's tree limb is landed, and its fork limb is the fork's to implement.
The mission's record is not rewritten — this note is appended so that "nothing is owed"
is read as what was true when the mission closed.

**R24 is landed, and nothing is owed.**

**The substrate's first slice has landed (2026-11-29).** It closes four of RFC-0978's
twenty-eight requirements: the apply now **reports** what it refused instead of
dropping the entry and reporting success (R9), the crash-recovery path and the
replicated apply are **separate** rather than one behaviour with a flag on it (R16),
a replicated `CreateTable` no longer **destroys** the reader's own table (R7), and a
peer's table name is **refused** unless it is an identifier under the fork's own
naming rule (R21).

That is the slice that stops the apply from lying, and it is the slice this
mission's vectors exist to check.

**The substrate's second slice has landed (2026-11-29).** It closes R10 and R14's
relay limb: the reader tracks the writer's keys per writer epoch, the watermark it
reports is the last **contiguous** key it applied, the holes are recorded beside it,
and it advances only after the apply succeeded and the entry was written. The entry
now carries the writer's epoch and the writer's LSN beside this node's own LSN, and a
relayed entry keeps the key it was given.

Writing that slice exposed a gap in RFC-0978 itself, and it was closed in v0.5: the
contract said how the watermark advances but never said what the applied LSN
**starts** at. The base of the run is now stated — the snapshot's cut, or the first
entry the reader applied — and the keys below it are not missing.

**The substrate's third slice has landed (2026-11-29).** The install is **ordered**,
and idempotent **by content** (R3, R5): the row version carries the ordering key of
the write that produced it, an older key does not replace a newer version, the same
key with the same content is a replay and a no-op, and the same key with different
content is reported as a conflict. The rule applies to a delete as well.

Writing that slice sharpened the contract, and RFC-0978 v0.6 says so: v0.5's step 8
checked the **content** before the **key**, so a late row that happened to agree was
swallowed, and a late row that disagreed was called a conflict rather than a
regression. v0.6 checks the key first.

**The dependency moved, and the refusals reach the wire (2026-11-29).** The
substrate's pin on this repository now points at this branch, so it sees the trait's
range read and the two refusal codes, and its adapter maps its refusals onto the
wire codes that **name** them: a schema drift reaches `E_SYNC_SCHEMA_DRIFT`, a failed
WAL append reaches `E_SYNC_WAL_APPEND_FAIL`, and an ordering regression reaches
`E_SYNC_LSN_REGRESSION`. Until now every refusal was reported as
`E_SYNC_RATE_LIMIT` — "slow down and retry" — for failures that do not resolve by
retrying. RFC-0862 moves to v1.6.0 for the same change.

**The substrate's fifth slice has landed (2026-11-29).** A snapshot installs into a
**live** reader (R13). Before it, a reader could be given a snapshot file and hold
it as a file: the rows never reached the reader's state, so the reader held neither
the snapshot nor the writer's state at its cut. The install puts the rows in exactly
as the apply puts them in, the reader's own table is not replaced by the segment's,
and every table of one set shares **one cut** — the cut the reader advertises
afterwards, never the writer's current LSN.

The other twelve requirements are wire-format and state-shape changes — the keyed
apply and the column mapping by name, the atomic batch, the session binding, the
authority check, the equivocation detection — and they are Phases 3 to 5 of
RFC-0978.

**The authority check is blocked on a shared rule, not on code.** R18 asks the
substrate to verify a signature over the row's signed bytes and to check the content
address against those bytes. The signed bytes are the record's canonical encoding
with the signature slot zeroed, and RFC-0957-A2 Rule R6 defines that convention on
the cipherocto side; the content address function is not named in RFC-0978 at all;
and the fork has no Ed25519. So the rule has to be pinned where both trees can read
it, and the fork's dependency on a signature primitive has to be settled, before
this requirement can be a substrate slice. Guessing at the encoding is worse than
waiting: a revocation whose address the fork computes differently is refused, and
that failure looks exactly like a forgery.

**What this means for the mission.** The vectors for the refusals can be written
against the substrate now; the vectors for the ordering, the contiguity and the
authority cannot, because the substrate does not yet have the state they assert.
The mission was deferred until RFC-0978 was Accepted, and it does not stop being
the proof.

RFC-0978 states what the substrate's apply path must do: twenty-eight requirements
that close thirty-nine defects, of which the ones no consumer can see are the worst
— a range served to a peer with a hole in it and no error, and a relayed row that
reaches memory before it reaches the log.

**This mission is the tree's side of that contract.** It is the proof that the
substrate meets the requirements, written from this side, over a real adapter and a
real registry file. It is not the substrate's implementation, and it does not change
the fork's code.

## RFC

RFC-0978 (Networking): The Replicated Apply Contract — what a peer must be able to
believe

## Dependencies

Missions that must be completed before this one:

- **The substrate must meet RFC-0978's requirements R1–R28** (**external** — the
  Stoolap fork, under its own RFC and mission process). The requirement is written
  down in this repository as RFC-0978; the fork's own process has not yet adopted it,
  so the requirement is unmet and this mission stays blocked on it.
- The registry's own file and the signed revocation record, so that the vectors that
  need a row with authority have one to work with: missions `0977` and `0977a`.

## Scope

### In Scope

- **The thirty-one vectors.** RFC-0978's §Test Vectors, run against a substrate that
  claims R1–R28, and each of them either passing or **marked as blocked** with the
  reason written in it.
- **The adapter API the vectors need.** The trait exposes no reader-state read and no
  writer-LSN accessor today, so "the reader holds the writer's state" cannot be
  asserted by any test until the trait gains them. That is R17, and it is the
  substrate's work — this mission states the API the vectors need and holds the
  vectors until it lands.
- **The text-keyed table.** The vectors are specified over a text-keyed table on
  purpose: over an `INTEGER PRIMARY KEY` table the physical row id _is_ the key, so a
  reader that installs the row at the row id passes every vector the contract was
  written to catch.
- **The fork's own inverted assertion.** `tests/l2_adapter_integration.rs` asserts
  that an apply to a reader that lacks the table succeeds. A conforming
  implementation of R9 fails that test, so the suite pins the defect. The vectors
  invert it.
- **The proof obligations of the registry side.** That a revocation the reader
  applies is one the reader can attribute, and that a row whose signature does not
  verify is kept but not attributed.

### Out of Scope

- **The substrate's implementation.** The apply path, the relay, the log writer and
  the error surface are the fork's code, and the fork owns their design. This
  mission writes the proof, not the fix.
- **The fork's own RFC process.** RFC-0978 is this tree's statement of the
  requirement; the fork's adoption of it is the fork's business, and Rule S9 holds
  the missions back until it happens.
- **The wallet tree's own tests.** The wallet's specs are the other side of this.
- **The fleet-scale measurement.** The convergence target is RFC-0957-A1's inherited
  metric; the tree has no fleet to measure it on.

## Acceptance Criteria

- [x] The trait exposes a reader-state read and a writer-LSN accessor, so that a
      vector can assert what the reader holds.
- [x] A writer commits ten rows into a text-keyed table and a reader applies the
      range: the reader's **contents**, looked up **by key**, equal the writer's, and
      the reader's watermark is the writer's ordering key.
- [x] The same range applied twice leaves the state unchanged and the watermark
      unmoved.
- [x] An older post-image applied after a newer one is refused, and the newer row
      stands.
- [x] A replicated row whose key holds a local row does not overwrite it.
- [x] A replicated row for a table the reader lacks is reported, the range **aborts**
      there, and the watermark does not advance.
- [x] A replicated row whose payload does not decode is reported, and the watermark
      does not advance.
- [x] A replicated delete of a row the reader wrote is refused, and a replicated
      delete on an append-only table is refused.
- [x] A replicated `CreateTable` with a matching schema leaves the reader's rows
      alone, and one with a different schema is reported as a drift.
- [x] A byte of the entry's header flipped fails the integrity check, and the entry
      is refused.
- [x] A snapshot installed into a live reader sets the watermark to the snapshot's
      cut, and the gap after the cut is re-requestable. **Proved over the trait**:
      the segments travel as bytes, the cut is named, and the reader's watermark
      afterwards is that cut.
- [x] The reader's own local rows and the peer's rows coexist without colliding.
- [x] An entry at or below the applied watermark with different content is reported
      as a regression, and the watermark does not move.
- [x] The reader applies entries 1 to 10 and then 12 to 20: the watermark stops at
      10, the hole is recorded, and the reader does not claim to hold 20.
- [x] A batch whose third entry names a table the reader lacks applies the first
      two, reports the third, sits the watermark at the boundary, and reports a
      **distinguishable** cause.
- [x] Two different entries for one writer and one ordering key are reported as
      equivocation, and neither is applied. **Executed against R20's rule**: the
      reader keeps the first entry and refuses the second. The vector's own
      wording says "neither is applied", and R20 says the reader keeps the first
      — R20 governs, and the disagreement is written down in the test.
- [x] A row whose revoker's signature does not verify is kept but not attributed,
      and is not applied as though it were.
- [x] A row whose content address does not match its bytes is refused.
- [x] The reader restarts and its watermark is the one it had, not zero.
      **Proved end to end**: the watermark is rebuilt from the reader's own log,
      and the peer's rows survive the restart with it.
- [x] The writer is rotated and the new writer's first entry is applied, not refused
      as a regression.
- [x] A peer whose table has a column the reader's does not is refused or mapped by
      name, and never mapped by position.
- [x] A replicated table named `../../somewhere/else` is refused as an invalid
      identifier, and no directory is created outside the database's own.
- [x] The reader joined the writer's stream at key 500 with nothing attesting the
      opening: the reader does **not** report that it holds the writer's state there,
      the keys below the opening are named as missing, and the watermark after key
      501 is 501. **R23's first half.**
- [x] The writer published where its run starts, and the reader took that point: the
      opening is **attested**, the reader reports that it holds the writer's state,
      and the keys below the opening are the writer's retired history, not the
      reader's holes. **R23's second half.**
- [x] The writer published where its run starts, and the run carries a delete for a
      row the reader never held: the delete can **never** be applied, the position is
      consumed, the refusal has a cause of its own, and the run is not held open.
      **R27's first half.**
- [x] The reader joined the run at a key nothing attested, and the run carries the
      same delete: the delete may still be applied, the position is a hole, it is
      asked for again, and the watermark stays below it. **R27's second half.**
- [x] The writer truncated its log and published the new floor, and the entry for the
      retired position arrives: the entry cannot be **verified**, the refusal has a
      cause of its own, the entry is not applied, and the reader's state does not
      move. **R26's first half.**
- [x] The reader restarts, and a different entry arrives for a position it had
      applied: the position's identity survived the restart, the entry is reported as
      an **equivocation**, and neither is applied. **R26's second half.**
- [x] Another peer sends an entry under a writer epoch the first peer established:
      the entry is refused, the refusal has a cause of its own, and the reader's
      state does not move. **R24's first half.**
- [x] The same entry arrives from another peer — a **relay** of the same writer's
      entries: it is allowed, because the relay carries the same content and the
      reader's own record of the applied position says so. **R24's second half.**
- [x] Every vector that the substrate does not yet meet is **marked as blocked** with
      the requirement it is blocked on written in it.
- [x] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass. **Verified on remote CI** (the CI and Rust CI workflows at
      `8e58d793`): the workspace suite and the clippy gate are green. The
      workspace suite is not run locally, by the standing rule.
- [x] `scripts/run-local-checks.sh` passes, and the touched files are prettier clean.
      **Nine passed, zero failed**, and `validate_cites.sh` was not run, by the
      standing rule.

### Type Coverage

This mission implements **no new type**. It is the proof obligation over RFC-0978's
types, which the substrate owns:

| RFC Type           | Implemented By |
| ------------------ | -------------- |
| `RowKey`           | the substrate  |
| `WriterLsn`        | the substrate  |
| `WriterEpoch`      | the substrate  |
| `ReplicationState` | the substrate  |
| `ReplicationGap`   | the substrate  |
| `ContentAddress`   | the substrate  |

## Implementation Guide

RFC-0978's §Test Vectors is the list, and the mission's own acceptance criteria are
the same list in the same order. Two things about it are worth carrying into the
implementation rather than discovering there:

**A blocked test is a fact, not a failure.** Where the substrate does not yet meet a
requirement, the honest thing is a test that says it is blocked and why, rather than
one that is quietly deleted or that passes because the case was never reached. The
mission `0977b` uses that convention for the same substrate, and this mission uses
it for the same reason.

**The vectors must be written over a text key.** This is not a detail. Over an
`INTEGER PRIMARY KEY` table the physical row id _is_ the key, so a reader that
installs the row at the row id — which is what the substrate does today — passes
every vector the contract was written to catch. A vector that passes against the
broken implementation pins the defect, and the fork's suite already contains one.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**This mission is the tree learning whether the substrate landed.** RFC-0977's Rule
S9 makes the other missions wait for the substrate, and this is where that wait ends
or does not. A requirement that is stated and never verified is an assumption, and
the tree's own §Implicit Assumptions Audit exists to catch exactly that.

**The fork's own suite is not the witness.** It asserts that an apply returns `Ok`,
that bad magic returns `DecryptionFailed`, that a closed engine returns
`BackendNotReady`, and that the table id mapping is deterministic. Three of those
four assert the behaviour the contract calls a defect. The witness is this mission's
vectors, and they are deliberately harder than the fork's suite.
