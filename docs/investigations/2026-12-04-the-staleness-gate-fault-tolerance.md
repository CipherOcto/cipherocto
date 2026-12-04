---
name: 2026-12-04-the-staleness-gate-fault-tolerance
description: "The fault-tolerance analysis behind mission 0977c's decisions, revised after two independent adversarial passes. Both passes returned FAIL on the first design. This version states what the code actually carries, corrects the two decisions, and names what must change outside the mission — an RFC-0977 amendment and a number-space fix — before the gate can be built at all."
metadata:
  node_type: investigation
  type: analysis
  created: 2026-12-04T00:00:00.000Z
  v: "2.0"
---

# Investigation: the staleness gate under fault tolerance

> **Version 2 — after two independent adversarial passes, both of which returned
> FAIL on version 1.** Version 1 recommended marking on the advertisement,
> refusing on a torn hold, and a tree-side durable marker with a volatile value.
> Two independent reviewers found that the refusal trigger fires permanently on
> ordinary readers, that the advertisement can **promote** rather than degrade,
> that the rule the mission implements cannot be met on the path it names, and
> that a mission cannot narrow an Accepted RFC's MUST. This version corrects all
> four, and names the work that now sits **outside** the mission.
>
> **The review artifacts are local** (`docs/reviews/`), because this repository
> does not commit review scratchpads. The findings that changed this analysis are
> folded in below; §10 records the passes and what survived.

## 1. What the code actually carries

The gate compares two numbers in the **writer's** number space: the **tracked**
writer-LSN this node has applied, and the **advertised** watermark the writer
publishes. Version 1 assumed both were in that space. They are not, and that is
the finding that breaks the design.

| Fact                                                                                                                   | Where                                        | Consequence                                                                                            |
| ---------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| The summary's `lsn_watermark` is filled from `adapter.current_lsn()` — the node's **own** file LSN                     | `octo-sync/src/session.rs::build_summary`    | The only producer of the summary's watermark publishes the number Rule S10 explicitly excludes         |
| A **relay's** chunk `to_lsn` is that node's own `held_lsn`, not the writer's position                                  | `octo-sync/src/stream.rs` (the relay branch) | A relay advertises its own cut as the writer's watermark                                               |
| A node holding **nothing** of an epoch answers `to_lsn = from_lsn` — the requester's own number — with `is_last: true` | `octo-sync/src/stream.rs`                    | An advertisement can be whatever the asker chose                                                       |
| `is_last` is hardcoded `true` in every constructor                                                                     | `octo-sync/src/stream.rs`, `envelope.rs`     | It carries no information and cannot distinguish "the writer's tip" from "the end of what I can serve" |
| The writer's own run is served under **epoch 0**                                                                       | `octo-sync/src/stream.rs`                    | "Zero is never a writer's epoch", yet the writer's own run travels as epoch 0                          |
| `held_writer_state(own_epoch).held_lsn` is `own_writer_lsn()` — a **different counter** from the file LSN              | the pinned fork's `engine.rs`                | The tracked side is in writer-key space; the writer's own advertisement is in file-LSN space           |
| `held_writer_state` returns `None` for a writer never applied                                                          | `octo-sync/src/adapter.rs`                   | "Holds nothing" is neither torn, behind, nor level — the verdicts have no mapping for it               |
| `holds_state` is `is_contiguous(epoch) && opening_is_attested(epoch)`                                                  | the pinned fork's `applied_keys.rs`          | It is **not** a torn-state signal, and it is `false` for an ordinary caught-up reader                  |
| `note_writer_start` has **no production caller** anywhere in the tree                                                  | `octo-sync/src/adapter.rs`, tests only       | Nothing ever attests an opening, so `opening_is_attested` is false for every real reader               |
| `WalTailChunk.to_lsn` and `SummaryResponse.writer_lsn` are plaintext                                                   | `octo-sync/src/envelope.rs`                  | The advertisement is an unauthenticated claim                                                          |
| The summary MAC is keyed with the **mission-wide** transport key, `node_id` appended as data                           | `octo-sync/src/keyring.rs`                   | Any mission member can forge a valid summary for any node                                              |
| `SyncSummary::verify_hmac` has **no caller on any receive path**                                                       | `octo-sync/src/summary.rs`                   | Nothing verifies a received summary; `SyncFakeSummary` is unreachable                                  |
| The registry rows carry **no writer epoch**, and `lookup_active` takes none                                            | `crates/octo-ident-storage`                  | The answer path cannot say which epoch an answer depends on                                            |
| Every production registry is `open_in_memory()` and has **no adapter**                                                 | issuer node, wallet node                     | The gate is inert on every production path today                                                       |

