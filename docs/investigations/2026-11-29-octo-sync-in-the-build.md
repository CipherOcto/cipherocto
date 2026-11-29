# The sync is not in the build: a perspective

**Date:** 2026-11-29. **Tree:** `cipherocto` at `c84dbddc`.

**The question.** The wallet tree's survey
(`octo-wallet-ui/docs/reviews/sync-peers-stoolap-survey.md`, 2026-11-19) found that the
Stoolap fork's `sync` feature — the one that provides `StoolapAdapter`, the only
production implementation of `DatabaseSyncAdapter` — is **not enabled anywhere in the
substrate's build**. The consequence it names: nothing in the tree carries a row
mutation between processes, so **a change on one node is not reflected on another**.

This document puts that finding into perspective as of today: what is still true, what
changed since the survey, what is actually missing, what it would cost, and what it
would _not_ buy.

> **Update, later the same day.** The seam this document leaves open has been decided, and
> the work is opened: **RFC-0977** (Accepted, v0.7) states the propagation model — how a
> revocation crosses a node boundary, and what the receiving node believes when it
> arrives. The missions `0977`, `0977a` and `0977b` own the substrate, the authority
> and the proofs.
>
> **The first draft of RFC-0977 took both channels** — the row channel and a
> signed-record fan-out — and its adversarial review withdrew that. The review found
> that the row channel carries **opaque bytes**, so the revoker's signature can ride
> _inside_ the row; that the fork addresses rows by physical row id, so two channels
> writing one fact into one table alias and destroy revocations; and that the draft's
> own rules contradicted each other. The model that survived is one channel, an
> **insert-only registry**, and a revocation that is a **signed, content-addressed
> event row**.
>
> The review also found the substrate gap this note could only see from the outside:
> RFC-0862's trait contract already requires an apply that is idempotent and does not
> advance the LSN on a replay, and the fork does neither. RFC-0977 now states the
> substrate's requirements as **blocking prerequisites** rather than assuming them.
>
> This note remains what it was — the survey of the build state, and the reasoning the
> RFC rests on.

---

## 1. The short answer

**The finding still stands, and the reason is now precise: the substrate's build has no
production `DatabaseSyncAdapter` at all.** The protocol is compiled. The trait is
compiled. The consumer is compiled and generic over the trait. The one piece that
binds the sync to a real database — the fork's `StoolapAdapter` — is not compiled,
because the `sync` feature that carries it is enabled in exactly one manifest in the
tree, and that manifest belongs to a package **excluded from the workspace**.

Two things make this more than a forgotten flag:

1. **The substrate's build contains two `stoolap` packages** — the same commit under
   two GitHub URLs — so "enable the feature" is ambiguous until the pin is chosen.
2. **The two sides of the conversation picked different seams.** The survey recommends
   answering the revocation at the **database** layer; the substrate's draft RFC-0957-A2
   specifies the **record** layer. Both cannot be the answer.

---

## 2. The discussion this continues

| Where                                                                  | What it is                                                                                                                                                         |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `octo-wallet-ui/docs/reviews/sync-peers-stoolap-survey.md`             | The survey. Asked "is `sync_peers` handled by Stoolap?" and answered: yes at the database layer, and that is why the revocation spec's asks aim at the wrong seam. |
| `octo-wallet-ui/docs/specs/a-revocation-must-reach-the-peers.md`       | The open spec. A revocation on one node must be visible on another.                                                                                                |
| `octo-wallet-ui/docs/specs/README.md`                                  | The two specs still open against the substrate: the spend ledger (answered by a draft) and the revocation (answered by a draft).                                   |
| `rfcs/draft/economics/0957-a2-revocation-authority-and-convergence.md` | The substrate's draft answer to the revocation spec.                                                                                                               |

The survey was written against the substrate at `f4af6fd2`. Much has moved since —
not least this repository's own RFC-0975 and RFC-0976 work, which amended RFC-0862 and
RFC-0957-A1 and changed the rule that governs what a data migration does with a row it
cannot canonicalize.

---

## 3. What is compiled today

