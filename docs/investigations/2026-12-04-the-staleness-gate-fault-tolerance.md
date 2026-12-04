---
name: 2026-12-04-the-staleness-gate-fault-tolerance
description: "The fault-tolerance analysis behind mission 0977c's two open decisions: how a peer that is behind the writer answers a lookup, and where the writer's advertised watermark is written down. It covers crash consistency, writer election and epoch rotation, forged advertisements, and what is provable enough to slash."
metadata:
  node_type: investigation
  type: analysis
  created: 2026-12-04T00:00:00.000Z
  v: "1.0"
---

# Investigation: the staleness gate under fault tolerance

> **Scope.** Mission `0977c` left two decisions to its claimant: whether a peer
> that is behind the writer **refuses** or **marks** the answer, and where the
> writer's **advertised watermark** is written down. This document analyses both
> under fault tolerance — crash, restart, writer rotation and election, forged
> advertisements, and slashing — and recommends an answer to each. It changes
> no code and no RFC; it is the input to the mission's decisions.

## 1. What the gate compares, and what the code actually carries

The gate is a comparison between two numbers in the **writer's** number space:

- the **tracked** writer-LSN — what this node has applied of that writer, which
  `DatabaseSyncAdapter::held_writer_state` answers and which the substrate
  persists (RFC-0978's R14 and R17);
- the **advertised** watermark — where the writer says it is, which the protocol
  carries in the WAL tail chunk's `to_lsn` and the summary's `lsn_watermark`.

A peer whose tracked number is behind the advertised one must not answer a
lookup as authoritative (RFC-0977's Rule F7), because a revocation it has not
yet applied would be served as an active capability.

Four facts about the wire shape decide everything that follows. They are read
off the current tree, not assumed.

| Fact                                                                                                    | Where                       | Consequence                                                                                                                              |
| ------------------------------------------------------------------------------------------------------- | --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `WalTailChunk` carries `from_lsn`, `to_lsn`, `writer_epoch`, `is_last` in **plaintext**                 | `octo-sync/src/envelope.rs` | The chunk's advertisement is an **unauthenticated claim** by whoever delivered it                                                        |
| `SummaryResponse.writer_lsn` sits **outside** every HMAC                                                | `octo-sync/src/envelope.rs` | The field named "the writer's current LSN" is unauthenticated too                                                                        |
| `SyncSummary.lsn_watermark` **is** inside the MAC body, but **nothing verifies a received summary**     | `octo-sync/src/summary.rs`  | `verify_hmac` has no caller on any receive path, so the MAC is not applied in practice — and `SyncError::FakeSummary` is unreachable     |
| The summary MAC is keyed with the **mission-wide** transport key, and `node_id` is appended as **data** | `octo-sync/src/keyring.rs`  | Any node holding the mission key can produce a valid summary for any node id and any watermark. Mission membership is forgery capability |
| A writer rotation **resets** the number space — the next writer starts again at one                     | `octo-sync/src/types.rs`    | Comparing across epochs is meaningless; the comparison must be epoch-scoped on both sides                                                |

The entries inside a chunk are a different matter: the substrate verifies them
cryptographically and refuses what does not verify (RFC-0978's R11 and R15). The
**entries** are authenticated; the **position the chunk claims** is not.

That asymmetry is the first design constraint, and it is sharper than "some fields
are unauthenticated":

> **An advertisement is an untrusted hint, not a proof.** The fields that carry it
> are plaintext, and the one field inside a MAC is inside a MAC that no receive path
> applies and that any mission member could forge. The only forge-proof facts a node
> holds are the ones the **substrate** verified: the entries it applied, the cut they
> reach, and whether that hold is a state or a torn cut.

So the gate may be driven **downward** by an advertisement — it can make an answer
less authoritative — but it may never be driven into a **denial** by one.

## 2. Decision 1 — refuse, or mark

### 2.1 What each option buys and costs

| Dimension                   | Refuse (fail-closed)                                                                       | Mark (answer plus a freshness verdict)                                                   |
| --------------------------- | ------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------- |
| A revoked capability        | Never served                                                                               | Served, but never as authoritative                                                       |
| A careless caller           | Safe by construction                                                                       | No better than today: a caller that ignores the verdict is exactly as wrong as it is now |
| An honest node catching up  | Every lookup fails until it is level — including the ordinary seconds after a restart      | Lookups continue, flagged                                                                |
| A forged or inflated advert | **Total outage**: one peer claiming a huge watermark silences the node's whole answer path | Degradation: answers are flagged stale, nothing is denied                                |
| A dead writer               | Permanent outage — nothing can ever close the gap                                          | Answers stay flagged until the advertisement is retired                                  |
| Blast radius                | `lookup_active`'s behaviour changes for every caller and implementor                       | Additive: a new method, the old one untouched                                            |
| What the caller must do     | Distinguish the refusal from a storage failure, and deny rather than fail open             | Read the verdict and decide whether to ask someone else                                  |

### 2.2 The asymmetry that decides it

The asset being protected is a **revocation**: a capability that was withdrawn
must not be served as active. Refusing protects it unconditionally, which is why
it is the instinctive answer. But refusing also converts an **unauthenticated
claim into an availability primitive**. With today's wire shape, a single peer
that delivers a chunk whose `to_lsn` is `u64::MAX` — a field no MAC covers —
would make a refusing node deny every lookup forever. The attacker does not need
to break anything; they need to be one peer the node listens to.

Marking has the mirror weakness: it protects availability and leaves the
security gain to the caller's discipline. A caller that ignores the verdict is
no safer than it is today — but it is also **no less safe**, and no attacker can
turn the gate into an outage.

So the choice is not "secure or available". It is: **which failure does the tree
tolerate — a stale answer that is labelled, or a denial that an attacker can
trigger at will?**

§1 sharpens the question further. Since an advertisement is an untrusted hint, a
refusal may not be driven by one **at all** — not even after receive-path
verification is built, because the MAC is keyed with the mission-wide key. The
refusal needs a trigger the attacker cannot reach, and the substrate already
provides one: `held_writer_state` answers `holds_state`, and `holds_state ==
false` means the reader's state is **torn** — a cut below a hole plus a fragment
above it. That is a verified local fact, it is not forgeable by any peer, and a
node holding a torn state must not answer as authoritative whatever anybody
advertises.

### 2.3 Recommendation

**Mark on the advertisement; refuse only on a forge-proof local fact.** Concretely:

1. A **new** method returns the record together with a freshness verdict:
   `Authoritative`, `Stale` (behind, with both numbers), `Torn` (the node's own
   hold is not a state), or `Unknown` (cannot compare). The existing
   `lookup_active` keeps its signature.
2. `lookup_active` — the path every existing caller already uses — **refuses
   when the node's hold is torn**, with a new `RegistryError` variant that is
   distinguishable from a storage failure. A torn hold is the substrate's own
   verified statement that this node's state is not a state, so the refusal
   carries no attacker-reachable trigger. The tree is pre-production and owes no
   compatibility, so the default path should be the safe one.
3. The **advertisement** can only ever degrade an answer — to `Stale`, or to
   `Unknown` when it has expired — and can never deny one. A stale verdict is a
   label, not a refusal.

The ordering is the whole point. Fail-closed where the trigger is forge-proof;
fail-open-and-labelled where it is not. A refusal driven by an advertisement
would ship an outage primitive that any mission member could pull.

## 3. Decision 2 — where the advertisement is written down

### 3.1 The durability-ordering argument

The gate compares two numbers, and the comparison is only as sound as the
**joint** durability of the two. Consider a crash between two independent
stores:

| After the crash                   | The gate concludes                | Direction                                              |
| --------------------------------- | --------------------------------- | ------------------------------------------------------ |
| Advertisement survived, hold lost | Behind                            | Safe — it under-claims authority                       |
| Hold survived, advertisement lost | Cannot compare → answers as today | **Unsafe** — it serves a stale answer as authoritative |

The second row is the one that matters, and it is the row a **tree-side file
next to the substrate's own state** produces by construction: two stores, no
atomic commit between them, and an fsync ordering that no protocol in the tree
defines. A file written by `octo-sync` and a hold written by the substrate can
land in either order across a power loss.

The mission's own acceptance criterion — a node that restarts still knows where
the writer said it was — is therefore not sufficient on its own.

But look at what makes the second row unsafe: it is unsafe **only because
"never seen" is allowed to answer authoritatively while "seen and lost" is not**.
If `Unknown` is never authoritative — and §2.3 makes it a verdict no caller may
present as authority — then losing the advertisement is **safe**: it degrades to
`Unknown`, and it never upgrades to authoritative. The unsafe row disappears, and
with it the requirement that the two numbers be durable together.

What remains is much smaller: the node must durably remember **that** it saw an
advertisement for an epoch, so that a restart does not silently promote it back
to the never-seen state. The watermark's **value** may be volatile; the node
re-learns it from the next chunk or summary, and until it does it answers
`Unknown`.

### 3.2 The three options

| Option                                                          | Durability story                                                                                         | Cost                                                                                         |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| **A. Tree-side store in `octo-sync`, keyed by writer epoch**    | A second store; ordering against the substrate's own durability is undefined                             | No fork change, no pin bump; a parallel durability mechanism                                 |
| **B. New optional adapter methods, persisted by the substrate** | One store, one recovery, one crash boundary — the same place floors and owners already live              | Fork change, `Cargo.lock` pin bump, a fork CI round                                          |
| **C. A table in the registry's own database**                   | Durable, but in a third store with its own migration catalog, and it puts protocol state in the registry | Couples `octo-sync` to `octo-ident-storage`; the registry's rows travel over the row channel |

Option C has a specific defect beyond coupling: the holder registry's rows are
**replicated** — they travel over the row channel. An advertisement written
there would travel to peers as if it were registry state, and a peer receiving
it would be reading one node's claim about a writer as if it were the writer's
own. The advertisement is a fact about **this node's** sync session, not a row
of the registry.

### 3.3 Recommendation

**Option A — a tree-side store in `octo-sync`, keyed by writer epoch — holding a
per-epoch "advertisement seen" marker and the latest value.** The reasons, in
order:

1. Only the marker needs to be durable (§3.1). The value may be volatile, because
   `Unknown` is never authoritative and a lost value degrades rather than
   promotes.
2. It needs no fork change, no `Cargo.lock` pin bump and no fork CI round. The
   earlier recommendation — persisting the value in the substrate — bought a
   property the design does not need, and the review reversed it.
3. It keeps the substrate out of a fact that is not the substrate's: what a peer
   _said_ is a session fact, and the substrate's own state is what the substrate
   verified.

The rules that make it safe:

- the marker is written and fsynced **before** any answer depends on it;
- a restart that finds a marker but no value answers `Unknown`, never
  authoritative;
- the store is versioned by epoch and pruned to the epochs the node tracks;
- the value is written **after** the entries it refers to are durable, so a crash
  cannot leave a value ahead of the hold it will be compared against.

The cost, stated plainly: a restarted node does not know _where_ the writer said
it was until the next advertisement arrives, so it answers `Unknown` for that
window. The mission's criterion is rewritten accordingly (§8).

## 4. Fault tolerance: the failure modes the gate must survive

### 4.1 The gate's states

```mermaid
stateDiagram-v2
    [*] --> Unknown: no advertisement for the epoch
    Unknown --> Authoritative: advertisement seen, hold level or ahead
    Unknown --> Stale: advertisement seen, hold behind
    Unknown --> Torn: the hold is not a state
    Stale --> Authoritative: hold reaches the advertisement
    Authoritative --> Stale: a higher advertisement arrives
    Authoritative --> Torn: the hold stops being a state
    Stale --> Torn: the hold stops being a state
    Stale --> Unknown: the advertisement expires
    Authoritative --> Unknown: the advertisement expires
    Torn --> Unknown: the hole is filled and the hold is a state again
    Unknown --> [*]: the epoch is retired by an observed rotation
```

Four states, not two. The mission's criteria name the two the **gate** acts on
— behind, and level — and assume everything else answers as it does today. The
other two exist because "never seen", "seen and lost" and "holding a torn state"
are different facts, and §3.1 shows the second must not be served as
authoritative while §2.3 shows the third must not be served at all.

Two transitions carry the design's weight:

- **Expiry degrades to `Unknown`.** It never returns the node to the never-seen
  state, because a peer that advertises once and then waits out the expiry would
  otherwise promote the node back to authoritative.
- **Only an observed epoch rotation retires an epoch.** A rotation is a new
  number space, so the old epoch's verdicts stop meaning anything.

### 4.2 The failure modes

| #   | Failure                                              | What the gate must do                                                                                                                                         | Why                                                                                                                                       |
| --- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Node crashes between the two stores                  | The **marker** survives; the value may be lost, which degrades to `Unknown` (§3.1)                                                                            | The unsafe direction is a lost value treated as authoritative, and `Unknown` is never authoritative                                       |
| F2  | Torn or partial write of the marker or the value     | Atomic record — write-then-fsync-then-rename; a torn value is dropped and the node answers `Unknown`                                                          | A half-written watermark is a wrong number, not a missing one                                                                             |
| F3  | Advertisement regresses within an epoch              | Refuse the regression; keep the higher one; treat as the existing LSN-regression misbehaviour                                                                 | A writer's log does not shrink within an epoch; a lower number is either a bug or a lie                                                   |
| F4  | A new writer is elected (new epoch)                  | Compare only within an epoch; retire the old epoch's advertisement; a hold of epoch E is **behind** epoch E' > E                                              | A rotation resets the number space, so an old hold is not "level" with a new writer                                                       |
| F5  | The writer dies and no successor is elected          | The advertisement **expires** with the owning peer's session liveness; expiry moves the gate to `Unknown`, never back to the never-seen state                 | Otherwise the node is degraded forever — and an attacker could advertise once and wait out the expiry to promote it back to authoritative |
| F6  | A peer inflates `to_lsn` (unauthenticated)           | It can only **degrade** the answer, never deny it (§2.3); bind it to the peer that established the writer                                                     | §1 — the chunk's position is a claim anyone delivering it can set                                                                         |
| F7  | A relay tampers with the advertisement               | Same as F6; the owner binding (R19/R24) makes the delivering peer accountable, not the writer                                                                 | The relay is the party that lied, and it is the party the reader can name                                                                 |
| F8  | An attacker advertises `u64::MAX`                    | The ask is bounded: once per epoch per peer, rate-limited, range-capped; a peer that cannot serve what it advertised loses the advertisement and is evidenced | Removes the DoS lever that §2.2 is about — an unbounded ask would be a second one                                                         |
| F9  | The node restarts with a marker but no value         | `Unknown`, not authoritative                                                                                                                                  | §3.1 — a lost value degrades; it never promotes                                                                                           |
| F10 | Two writers in one epoch (split brain)               | The substrate's equivocation refusal (R20) decides the rows; the gate keeps **no independent advertisement policy** — it records what it was told             | Taking the highest advertisement would reward an equivocator who inflates                                                                 |
| F11 | The advertisement map grows with epochs a peer names | Bound it: only epochs the node tracks, and only from the peer that owns them                                                                                  | The precedent is RFC-0978's R23 — a start for an untracked writer is refused, not stored                                                  |
| F12 | A peer serves an authoritative answer while behind   | Out of this node's control; it is the **peer's** Rule F7 violation, detectable only by a caller that cross-checks                                             | See §6 — it is not provable enough to slash in the first cut                                                                              |
| F13 | The node's hold is **torn** (`holds_state == false`) | Refuse an authoritative answer; this is the one forge-proof trigger (§2.3)                                                                                    | A torn state is the substrate's own verified statement that this node's state is not a state                                              |
| F14 | The advertisement expires while the peer stays alive | `Unknown`, and it stays `Unknown` — expiry never restores the never-seen state                                                                                | Otherwise advertise-once-then-wait promotes a behind node back to authoritative                                                           |
| F15 | A mission member forges a summary MAC                | The MAC bounds outsiders, not members (§1); the gate treats the watermark as a hint either way                                                                | The key is mission-wide and `node_id` is data, so any member can produce a valid summary for any node                                     |

### 4.3 What F5 costs, stated plainly

Expiry is the one place where the honest answer is uncomfortable. If the writer
is gone, the node cannot catch up, and there is no authority left to be behind.
The options are: refuse forever (an outage that outlives the writer), or serve
answers that are known to be possibly stale. The third state is what makes this
survivable: after expiry the answer is **`Unknown`, and `Unknown` is not
`Authoritative`** — a caller that needs authority asks someone else, and a
caller that merely needs the record still gets it, labelled.

That is a change to the mission's criterion "a node that has never seen the
writer's advertisement answers as it does today". It should be split: **never
seen** answers as today; **seen and retired** answers as `Unknown`.

## 5. Election, rotation, and what a new writer means for the gate

The tree already elects writers: RFC-0862's writer election gives a
`WriterIdentity { writer_node_id, mission_id, term, elected_at_hlc, shard_key }`,
a seven-state lifecycle, a lease window, a suspect threshold, and a
governance-attested force-relinquish. The gate inherits all of it.

| Election event                   | Gate consequence                                                                                                      |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| A new term begins                | A new epoch. The old advertisement is retired; the gate compares nothing across the boundary                          |
| The writer is `Suspect`          | The advertisement is still evidence; the owner peer's session liveness is what expires it (§4.2 F5)                   |
| `CampaignTimeout` — no successor | The advertisement expires; the gate returns to `Unknown`; nothing is denied                                           |
| Force-relinquish by governance   | The relinquishing writer must stop advertising; an advertisement that survives its writer is dropped on the next term |
| A higher epoch is observed       | Epoch-scoped comparison means the node is **behind** until it applies the new writer's run — which is correct         |

Two gaps the mission should record rather than paper over:

1. **The election's `term` and the sync layer's `WriterEpoch` are not the same
   number, and the gate does not need them to be.** There is no conversion
   between them anywhere in `octo-sync`. The resolution is that the gate compares
   in the **substrate's** epoch space — the applied entries carry
   `writer_epoch`, and the substrate keys its per-writer state by it — and it
   observes a rotation as a new epoch in what it applied. The election's term is
   not the gate's business, and nothing in the gate should read it.
2. **A new writer must inherit the revocation log.** If a successor started an
   empty registry, the gate would correctly call every node behind while the
   successor served revoked capabilities as active — the gate cannot fix that,
   and must not be read as fixing it.

## 6. Slashing: what is provable, and what is not

The tree has five sync-peer slash codes: corrupted WAL entry, fake summary, LSN
regression, rate-limit violation, and equivocation, bridged to the network
layer's slash envelope. The gate raises the question of which new behaviours
are provable enough to slash.

| Behaviour                                                   | Provable?                                                                                                                                                     | Disposition                                                                                                                          |
| ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| An advertisement whose HMAC does not verify                 | Yes — `SyncSummary::verify_hmac`                                                                                                                              | Existing `SyncFakeSummary` (0x0021)                                                                                                  |
| An advertisement that regresses within an epoch             | Yes — the reader holds the previous one                                                                                                                       | Existing `SyncLsnRegression` (0x0022)                                                                                                |
| Two different entries at one position                       | Yes — the substrate refuses the second                                                                                                                        | Existing `SyncEquivocation` (0x0024)                                                                                                 |
| **An advertisement the peer cannot serve**                  | Yes — the reader asks for the tail up to it and the peer cannot produce it                                                                                    | **New class.** It is not a bad HMAC, not a regression, not an equivocation; it is a claim about the future that the peer cannot back |
| A forged epoch — a peer claiming a writer it does not serve | Yes — the owner binding refuses it (R19/R24)                                                                                                                  | Map the existing peer-binding refusal; decide separately whether it earns a code                                                     |
| A peer answering authoritatively while behind               | **No** — the evidence is the peer's own statement plus a caller's cross-check, and an honest peer cannot be distinguished from a lying one by one observation | Not slashable in the first cut. Record it as a known gap                                                                             |

**Two constraints the code imposes on any new code.**

- `SyncSlash::from_sync_error` maps **four** errors to slash codes — corrupted
  entry, fake summary, LSN regression, equivocation — and returns `None` for
  everything else, including RFC-0978's R24 and R26 refusals. So a peer that
  binds an epoch it did not establish, or serves a position below the reader's
  floor, is **not slashed today**, and the gate must not assume it is.
- The regression evidence is **truncated**: `SyncSlash.sub_code` packs the
  expected and actual positions into sixteen bits each. A regression above
  65 535 cannot be evidenced in that slot. Any new code must carry the epoch and
  the full position rather than a truncated pair, or a third party cannot check
  the claim.

**Anti-framing rules.** A slash must never be reachable by an attacker's
manipulation of an honest peer:

- the slash names the peer that **delivered** the advertisement — the owner
  binding — never the writer behind it;
- a reader's own failure (a lost hold, a restart, a dropped session) is never
  evidence against a peer;
- an advertisement that is merely **ahead** of the reader is not misbehaviour —
  that is what an advertisement is;
- the evidence carried in the slash envelope must be the advertisement itself and
  the failed request, so a third party can check it.

## 7. The invariants the implementation must obey

1. The comparison is **epoch-scoped on both sides**, in the **substrate's** epoch
   space. A hold of epoch E is never compared with an advertisement of epoch E'.
2. An advertisement can only **degrade** an answer. It never produces a denial.
3. A **torn hold** — `holds_state == false` — refuses an authoritative answer.
   This is the only refusal trigger, and it is forge-proof.
4. An advertisement is recorded only from the peer that **established** the
   writer, and is **monotonic within an epoch**; a regression is refused.
5. The per-epoch **"advertisement seen" marker** is durable; the watermark's
   **value** may be volatile, and a lost value is `Unknown`.
6. `Unknown` is never authoritative, and no caller may present it as such.
7. **Expiry degrades to `Unknown`** and never restores the never-seen state; only
   an observed **epoch rotation** retires an epoch.
8. The advertisement map is **bounded** to epochs the node tracks.
9. The gate keeps **no independent advertisement policy** across an equivocation;
   the substrate's refusal decides the rows.
10. Verifying an advertisement by asking is **bounded**: once per epoch per peer,
    rate-limited, range-capped — and a failure drops the advertisement.
11. Nothing in the gate changes what the substrate applies. The gate is an
    answer-path gate; it is not a second apply policy.

## 8. What this changes in the mission

- The persistence criterion is **rewritten**: a node that restarts still knows
  **that** the writer advertised for that epoch, and re-learns **where** from the
  next advertisement; until it does, it answers `Unknown`. A lost value degrades;
  it never promotes.
- The criterion "a peer that has never seen the writer's advertisement answers as
  it does today" is split into **never seen** (answers as today) and **seen and
  expired** (`Unknown`, not authoritative).
- A new criterion: a **torn hold** refuses an authoritative answer, and it is the
  only refusal trigger.
- A new criterion: an advertisement can only degrade an answer, never deny one.
- A new criterion: `Unknown` is a distinguishable verdict that no caller may
  present as authoritative.
- A new criterion: the gate compares in the substrate's epoch space and reads
  nothing from the election's term.
- The mission's "where it is written down is this mission's decision" is answered
  by §3.3: a tree-side store in `octo-sync` holding a per-epoch marker and the
  latest value — **no fork change, no pin bump**.
- The refusal in `lookup_active` is a deliberate behaviour change for every
  implementor, not a side effect. The tree is pre-production and owes no
  compatibility; the decision is recorded so it is not mistaken for an accident.

## 9. Out of scope

- Multi-writer registries. The model has one writer (RFC-0977's Future Work F3);
  the gate is written per epoch so that it does not preclude more.
- The fork's apply semantics, which are the fork's own and are met.
- Election itself, which RFC-0862 owns. The gate consumes its outcomes.
- A convergence metric over a fleet the tree does not have.
- Any change to what a caller does with a verdict. The gate's contract ends at
  making the three verdicts distinguishable.

## 10. Adversarial review

The review rounds, their lenses, findings and dispositions are recorded in a
review artifact, `docs/reviews/2026-12-04-staleness-gate-adversarial-review.md`.
This repository does not commit review scratchpads, so that file is local to the
machine that produced it; the findings that changed this analysis are folded into
the sections above, and §8 names what they changed.

**The review was not independent.** All six lens reviewers were to be separate
agents; all six terminated on the platform's token limit before producing findings,
so the rounds were run by this analysis's own author. A second independent pass is
still owed, and the severities in the artifact are one reviewer's.