Three of these are load-bearing, and they are stated here because version 1 got
them wrong:

1. **An advertisement can promote, not only degrade.** If the advertisement is in
   the wrong number space — the summary's own-counter watermark, a relay's own
   cut, an empty holder's echo of the requester's number — a node that is behind
   compares as **level** and answers authoritatively. Version 1's invariant "an
   advertisement can only degrade an answer" was false.
2. **`holds_state == false` is not a torn state.** It is the conjunction of
   contiguity and an attested opening, and nothing in the tree ever attests an
   opening. A fully caught-up, contiguous reader has `holds_state == false`
   **forever**. Version 1's sole refusal trigger would have been a permanent
   self-inflicted outage on every ordinary node.
3. **The rule cannot be met on the path it names.** Rule F7 says a behind peer
   MUST NOT answer `lookup_active` as authoritative. `lookup_active` returns
   `Result<Option<HolderRecord>, RegistryError>` — there is no channel in that
   signature to carry a mark, and no staleness variant in the error. An additive
   method that no existing caller calls does not satisfy the rule.

## 2. The two decisions, corrected

### 2.1 Refuse or mark

Version 1 chose "mark on the advertisement, refuse on a torn hold". Both halves
were wrong, for reasons only the code shows.

**There is no forge-proof refusal trigger available in the tree.** The torn
signal is `is_contiguous`, which the adapter does not expose — `held_writer_state`
returns only its conjunction with the attested-opening flag. A refusal therefore
needs either a fork change to split the flag, or a tree-side re-derivation from
`reader_row`, which is blocked for the half that matters: the revocation's
primary key is `event_id`, not the capability hash, and `reader_row`'s `Ok(None)`
is indistinguishable from "a revocation row I have not applied yet". Absence is
unobservable locally, which is the entire threat.

**So the first cut refuses nothing.** Every non-authoritative condition degrades
the answer, and the design's safety comes from making the verdict impossible to
ignore rather than from denying service.

### 2.2 How the verdict reaches the answer path

**Change `lookup_active`'s return type to carry the verdict.** Not an additive
method: the rule names `lookup_active`, and an additive method that nothing calls
is not a compliance argument. This is a clean break, which the tree permits and
which the pre-production rule was written for — and it is **tree-only**, because
the pinned fork does not implement `HolderRegistry` at all, so there is no pin
bump and no fork CI round.

The verdict type should live in `octo-protocol`, which both `octo-cap-macaroon`
and `octo-sync` already depend on. Putting it in `octo-cap-macaroon` would give a
Layer-B identity crate a sync-protocol concept — writer epochs, advertisements,
expiry — and putting it in `octo-sync` would make it unreachable for the other
five implementors.

The **wiring** is a gate object, not a crate edge: a small freshness-source trait
defined beside the verdict type, injected into `StoolapHolderRegistry` at
construction, implemented on the `octo-sync` side over the adapter and the
advertisement store. The registry stays ignorant of sync. This matters because
`octo-sync` is currently only a **dev-dependency** of `octo-ident-storage`, and
because no production registry has an adapter to ask.

### 2.3 Where the advertisement is written down

Version 1 recommended a durable per-epoch marker with a **volatile** value, on the
argument that `Unknown` is never authoritative so a lost value cannot promote.

That argument was wrong in one place and right in another. It is right that a
lost value degrades. It is wrong that a mission may narrow an Accepted RFC's
MUST: Rule S10 says the peer MUST persist **the writer's LSN** across restarts,
and persisting a boolean does not persist "it". The mission's criterion was
rewritten to match the design; the RFC was not amended, and a mission cannot do
that quietly.

**Persist the value with the marker.** The store is already tree-side and already
durable, so one `u64` per epoch costs nothing, and it removes three defects at
once: a promotion after expiry, an undecidable regression — monotonicity with no
referent — and a permanently-`Unknown` window after every restart.

The store needs **three** things per epoch, not one:

| Field                 | Why                                                                                                                                                                                                                  |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the advertised value  | Rule S10's MUST, and the referent monotonicity needs                                                                                                                                                                 |
| the owning peer id    | The owner map is in-memory, so after a restart ownership is re-capturable by whoever speaks first, and a marker without an owner cannot attribute anything                                                           |
| a retired-epoch floor | Pruning markers for retired epochs would convert "seen" into "never seen" and re-open the promote-after-retirement attack; a single `max_retired_epoch` scalar bounds the map **and** keeps never-seen unrecoverable |

Cost, stated plainly: `octo-sync` has never touched the filesystem. `SyncConfig`
has no data path, `SyncSessionManager::new` takes none, and no construction site
has one to pass. So this needs a new configuration field, a decision about who
owns the directory, and a hand-rolled atomic record writer with no existing
helper. "No fork change, no pin bump" survives; "no new plumbing" does not.

## 3. The corrected gate

### 3.1 It is a decision table, not a state machine

Version 1's state machine had three defects the second pass found: a repaired
tear could never leave `Torn`, `Unknown` was entered twice with opposite required
behaviours, and the marker-present/marker-absent distinction it depended on was
not representable. The verdict is a **pure function of four inputs**, evaluated
per answer:

| Input                                    | Source                                                     |
| ---------------------------------------- | ---------------------------------------------------------- |
| `held_writer_state(E)` — `None` / `Some` | the adapter; `None` means this node applied nothing of `E` |
| contiguity of the hold                   | **not exposed today** — see §4                             |
| the recorded advertised value for `E`    | the tree-side store                                        |
| the marker, the owner, and expiry        | the tree-side store and the session's liveness             |

Mapping, with the cases version 1 left undecided now decided:

- `held_writer_state(E)` is `None` → **`Stale`**. Holding nothing of a writer is
  maximally behind, not "cannot compare".
- The hold is contiguous and at or above the recorded value → **`Authoritative`**.
- The hold is contiguous and below the recorded value → **`Stale`**.
- The hold is **not** contiguous → **`Torn`**, which degrades like `Stale` in the
  first cut and refuses nothing.
- No marker and no value → **`NeverSeen`**, which answers as today. This is a
  distinct verdict from `Unknown`, because the two require opposite behaviour and
  version 1 collapsed them.
- A marker with no value, or an expired advertisement → **`Unknown`**, which is
  never authoritative.
- More than one epoch contributes rows → the **worst** verdict over them. Taking
  the best is unsafe; taking the worst is an availability cost that is visible
  rather than silent.
- An epoch at or below `max_retired_epoch` → ignored entirely.

### 3.2 Admissibility: which advertisements may be recorded

This is new in version 2, and it is a precondition rather than an implementation
detail. An advertisement may be recorded only when it is in the **named writer's**
number space, which today means:

- a `WalTailChunk` whose epoch is a real writer's epoch — not the writer's own run
  served under epoch 0 — and whose `to_lsn` is that writer's watermark, not a
  relay's own cut and not an echo of the requester's number;
- **not** the summary's `lsn_watermark`, which is the node's own counter until
  `build_summary` is changed — and changing it changes the MAC'd body;
- **not** from a peer that is not the recorded owner for that epoch.

Until those hold, the summary is struck from the sources and the relay branch is
excluded. Recording an inadmissible advertisement is worse than recording none,
because it can promote.

### 3.3 Invariants

1. The comparison is epoch-scoped, in the substrate's epoch space. A hold of
   epoch E is never compared with an advertisement of epoch E'.
2. An advertisement that is **admissible** can only degrade an answer. An
   inadmissible one is not recorded at all.
3. Nothing refuses in the first cut. `Torn` degrades.
4. `NeverSeen` and `Unknown` are distinct verdicts, and `Unknown` is never
   authoritative.
5. The recorded value is **monotonic** per epoch and persisted, so monotonicity
   always has a referent and expiry cannot be followed by a promotion.
6. A retired-epoch floor bounds the map and makes never-seen unrecoverable for a
   retired epoch.
7. Expiry degrades to `Unknown`; it never restores `NeverSeen`.
8. The owner is persisted with the marker; an advertisement without a recorded
   owner is not attributable and must not be slashed.
9. The gate keeps no independent advertisement policy across an equivocation; the
   substrate's refusal decides the rows.
