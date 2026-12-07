---
name: elect-dao-compares-a-ballot-count-against-a-stake-total
description: "elect_dao's absolute-majority test compares a ballot count against half the total stake. The weighted vector it builds holds per-candidate ballot counts from count_ballots, not stake, despite a comment calling it a stake-weighted tally; the threshold is computed in stake units; and the two are compared directly. The branch is reachable — it needs one candidate's ballot count to reach total_stake/2+1, which three candidates at the 1000 stake threshold reach at 1501 ballots — and when it fires it elects the ballot-count leader, which need not be the top-stake candidate, contradicting the RFC's stated outcome. The inputs cannot express the intended rule at all: StakeEntry is keyed by candidate, so there is no per-voter stake to weight a ballot with. No canonical vector pins the branch."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0855
    - RFC-0855p-b
---

# Mission `elect-dao-compares-a-ballot-count-against-a-stake-total` v1.0

## Status

Open. Found while preparing to build a reputation-weighted election on the
coordinator substrate, on the question of what an existing weighted election
actually weights.

**Partly landed (2026-12-05): the false comments are corrected, the behaviour is
not.** `elect_dao` no longer claims that `weighted` is a stake-weighted tally,
that its sort is by stake, or that the value it tests against a stake threshold
is a stake weight — it is named `ballot_count` and the sort comment says
ballots. The branch itself is **unchanged**, and the unit mismatch is now
described at the site rather than only here. Item 1 below is a governance
decision and was not made.

**One acceptance criterion was already met and the mission implied otherwise.**
`votes_received` and `votes_total` are **ballot counts on both DAO return
paths** — the majority path returns the leader's ballot count against
`total_ballots`, and the fallback path looks the winner's count up the same way.
They are in the same unit already; what is missing is a test that says so. The
defect is the branch **condition**, not the reported units.

## The finding

`elect_dao` in `crates/octo-coordinator-types/src/election.rs` decides an
absolute-majority win by comparing two quantities in different units.

```rust
let total_stake: u64 = stakes.iter().map(|s| s.stake).sum();   // stake units
let tally = count_ballots(eligible_ballots);
// Stake-weighted tally: sum of stake per candidate.
let mut weighted: Vec<(CoordinatorId, u64)> = stakes
    .iter()
    .map(|s| {
        let weight = tally
            .by_candidate
            .iter()
            .find(|(id, _)| *id == s.coordinator)
            .map(|(_, c)| *c)          // <- a ballot count
            .unwrap_or(0);
        (s.coordinator, weight)
    })
    .collect();
let absolute_majority = total_stake / 2 + 1;                    // stake units
if *stake_weight >= absolute_majority { /* majority winner */ }
```

The comment says "sum of stake per candidate". The expression computes the
candidate's **ballot count**. `count_ballots` increments by one per ballot, so
`weighted` is a vector of vote counts, and `absolute_majority` is half the total
stake. The comparison `ballot_count >= total_stake / 2 + 1` is a comparison of
unlike units, and `votes_received` on the majority path records a ballot count
under a stake-majority claim.

The sort immediately above the test has the same problem: its comment says
"Sort by (stake, lex) for determinism" and it sorts by `b.1.cmp(&a.1)` — the
ballot count. Stake never participates in the ordering, so `.first()` is the
candidate with the most ballots, not the candidate with the most stake. Two
`StakeEntry` rows for one coordinator would also produce two rows in `weighted`.

### The branch is reachable, and it changes the winner

The first reading of this defect is that the branch is dead because stake
amounts dwarf ballot counts. That is wrong. Nothing in `elect_dao` enforces
`DAO_STAKE_THRESHOLD`; the caller supplies `stakes` verbatim. With three
candidates at the 1000 threshold, `total_stake / 2 + 1` is 1501 — so an election
with 1501 or more ballots reaches the branch. That is a large mission, not an
impossible one.

When it fires, the winner is the ballot-count leader among candidates that hold
stake. That need not be the top-stake candidate. So on a large enough election
the branch overrides the RFC's stated outcome with a different candidate, and
records a ballot count as a stake majority.

### The inputs cannot express the rule the RFC describes

RFC-0855p-b gives a vote the authority scope "`vote` (one vote per election per
participant, weighted by stake or by domain depending on governance model)". A
stake-weighted ballot needs the **voter's** stake. `StakeEntry` is keyed by
candidate:

```rust
pub struct StakeEntry {
    pub coordinator: CoordinatorId,   // the candidate
    pub stake: u64,
}
```