| Piece                                                                          | Compiled? | Where                                                                                                                |
| ------------------------------------------------------------------------------ | --------- | -------------------------------------------------------------------------------------------------------------------- |
| The sync wire protocol — envelopes, LSN, segments, replay cache, state machine | **yes**   | `octo-sync/` — a workspace member, a direct path dependency of `crates/octo-network`                                 |
| The trait `DatabaseSyncAdapter`                                                | **yes**   | `octo-sync/src/adapter.rs`                                                                                           |
| The consumer — the gossip dispatcher, the DGP bridge, the session manager      | **yes**   | `crates/octo-network/src/sync/`                                                                                      |
| The cross-instance coordinator (`RaftLikeDrainCoordinator`)                    | **yes**   | `octo-sync/src/substrate/raft_like.rs`                                                                               |
| **A production `DatabaseSyncAdapter`**                                         | **no**    | the only implementation in the tree is `MockAdapter`, in `octo-sync/src/test_util.rs`                                |
| The fork's `sync` feature                                                      | **no**    | enabled in `sync-e2e-tests/stoolap-node/Cargo.toml` only — and `sync-e2e-tests` is in the workspace's `exclude` list |

So the substrate can **speak** the sync protocol and can **carry** it over the mesh; it
cannot **bind** it to a database. `crates/octo-network/src/sync/` is generic over
`Arc<dyn DatabaseSyncAdapter>`, and the only thing that has ever been handed to it is a
mock.

The plumbing that would make the binding possible is already installed and unused: the
workspace's `[patch."https://github.com/CipherOcto/cipherocto"]` redirects the fork's
git dependency on `octo-sync` to the workspace path, so enabling the fork's `sync`
feature would pull in the **same** `octo-sync` the consumer already uses — one crate,
one trait, one `Arc<dyn DatabaseSyncAdapter>`. That patch exists to make this possible.
Today it has no effect, because nothing enables the feature that would activate the
fork's dependency on it.

The fork's `StoolapAdapter` implements all eight required methods of the current trait
and uses only API that exists in the workspace's `octo-sync`. **The adapter is not
stale, and the trait is not sealed.** Nothing is blocking the binding except the
absence of the binding.

---

## 4. Why it is not one line

It is one line **on the right pin**, and the tree has two pins.

`Cargo.lock` carries **two** `stoolap` packages, at the same commit
(`527e8eb`), from two URLs:

- `github.com/CipherOcto/stoolap?branch=feat/blockchain-sql` — what
  `crates/octo-storage-core/Cargo.toml` depends on, and therefore what the twenty crates
  below it see;
- `github.com/cipherocto/stoolap?rev=527e8eb` — what `crates/octo-runtime` and
  `crates/octo-runtime-revocation-store` depend on.

Cargo treats two source URLs as two packages, so the two `stoolap::Database` types are
**different types to the compiler**, even though the code is byte-identical. The tree
compiles because the two copies live in disjoint subgraphs — until
`crates/octo-runtime-revocation-store`, which depends on **both**
(`crates/octo-runtime-revocation-store/Cargo.toml`): it sees the rev-pinned copy
directly and the branch-pinned copy through `octo-storage-core`.

**That is the pin that matters.** The revocation ledger is opened through
`crates/octo-runtime`'s persistence seam, so the ledger's `MVCCEngine` belongs to the
**rev-pinned** copy. A `StoolapAdapter` built over the branch-pinned copy could not be
handed that ledger: the types do not meet. Enabling `sync` on the wrong pin produces a
perfectly good adapter for a database nothing in the tree owns.

**The cost of the right flag.** Cargo unifies features per package across a build, so
enabling `stoolap/sync` anywhere in the graph turns the fork's sync module on for
everybody in that build, and pulls `tokio` and `octo-sync` in behind it. The
`stoolap` crate is the substrate's Layer A substrate; a Layer A crate should not be the
place that decides the sync is wanted. The flag belongs in a Layer C/D crate that owns
the wiring — and because unification is additive, that crate's choice is the build's
choice. This is a one-way door in the dependency graph, and it should be opened
deliberately, in the crate that will own the sync.

---

## 5. What the flag would not buy

Enabling the feature produces a compiled adapter. It does not produce a propagation
story. Between the flag and "a change on one node is reflected on another" there are
four gaps, and each is a decision rather than a line of code:

1. **The registry is in-memory.**
   `crates/octo-ident-storage/src/holder_registry.rs` has exactly one constructor,
   `open_in_memory`. An in-memory Stoolap instance has no WAL to stream and no
   snapshot to catch up from, so there is nothing for the sync to carry. The
   **revocation ledger** is the exception — it is file-backed
   (`crates/octo-runtime-revocation-store/src/lib.rs`, `open_at`), and its
   cross-process propagation is already proven by the TV-AGT27 test in
   `crates/octo-runtime-revocation-store/tests/cross_process.rs`. So one artifact in
   the tree already answers the question, and it is not the one the revocation spec
   asks about.