10. Verifying an advertisement by asking is bounded, and a peer that
    **legitimately cannot serve** — one whose log was truncated below its attested
    floor — is not misbehaviour (§6).
11. Nothing in the gate changes what the substrate applies.

## 4. What must change outside this mission

Version 1 claimed the gate needed no fork change and no RFC change. Both claims
were wrong, and this is the most important output of the second pass.

| #   | Change                                                                                                                                                                                                                                                                                             | Why                                                                                                       | Owner                                                         |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| C1  | **An RFC-0977 amendment.** RFC-0977 says the actors are stateless per node and that it "adds no state and no transition"; the gate adds a durable store and a verdict. It also defines neither `Staleness` nor `LookupAnswer`, which the mission's Type Coverage table wrongly claims as RFC types | A mission cannot add state to an Accepted RFC's model, and it cannot narrow an Accepted MUST              | This repository's RFC process                                 |
| C2  | **The advertisement must be in the writer's number space.** The writer must advertise its own writer-LSN, not its file LSN; the relay branch and the empty-hold echo must stop presenting a local cut as the writer's watermark                                                                    | Otherwise the gate compares two different number spaces and a behind node compares as level — a promotion | A wire-semantics change: RFC-0862 and RFC-0978, plus the fork |
| C3  | **Contiguity must be observable.** `held_writer_state` exposes `is_contiguous && opening_is_attested`; the gate needs `is_contiguous` alone, or a tree-side re-derivation                                                                                                                          | Otherwise there is no torn signal at all, and `holds_state` must not be used as one                       | The fork, or a tree-side derivation                           |
| C4  | **Receive-path summary verification**, which does not exist, and a MAC that binds the sender rather than the mission                                                                                                                                                                               | Until then a summary is a hint from any mission member                                                    | This repository, and the key derivation                       |
| C5  | **The registry's rows need a writer epoch**, or the verdict must be defined over `held_writers()` as the worst case                                                                                                                                                                                | The answer path cannot otherwise say which epoch an answer depends on                                     | This repository's migrations                                  |

C2 and C3 are the two that decide whether the gate is buildable at all. Neither is
a mission-sized change.

## 5. Failure modes

| #   | Failure                                              | What the gate must do                                                                                                           |
| --- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Crash between the store and the substrate            | The value is persisted and monotonic; the answer is `Stale` whenever `value > held_lsn`, which is safe under either crash order |
| F2  | Torn write of the store                              | Atomic record — write, fsync, rename; a torn value is dropped and the epoch answers `Unknown`                                   |
| F3  | Advertisement regresses within an epoch              | Refuse the regression and keep the higher value; it reuses the existing LSN-regression misbehaviour                             |
| F4  | A new writer is elected                              | A new epoch; the old epoch's records are retired below `max_retired_epoch`                                                      |
| F5  | The writer dies with no successor                    | Expiry degrades to `Unknown`; it never restores `NeverSeen`                                                                     |
| F6  | A peer inflates `to_lsn`                             | It can only degrade, and only if admissible (§3.2); the ask is bounded — once per epoch per peer, rate-limited, range-capped    |
| F7  | A relay serves its own cut as the watermark          | Not admissible; the relay branch is excluded until C2                                                                           |
| F8  | A mission member forges a summary MAC                | The summary is struck from the sources until C4                                                                                 |
| F9  | Restart with a marker but no value                   | `Unknown`, never authoritative                                                                                                  |
| F10 | Two writers in one epoch                             | The substrate's equivocation refusal decides the rows; the gate records and does not resolve                                    |
| F11 | The map grows with epochs a peer names               | Bounded by `max_retired_epoch` and by the epochs the node tracks                                                                |
| F12 | A peer answers authoritatively while behind          | Not this node's control; not provable enough to slash (§6)                                                                      |
| F13 | A peer induces a hole and never fills it             | `Torn` degrades and does not refuse — which is why the first cut refuses nothing                                                |
| F14 | A peer advertises once and waits out expiry          | `Unknown`, and it stays `Unknown`; expiry never restores `NeverSeen`                                                            |
| F15 | An honest peer cannot serve below its attested floor | Not misbehaviour; the refusal must be verifiable (§6)                                                                           |

## 6. Slashing

**No new slash code in the first cut.** Two reasons the second pass established:

- The reservation is hard-asserted: `ALL_SYNC_SLASH_CODES.len() == 5` and
  `is_sync_slash_code(0x0025) == false` are existing tests, and `SyncSlash`'s
  shape is on the wire. Adding a code is an RFC amendment plus a network-side
  envelope change, not an implementation detail.
- **An honest peer can legitimately fail to serve what it advertised.** RFC-0978's
  R23 makes the opening of a run an attested cut: a writer whose log was truncated
  cannot serve below its floor, and that is correct behaviour. A reader's ask is
  derived from an unauthenticated advertisement, so "the peer could not serve my
  ask" is attacker-influenceable. Slashing on it would let an attacker frame an
  honest peer.

`from_sync_error` maps four errors today — corrupted entry, fake summary, LSN
regression, equivocation — and returns `None` for the R24 and R26 refusals, so
peer-binding and unverifiable-position misbehaviour is not slashed either. The
regression evidence packs two positions into sixteen bits each, so it cannot
evidence a position above 65 535.

## 7. What this changes in the mission

- **The mission gains blocking dependencies it did not have**: C1 (an RFC-0977
  amendment), and C2 and C3 (a wire-semantics fix and an observable contiguity
  flag). It cannot be completed as a tree-only change.
- **The Type Coverage table is wrong** and must be corrected: `Staleness` and
  `LookupAnswer` are not RFC-0977 types.
- **The verdict reaches `lookup_active` by changing its return type**, not by
  adding a method. Tree-only; the fork does not implement the trait.
- **Nothing refuses in the first cut.** `Torn` degrades.
- **The store persists the value, the owner and a retired-epoch floor**, and needs
  new configuration plumbing in `octo-sync`.
- **Criteria that are not test-checkable as written** must be rewritten: "no
  caller presents `Unknown` as authoritative" is a repo-wide audit, not a test;
  "the advertisement is taken from the protocol's own fields and not the adapter's
  counter" is **currently false against the code** and cannot be satisfied until
  C2; "every vector the substrate does not yet meet is marked blocked" is empty,
  because the substrate meets all twenty-eight.
- **One owed question is answered**: there are no fail-open callers of
  `lookup_active` today. The wallet path propagates the error and denies, the
  issuer-node call sites are tests, and quota-router's two implementors are
  `#[cfg(test)]` stubs. The mission should state the invariant rather than the
  current fact, because it stops being true the moment a caller lands.

## 8. Out of scope

- Multi-writer registries, which RFC-0977's Future Work F3 excludes. The gate is
  written per epoch so it does not preclude more, and it takes the worst verdict
  when several epochs contribute rows.
- The fork's apply semantics, which are met and are the fork's own.
- Election itself, which RFC-0862 owns. The gate consumes its outcomes and reads
  nothing from its term.
- A convergence metric over a fleet the tree does not have.

## 9. What survived both passes

- The advertisement is unauthenticated in practice, and the summary MAC bounds
  outsiders rather than mission members.
- An advertisement must never be able to deny an answer.
- The refusal-on-`holds_state` idea is dead, and the reason is worth keeping: a
  trigger that fires on ordinary readers is worse than no trigger.
- The tree is pre-production, so changing `lookup_active`'s return type is cheap
  and is the only way to meet the rule on the path the rule names.
- Persisting in the substrate is not needed; a tree-side store suffices — but it
  must persist the value, not only a marker.

## 10. The review record

| Pass | Lenses                                               | Reviewer                                                                         | Verdict            |
| ---- | ---------------------------------------------------- | -------------------------------------------------------------------------------- | ------------------ |
| 1    | safety, liveness, security, consensus, slashing, API | the analysis's own author — all six subagents died on the platform's token limit | Findings folded in |
| 2    | implementability and wiring; internal consistency    | **two independent reviewers**                                                    | **FAIL**           |

The second pass's two verdicts, in their own words: the gate "is not implementable
in this codebase without either a fork change or a wire-semantics change — the two
things it claims to avoid", and the design "does not meet RFC-0977's Rule F7 or
Rule S10 as written".

Both reviewers independently reached the same three conclusions: `lookup_active`
has no channel to carry a mark; the advertisement's number space is wrong on the
writer's own path; and the refusal trigger fires on ordinary readers. Convergent
findings from independent reviewers are the strongest evidence in this document,
and they are why version 2 is a rewrite rather than a patch.