There is no per-voter stake anywhere in `elect_coordinator`'s inputs, so a
stake-weighted vote tally is not computable from them at any threshold. This is
the deeper defect: the unit mismatch is not a typo in one comparison, it is what
happens when a rule that needs per-voter weights is implemented against
per-candidate weights.

### The spec does not say what the branch should do

RFC-0855p-b's governance table states the DAO rule as: "Top-stake candidate wins
if no candidate receives `>50%`. Otherwise top-stake wins." Both branches name
top-stake, so read literally the rule reduces to "top-stake wins" and the
majority branch should never change the winner — which is exactly what the code
does wrong when it fires.

The code's own doc comment on `GovernanceModel::Dao` says the opposite:
"Top-stake wins if no candidate >50%; else majority wins." So the accepted RFC
and the implementation's doc comment describe different elections, and the
implementation's behaviour matches neither.

### The accepted RFC contradicts itself, and the code matches neither half

The mission above frames the choice as three defensible readings of one rule.
Reading RFC-0855p-b in full shows the rule is not one rule.

§Roles and Authorities, Mission Participant (voter), states the authority scope
as:

> `vote` (one vote per election per participant, **weighted by stake** or by
> domain depending on governance model)

§Election Algorithm's DAO row states:

> Top-stake candidate wins if no candidate receives `>50%`. Otherwise top-stake
> wins.

The first says a vote **carries stake weight** — the tally is a stake-weighted
sum over voters, which is reading (c) and needs per-voter stake. The second
talks about **candidates'** stake and a `>50%` test, which is reading (a) or
(b) and needs no per-voter weight at all.

So the three readings are not three readings of one rule: two of them follow the
table, one follows the authority scope, and the RFC states both. `StakeEntry`
being keyed by candidate is consistent with the table and inconsistent with the
authority scope.

This matters for who decides. The mission's §Scope item 1 asks for an
RFC-0855p-b decision between three answers; the actual defect is that
RFC-0855p-b does not yet contain a single answer to choose between. Reconciling
the authority scope with the table is a prerequisite, and it is a governance
question — whether a DAO vote is one-person-one-vote or stake-weighted — and not
a code question.

## What the vectors do and do not pin

None of the canonical vectors reaches the majority branch, so all of them pass
without exercising it:

| Vector                                  | Stakes         | Majority threshold | Max ballot count | Branch |
| --------------------------------------- | -------------- | ------------------ | ---------------- | ------ |
| `tv_el_1_dao_top_stake_if_no_majority`  | 5000/3000/2000 | 5001               | 1                | no     |
| `tv_el_4_lex_tie_break_identical_stake` | 1000/1000      | 1001               | 1                | no     |
| RFC-0855p-b TV-2                        | 5000/3000/2000 | 5001               | 3                | no     |

Each asserts a top-stake winner, which the fallback path produces. So the
vectors pass for a reason that has nothing to do with the majority rule, and
removing or correcting the branch changes none of them. That also means there is
no vector anywhere in the tree that would catch a regression in the branch — it
is unpinned in both directions.

## Scope

1. Decide what the DAO rule is. The candidates are: (a) top-stake always wins,
   which is what the RFC table says literally and which makes the majority
   branch removable; (b) a ballot supermajority overrides stake, which is what
   the code's doc comment says and which needs the table amended; (c) a genuine
   stake-weighted vote, which needs per-voter stake as a new input. This is an
   RFC-0855p-b decision and it must be made before any code changes.
2. If (a) or (b): remove or correct the branch, and fix the two comments that
   misdescribe `weighted` and its sort.
3. If (c): add per-voter stake to the election inputs, and re-derive the
   threshold in the same units as the tally.
4. Add a vector that reaches the majority path and asserts the winner under the
   decided rule. A rule with no vector that exercises it is not implemented, it
   is hoped for.
5. Reconcile the RFC table, the `GovernanceModel::Dao` doc comment, and the
   code, so all three describe one election.
6. **Decide whether a coordinator may appear more than once in `stakes`.**
   Neither `StakeEntry`'s doc nor RFC-0855p-b says, and `elect_dao` behaves as
   if the rows were independent: `total_stake` sums every row, so a repeated
   coordinator's stake counts twice and raises the majority threshold, and the
   per-candidate vector gets one row per stake row. Merging the repeats would
   give a different threshold and a different ordering from the same stakes.
   Whether repeats are malformed input to refuse, or additive rows to sum, has
   an election outcome attached, so it is a contract decision rather than a
   tidy-up. `StakeEntry`'s doc now states what the code does, so the ambiguity
   is visible at the type rather than only here.