2. **`sync_peers` is a stub.** `crates/octo-ident-storage/src/holder_registry.rs`
   returns `Ok(())` and says in a comment that the fan-out is owned elsewhere. It is
   owned nowhere: the mission that would own it (`0863c`) is about the test harness,
   not about the substrate's wiring.
3. **The deployment model is undecided.** RFC-0862's data sync is single-leader — one
   writer, N readers — with multi-peer gossip and a Raft overlay deferred to later
   phases. "Node A revokes and node B sees it" is therefore a statement about a
   mission-scoped database with one writer, and the question the registry's spec never
   asked is whether the holder registry **is** that database or a per-node cache of it.
   The answer decides everything downstream.
4. **The two sides chose different seams.** See §6.

---

## 6. The question the two sides have not reconciled

|                                              | The wallet's survey                                                                             | The substrate's draft RFC-0957-A2                                                                                     |
| -------------------------------------------- | ----------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| The carrier                                  | the **database** — the WAL's row post-image carries the revocation natively, table-agnostically | the **record** — `sync_peers` fans out signed `RevocationRecord`s to the peer set                                     |
| What it says about the record-level surfaces | they should be **retired** or redefined in terms of the database sync                           | they are the mechanism, and R14 requires the sync to be implemented **or to say it is unowned**                       |
| The signature                                | RFC-0862's WAL tail and snapshot segments                                                       | R13–R16: a sync never clears a revocation; the fan-out carries signed records; the wallet node calls the sync it owns |

The draft is a **draft**, and it never mentions the database sync path. The survey
recommends the opposite seam. They are answering the same question with different
answers, and each side's answer makes the other's plumbing unnecessary.

RFC-0957-A2's own Rule R14 — _"the sync is implemented, or it says it is unowned"_ — is
the honest form of the requirement, and it is satisfiable **without** the database
sync: a signed, attributable record fan-out over the mesh the substrate already has
would satisfy R14 and R15. That path needs no fork feature, no feature unification, and
no second `stoolap` copy — it needs the record-level surfaces to become real and the
gossip envelopes to be signed.

The database-sync path is the better answer to the _propagation_ question, because it
is table-agnostic and needs no per-record protocol. It is also the more expensive one,
and it is the one the substrate has not started.

**This is the decision to make, and it is a decision about the design, not about the
build.** The build is a day; the seam is a revision.

Two further defects the survey found are still open and are independent of the seam:

- **RFC-0957-A1 cites sections of RFC-0862 that do not exist** — §Gossip Envelope,
  §Gossip Heartbeat, `delta_log`, `peer_set`. Its stated defence against a forged
  revocation points at a section that was never written, and the code agrees with the
  absence: the record-level apply path verifies no signature.
- **Two accepted RFCs share the number 0862** (the data-sync protocol and the
  writer-election/spend-ledger substrate). Under the tree's own rule that a reference
  carries the number alone, every "RFC-0862" in the tree is ambiguous — including the
  ones this document makes.

---

## 7. If the database seam is chosen, the order

1. **Settle the pin.** One `stoolap` source for the build, so the adapter and the
   ledger are the same types. This is a prerequisite for everything else and it is
   independent of the seam.
2. **Turn on the feature in the crate that will own the sync**, not in the Layer A
   substrate. Accept the unification, deliberately.
3. **Give the registry a file-backed database**, or state that the registry is a
   per-node cache of a synced database and make the cache honest about being stale.
4. **Register the table for snapshot catch-up** (the snapshot indexer is its own
   mission), so a peer that missed WAL entries can still catch up.
5. **State the deployment model** — one writer, N readers — and check it against the
   wallet's two-process topology.
6. **Retire or redefine the record-level surfaces**, so the tree has one propagation
   story rather than two.

If the **record** seam is chosen instead, steps 1–4 collapse into: implement
`sync_peers` over signed records, sign the gossip envelopes, and let R14 be satisfied by
a real fan-out. The RFC work is smaller and the propagation is record-shaped rather
than table-shaped — which is enough for a revocation and is not enough for an
arbitrary row mutation.

---

## 8. What this document does not do

It does not propose a change to any RFC, and it does not open a mission. It records
what is compiled, what is not, what the gap costs, and the one decision that the two
trees have to reconcile before the work is worth starting. The survey it answers was
written on 2026-11-19 against a substrate at `f4af6fd2`; this one is written against
`c84dbddc`, and the differences between the two are marked where they occur.
