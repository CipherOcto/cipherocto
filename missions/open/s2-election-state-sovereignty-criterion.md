---
name: s2-election-state-sovereignty-criterion
description: "Per-scope election persistence needs a sovereignty rule, and the tree already supplies the mechanism: the sync allowlist is the set of tables that replicate, and a node-local table is accounted for by its kind rather than by the allowlist (RFC-0978 R30). The criterion that decides each piece of election state is whether a difference in that state between two nodes changes the winner. Applied: candidacy, ballots, the binding and the voter's weight must replicate; the tally is derivable and may be node-local. The weight is the sharp case, because reputation replicates by gossip with catch-up and is therefore eventually consistent, so a node that reads a voter's weight from its own reputation store at tally time can elect a different winner than its peer."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0978
    - RFC-0968
    - RFC-0855p-b
---

# Mission `s2-election-state-sovereignty-criterion` v1.0

## Status

Open. This is the design record for per-scope election persistence: the
criterion, what it decides, and what it leaves open. It is filed rather than
implemented because the pieces it would build on are themselves undecided — see
§What blocks implementation.

## The criterion

The tree already expresses data sovereignty in one place. RFC-0978 R30 and
mission `0977c`'s C4 established that **the sync allowlist is the set of tables
that replicate**, and a table declared `NODE LOCAL` is accounted for by its
kind rather than by the allowlist. The migration tracker is node-local because
it records the version _this_ node applied.

So the question for each piece of election state is not "should this be shared",
which has no derivable answer, but:

> **Does a difference in this state between two nodes change the winner?**

If yes, it must replicate, or be deterministically derivable from replicated
state. If no, it may be node-local. This is the same reasoning that made the
weighted election refuse a ballot naming an unbound candidate: a node whose
candidate set differs from its peer's would produce a winner the peer would not
reproduce.

## What the criterion decides

| State                        | Changes the winner? | Sovereignty                                  |
| ---------------------------- | ------------------- | -------------------------------------------- |
| `CandidateRecord`            | yes                 | **replicate** — defines who may win at all   |
| `ElectionBallot`             | yes                 | **replicate** — it is the vote               |
| `ReputationWeight`           | yes                 | **replicate, as a committed election input** |
| The binding (current holder) | yes, downstream     | **replicate** — the staleness gate reads it  |
| `ElectionTally`              | no                  | derivable; may be node-local as a cache      |
| Migration tracker            | no                  | node-local already (RFC-0978 R30)            |

The tally is derivable from candidacy, ballots and weights, all of which
replicate, so it does not need to replicate to be consistent. Storing it is a
cache, and a consumer that trusts a stored tally without recomputing is
trusting something no consensus protects.

## The weight is the sharp case

Reputation replicates by **gossip with catch-up**. `GossipCatchUp` carries a
`since_event_id` and its doc says "an attestor that joined late asks the mesh
for envelopes newer than `since_event_id`". A catch-up mechanism exists
precisely because a node's view of reputation is **eventually** consistent, not
immediately consistent.

Therefore two nodes may legitimately hold different reputation views for the
same voter at the same instant. If each node sources a voter's weight from its
own reputation store at tally time, the two nodes compute different tallies and
may elect different winners — with every input replicated and nothing
detectable.

So the weight cannot be a local read. It must be a **committed input to the
election**, replicated alongside the ballots, so that the tally is a function of
replicated state alone. This follows from the criterion rather than from a
preference, and it is the decision this mission exists to record.

It also has a consequence for the operator's intent that "each implementation
figures out its own persistence, and whether data is synced between nodes or
local/isolated". Per-scope persistence remains each scope's own decision: the
substrate supplies the types and the determinism contract, and each scope owns
its tables. But the _candidacy, ballots, weights and binding_ of a scope are
not a free choice, because they are the inputs the winner is a function of. A
scope that keeps its ballots node-local is not making a sovereignty choice; it
is running an election its peers cannot reproduce.

## What stays a per-scope decision

- Which tables hold the state, and their schema.
- Whether the derived tally is cached at all.
- How the candidate's work proof is validated — that is scope-specific by
  design, and the substrate binds the digest without judging it.
- Whether a scope's election is driven by a vote, or in a test environment by
  [`RootAuthority`], which produces the same `ElectionTally` shape so the
  consumer's path does not change.

## What blocks implementation

Four things this would build on are undecided or broken, and each is filed:

1. **`election_priority_v2` cannot rank candidates** — it returns zero for every
   realistic candidate. Until that is resolved, the weight a scope would commit
   has no defined derivation. See
   `missions/open/election-priority-v2-collapses-to-zero-and-cannot-rank.md`.
2. **`GovernanceModel` has three divergent definitions**, and the discriminant is
   a wire field. A replicated tally must carry a value peers agree on. See
   `missions/open/governance-model-enums-diverge-from-rfc-0855.md`.
3. **There is no persistence at all for coordinator state.** `CoordinatorRecord::load`
   returns `None` and `BindEnvelope::load` returns `None`, and the two named
   follow-on missions have no mission files. There is also no owner crate
   declaring a persistence trait for coordinator state, so the tree's
   Layer B trait / Layer C adapter pattern has nothing to attach to.
4. **`ElectionTally` carries no scope.** The scope is recoverable only by
   re-deriving the election id, which is a hash. A replicated tally that cannot
   be attributed to the seat it was elected for is a registry that cannot be
   queried by scope. This is a wire-shape question for RFC-0855p-b.

## Acceptance criteria

- A scope's candidacy, ballots, weights and binding are in tables the sync
  allowlist names, and a test proves a peer reproduces the winner from the
  replicated state alone.
- The weight is read from replicated election input, never from a node's local
  reputation view at tally time, and a test proves two nodes with different
  local reputation views and the same committed weights elect the same winner.
- The derived tally may be node-local, and a consumer that reads a stored tally
  can recompute it from replicated state and get the same answer.
- No scope-specific election re-declares a type the substrate already owns.

## Why this is filed rather than attempted

The criterion and the table above are decisions, and they are recorded here so
that a later implementation does not re-derive them or quietly relax them. The
implementation is blocked on the four items above, three of which are
specification questions in accepted RFCs. Building per-scope persistence now
would mean choosing a weight derivation, a governance discriminant, a tally
wire shape and a persistence owner all at once, with no way to tell which
choice a later amendment invalidates.