## Acceptance criteria

- The DAO rule in RFC-0855p-b, the `GovernanceModel::Dao` doc comment, and
  `elect_dao` describe the same election.
- No comparison in `elect_dao` mixes stake units with ballot counts.
- A canonical vector reaches the majority path and asserts its winner.
- `votes_received` and `votes_total` are in the same unit on every DAO return
  path, and a test states which unit that is.
- Every comment in `elect_dao` that describes what a value is, is true.

## Why this is filed rather than attempted

Item 1 is a specification decision with three defensible answers, one of which
changes the election's inputs and therefore its wire shape. The tree's standing
rule is that a vector asserting a blocked path when it is met is as false as one
that passes for the wrong reason, and all three existing DAO vectors currently
pass without touching the branch at issue. Choosing (a) would delete a branch
that the implementation's own doc comment says is intended; choosing (b) would
amend an accepted RFC. Neither belongs in a commit made while building something
else.

## Resolution 2026-12-07 — the branch no longer exists

RFC-0855p-b v1.4 (§R-Registry) resolved this by removing `elect_dao` rather
than correcting it. Against §Scope:

**Item 1 — the rule is decided: reading (c), a genuine stake-weighted vote.**
The RFC contradicted itself — §Roles and Authorities says a vote is "weighted by
stake", while §Election Algorithm's DAO row says "Top-stake candidate wins if no
candidate receives `>50%`. Otherwise top-stake wins", which reduces to
"top-stake wins". R-Registry-5 reconciles the two in favour of the **authority
scope**: DAO is a stake-weighted vote, weight is the voter's stake, quorum is a
share of total weight, and both tally fields are weight units. The top-stake
fallback is deleted, because it ignores ballots entirely and designates by
plutocracy. A deployment that wants designation-by-stake registers a different
policy under a different id, which is what the registry is for.

**Item 3 — per-voter stake is now an input.** `StakeEntry` (keyed by
**candidate**) is deleted and replaced by `VoterWeight` (keyed by **voter**),
which is what the tally's inputs actually require. The mission's finding that "a
stake-weighted vote tally is not computable from them at any threshold" is
answered by changing the inputs rather than the threshold.

**Item 4 — a vector reaches the majority path.**
`tv_el_1_dao_is_stake_weighted` has two voters backing one candidate and one
backing the other, with the single voter's stake exceeding both others
together, so the ballot-count leader and the weight leader differ. Under the
deleted comparison the ballot-count leader won; under the weighted vote the
stake leader must.

**Item 6 — repeated coordinators are refused, not summed.** `VoterWeight`
refuses a duplicate voter with `WeightedElectionError::DuplicateWeight`, pinned
by `a_duplicate_voter_weight_is_refused`. The old behaviour — `total_stake`
summing every row, so a repeat raised the majority threshold and produced two
rows in the per-candidate vector — cannot occur.

### Acceptance criteria

| Criterion                                                                                                        | State                                                                                        |
| ---------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| The DAO rule in RFC-0855p-b, the `GovernanceModel::Dao` doc comment, and `elect_dao` describe the same election  | Met — `elect_dao` and the enum doc comment no longer exist, and R-Registry-5 states one rule |
| No comparison in `elect_dao` mixes stake units with ballot counts                                                | Met — the branch is gone, and `elect_weighted` compares weight to weight in `u128`           |
| A canonical vector reaches the majority path and asserts its winner                                              | Met — `tv_el_1_dao_is_stake_weighted`                                                        |
| `votes_received` and `votes_total` are in the same unit on every DAO return path, with a test stating which unit | Met — both are weight, asserted as 100 / 120                                                 |
| Every comment in `elect_dao` that describes what a value is, is true                                             | Met — the function is gone                                                                   |

### One finding that changes the tie-break's reachability

Under a strict-majority quorum, **the lexicographic tie-break is unreachable**:
a tie means neither candidate holds a majority, so the election is refused. The
old code reached it only because its thresholds compared unlike units. The
tie-break survives for a policy that deliberately allows a plurality — pinned by
`tv_el_4b_lex_tie_break_under_a_plurality_policy`, with
`tv_el_4a_equal_weight_split_elects_nobody` pinning the refusal.

Archived as completed: the defect cannot recur, because the code that contained
it is gone.
