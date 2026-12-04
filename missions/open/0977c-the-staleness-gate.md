---
name: 0977c-the-staleness-gate
description: "A peer that has fallen behind the writer answers a lookup with what it holds, and what it holds may be older than the revocation. The reader tracks the writer's LSN and the writer advertises its watermark, and the two are comparable — so a peer can say it is behind. Until it says so, the answer is served as authoritative and a revoked capability is served as active."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-04T00:00:00.000Z
  v: "1.0"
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

**The two decisions this mission left open are taken (2026-12-04)**, on the
fault-tolerance analysis in
[`docs/investigations/2026-12-04-the-staleness-gate-fault-tolerance.md`](../../docs/investigations/2026-12-04-the-staleness-gate-fault-tolerance.md)
and its adversarial review in
[`docs/reviews/2026-12-04-staleness-gate-adversarial-review.md`](../../docs/reviews/2026-12-04-staleness-gate-adversarial-review.md):

- **A stale answer is marked, and the advertisement can only ever degrade an
  answer — never deny one.** The fields that carry the advertisement are plaintext,
  and the one inside a MAC is inside a MAC that no receive path applies and that any
  mission member could forge, so a refusal driven by an advertisement would be an
  outage any member could trigger.
- **The refusal trigger is a torn hold.** `held_writer_state` answers
  `holds_state`, and `holds_state == false` is the substrate's own verified
  statement that this node's state is not a state. It is forge-proof, and it is the
  only condition that refuses an authoritative answer.
- **The advertisement is written down in `octo-sync`, not in the substrate.** Only a
  per-epoch "advertisement seen" marker has to be durable: `Unknown` is never
  authoritative, so a lost value degrades and never promotes. There is no fork
  change and no pin bump.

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

**The two numbers are comparable, and that is the whole design.** The tracked
writer-LSN is in the writer's number space — the reader's watermark over the writer's
keys — and the advertised watermark is in the same number space. The gate is a
comparison between them, and Rule F7 says what the answer must be when the first is
behind the second: the peer either refuses or marks the answer stale.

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

Missions that build on this one:

- None. This is the last of RFC-0977's phases.

## Scope

### In Scope

- **The advertised watermark's tracking and persistence.** The peer holds, per writer,
  where the **writer** says it is — from the WAL tail chunk's `to_lsn` and the
  summary's `lsn_watermark` — and keeps it across a restart. It is written down in a
  tree-side store in `octo-sync`, keyed by writer epoch: a durable per-epoch
  "advertisement seen" marker, and the latest value, which may be volatile.
- **The staleness gate.** A peer whose tracked writer-LSN is behind the writer's
  advertised watermark does not answer `lookup_active` as authoritative. It **marks**
  the answer stale — a refusal on an advertisement would be an outage any mission
  member could trigger — and it **refuses** only when its own hold is torn. Either
  way the answer is a **distinguishable one**: a caller must be able to tell a stale
  answer from an authoritative one, because the caller decides whether to ask someone
  else.
- **The two answers' plumbing.** Where the tracked writer-LSN is read from, where the
  advertised watermark is held, and how the comparison reaches the answer path.
- **The proof.** The gate is stated as a rule, so it is proved as one: a peer that is
  behind refuses or marks; a peer that is level answers.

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

- [ ] The writer's advertisement **survives a restart** as a durable per-epoch
      marker: a node that restarts still knows **that** the writer advertised for that
      epoch, re-learns **where** from the next advertisement, and answers `Unknown`
      until it does. A lost value degrades; it never promotes.
- [ ] The writer's **advertised** watermark is taken from the **protocol's own
      fields** — the WAL tail chunk's `to_lsn` and the summary's `lsn_watermark` — and
      not from the adapter's local LSN counter, which counts this node's own writes
      and is neither number.
- [ ] A peer whose tracked writer-LSN is behind the writer's advertised watermark
      **does not answer `lookup_active` as authoritative**: it marks the answer stale.
- [ ] The advertisement can only **degrade** an answer, never deny one, and a **torn
      hold** — `holds_state == false` — is the only condition that refuses an
      authoritative answer.
- [ ] `Unknown` is a distinguishable verdict, and no caller presents it as
      authoritative.
- [ ] The comparison is in the **substrate's** epoch space, and reads nothing from the
      election's term.
- [ ] The stale answer is **distinguishable** from an authoritative one, and the
      caller can act on the difference.
- [ ] A peer that is level with the writer's advertised watermark answers
      `lookup_active` as authoritative, and says so.
- [ ] The comparison is in the **writer's** number space on both sides, and the two
      numbers cannot be confused with the node's own LSN.
- [ ] The gate is **not** a blanket refusal: a node with no writer, or a node that has
      never seen the writer's advertisement, answers as it does today — the gate
      speaks only when it can compare.
- [ ] An advertisement that **expires** with its session degrades the answer to
      `Unknown` and never restores the never-seen state; only an observed **epoch
      rotation** retires an epoch.
- [ ] Every vector that the substrate does not yet meet is **marked as blocked** with
      the requirement it is blocked on written in it.

## Type Coverage

| RFC Type       | Implemented By | Notes                                                   |
| -------------- | -------------- | ------------------------------------------------------- |
| `Staleness`    | This mission   | the tracked watermark, the advertised one, and the gate |
| `LookupAnswer` | This mission   | the answer, and whether it is authoritative             |

No RFC type is unaccounted for.

## Implementation Guide

RFC-0977's §Algorithms is the specification. The mechanics of the binding are in the
tree:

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

The adversarial review that produced these decisions was run by the analysis's own
author: all six independent lens reviewers terminated on the platform's token limit
before producing findings. A second independent pass is still owed, and the decisions
above should be re-attacked by someone who did not write them. Two things are named
as implementation preconditions rather than settled facts: whether any quota-router
caller of `lookup_active` fails open on an error, and receive-path verification of a
summary, which does not exist today.
