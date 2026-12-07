---
name: rfc-0862-v131-is-written-against-a-tree-that-no-longer-exists
description: "RFC-0862 v1.3.1's round-1 adversarial review found its foundational premises false against the tree it amends. The payload it says carries no holder carries holder_public_key and holder_proof under RFC-0975 and RFC-0976. The drain site it says is not injectable already reads the configured ledger. The authorship rule it calls new is already enforced more strictly, by key, with two purpose-built error variants. The substrate API it orders a glue crate to bridge no longer has the shape it names. Its sixth-field holder_did contradicts an Accepted RFC one day its senior, and its own v1.3.1 label collides with a second accepted file numbered 0862. Every rule in sections 3 to 5 is therefore either already implemented differently or impossible against the actual signatures."
metadata:
  node_type: mission
  type: review
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0862
    - RFC-0871
    - RFC-0872
    - RFC-0873
    - RFC-0875
    - RFC-0975
    - RFC-0976
    - RFC-0979
---

# Mission `rfc-0862-v131-is-written-against-a-tree-that-no-longer-exists` v1.0

## Status

Open. This mission records the round-1 adversarial review of
`rfcs/archived/networking/0862-v131-spend-ledger-and-the-holder-rule.md`, which
had **no review anywhere in the tree** before this one. Its own §Promotion Path
Condition 1 requires a multi-round adversarial review before acceptance.

**The review's verdict is that the draft is not implementable as written, and
the reason is not a defect in a rule — it is that the document's premises are
false.** A draft whose foundational facts are wrong cannot be amended into
shape; it has to be re-baselined or withdrawn, and that is a human decision
under BLUEPRINT. This mission exists so the finding is tracked rather than lost,
and so nobody implements four missions against a document whose rules the tree
already satisfies differently.

## What the two lenses found

Two independent lenses ran: the security boundary, and internal consistency.
Both returned **not implementable**, and both named the same root cause.

### The payload it amends already carries a holder

The draft's premise is that `PaidQueryRequest` is
`{macaroon_id, caveat, query_cost, query_model, now_unix_ms}` and that "there is
no holder in it", quoting a handler docstring that **appears nowhere in the
tree**. The struct has **seven** fields, including
`holder_public_key: Option<[u8; 32]>` and `holder_proof: IdentityProof`, and the
handler derives the identity and verifies possession before touching the ledger.

RFC-0975 and RFC-0976 already specify the holder as derived from a key the
payload carries plus a key-holder proof. The draft's Rule H2 adds a **second**
holder assertion, `holder_did: WireDid`, next to the existing key and proof —
and RFC-0975 is Accepted, one day the draft's senior. A draft cannot contradict
an Accepted RFC without saying so.

### The drain site it says is broken is already wired

Rule L1 and AC7 assert the drain site does not read the configured ledger. It
does: `WalletNode::handle_envelope` matches `self.config.spend_ledger` and calls
`with_ledger`. The only unmet half is the `None` arm, which still constructs
`PaidQueryVerifyHandler::new()` and so installs an in-memory ledger — exactly the
fallback Rule L1 forbids. The draft therefore describes the present as a change.

### The authorship rule it calls new is already enforced, more strictly

Rule B1 requires "at least one authorization that is a signature made under the
key its `from_did` names". `ReferenceDispatcher::verify_all` already enforces
that `from_did` names the signing key, refusing with `SenderSignerMismatch`, and
replaces it with `SignerNotBound` when a key registry is present. Three
divergences matter:

- the draft declares the rule new when it is not;
- it mandates `AuthorizationFailed` where the code has two purpose-built
  variants;
- it mandates a **weaker** rule — "the author is among the signers", which
  admits a co-signature by another identity — where the code requires **every**
  signature authorization to be named by `from_did`;
- it mandates comparison by `identity_dids_equal_checked`, a string comparison,
  where the code deliberately compares **by key** and its own comment says string
  equality "would refuse a canonical sender naming a signature-form signer".

### Rule B2 violates RFC-0873 Rule F5

B2 requires recovering the key from `from_did`. RFC-0873 Rule F5 says a
component "MUST NOT decode a key out of a DID, and MUST NOT treat a canonical
DID as key-bearing". RFC-0873 Rule F2 only _permits_ the signature form in
`from_did`; the dispatcher admits both spellings. So for a canonical-form
`from_did` no key is recoverable, and §3.3 step 3 and H3 have no input. AC5 is
therefore not implementable either.

### Rule L3 orders a glue crate to bridge an API that no longer exists

L3 requires translating "the Stoolap ledger's raw-byte API to the trait's typed
one (`WireDid`, `MacaroonId`, `Dqa`)". `StoolapSpendLedger::seed/try_deduct/balance`
already take `&AuthenticatedIdentity` and call `require_derived_holder`; the
module's raw-byte doc is stale. The `SpendLedger` trait takes
`&AuthenticatedIdentity`, **not** `WireDid`. The real gap is that
`StoolapSpendLedger` does not `impl SpendLedger`, uses its own error type, and
takes `macaroon_id: &[u8]` — none of which L3 names.

### Rule H5's disambiguation argument is false

H5 claims the two payload forms "are unambiguous because the sixth field has a
fixed width and the first five do not". `WireDid` is a length-prefixed `String`,
so it is variable width, and `query_model` is already variable width. The tree
also ships a **seven**-field form, which H5 does not mention.

### The version label collides

The draft's Status says it amends "RFC-0862 (v1.3.0 / v2.0.12 line)". The
accepted writer-election file reads v2.0.17 and is titled RFC-0862 v1.4.0, and
its v2.0.13, v2.0.14 and v2.0.16 amendments post-date this draft. Two accepted
files carry number 0862, and one of them has its own v1.3.1 row — so this
document's title and filename collide with a version that already exists.

### The rules collapse four failures into one error

F1, F2, H2 and B1 all resolve to `ProtocolError::AuthorizationFailed`, and F2
names no error at all. The tree distinguishes them deliberately —
`SpendLedgerError::{NoKeySupplied, ProofInvalid, UnknownHolder,
InsufficientBalance, Identity, Storage}` — with comments stating that flattening
"hides the attack behind a miss". An operator could not tell a misconfiguration
from an attack from an empty balance.

### Several acceptance criteria are already satisfied

AC1, AC2, AC7, AC10 and AC11 hold against code in the tree today. AC3 names a
`holder_did` field that does not exist. AC5 is unimplementable. So the criteria
mix new work with regression guards and already-landed work, without saying
which is which.

### The four missions are not independent

The draft claims its four missions "are independent and may be claimed
separately". The payload cross-check is sound only given B1; the drain-site
injection has nothing to inject until a `SpendLedger` implementation other than
`InMemorySpendLedger` exists; and the drain-site mission is already done.

## What must be true when this closes

This is a **decision**, not an implementation, and it belongs to a human:

- **Re-baseline** the draft against RFC-0975, RFC-0976 and RFC-0979, stating
  whether `holder_did` supersedes, duplicates or is removed in favour of
  `holder_public_key` and `holder_proof`; or
- **Withdraw** it, recording that the substrate answered the wallet's asks
  through RFC-0975 and RFC-0976, and that the remaining real work is the
  no-ledger refusal and the `SpendLedger` implementation gap; or
- **Split** it, keeping only the rules that are genuinely new.

Whichever is chosen, the draft must not be accepted while its Status claims an
amendment to RFC-0965 that no section makes, lists RFC-0873 as Optional when
its rules are mandatory for B2 and H2–H4, omits RFC-0875 and RFC-0872 entirely,
and omits RFC-0975, RFC-0976 and RFC-0979.

## Acceptance criteria

- [x] AC1 — the decision is recorded: **withdraw**. See §Decision recorded.
- [ ] AC2 — no mission is created against the draft's four Condition 2 missions
      while its premises are false.
- [ ] AC3 — the draft's Status, §Motivation, §3.1–§3.4, §4, §5 and §8 are
      either rewritten against the current tree or the draft is withdrawn.
- [ ] AC4 — the version label is disambiguated from the other accepted 0862
      file's v1.3.1.
- [ ] AC5 — the dependency list names RFC-0872, RFC-0873, RFC-0875, RFC-0975,
      RFC-0976 and RFC-0979 with their real relationship, and drops the
      RFC-0965 amendment claim unless a section makes it.
- [ ] AC6 — each acceptance criterion is marked as new work, a regression guard,
      or already satisfied.

## Out of scope

Implementing the spend ledger, the holder rule or the glue crate. The node-path
plan's Workstream D, which schedules this draft's promotion and must not
schedule it until this mission closes.

## Verification

Every claim above was re-checked first-hand against the tree rather than
carried over from the lens reports, and each one holds:

- `PaidQueryRequest` has **seven** fields, including
  `holder_public_key: Option<[u8; 32]>` and `holder_proof: IdentityProof`.
- RFC-0873 Rule F5 reads "It MUST NOT decode a key out of a DID, and it MUST
  NOT treat a canonical DID as key-bearing", and names the paid-query
  payload's key and key-holder proof.
- The `SpendLedger` trait takes `&AuthenticatedIdentity`, not `WireDid`;
  `StoolapSpendLedger::{seed, try_deduct, balance}` also take
  `&AuthenticatedIdentity` and call `require_derived_holder`, and take
  `macaroon_id: &[u8]` where the trait takes `&MacaroonId`.
- `SpendLedgerError` in `octo-paid-query` carries the six variants named
  above, with the "hides the attack behind a miss" reasoning in the enum and
  in its `From` impls.
- The draft's quoted docstring ("This always refuses") and the
  `WireDid::new(String::new())` substitution it describes appear **nowhere**
  in the tree, though `crates/octo-wallet-node/src/handlers/paid_query.rs`
  exists and post-dates the draft.
- Accepted RFC-0975 and RFC-0976 both still say the payload "carries no
  holder at all" — true of the state the draft was written against, and
  superseded by the key and proof those same RFCs introduce. That is the
  draft's premise failing against the tree it amends, stated by the tree
  itself.

## Related

The round-1 findings are recorded **in this mission**, which is the tracked
artifact. The two-lens review write-up is a local `docs/reviews/` scratchpad,
which is gitignored and therefore not a citable dependency — a tracked
document must not take its evidence from a path no clone can resolve.

- `missions/deferred/the-persistent-spend-ledger-cannot-be-injected-so-production-runs-in-memory.md`
- `missions/deferred/two-accepted-rfcs-take-their-normative-spec-from-a-gitignored-review.md`

## Decision recorded

**Decision: withdraw.** Recorded 2026-12-06 under the user's standing
authorization to decide on known criteria. The three options were weighed
against the tree:

**Withdraw — chosen.** Every load-bearing rule in the draft is either
already satisfied differently or already tracked elsewhere:

- The holder question the draft exists to answer is **already answered**.
  RFC-0975 and RFC-0976, both Accepted, specify the holder as derived from
  a key the payload carries plus a key-holder proof, and RFC-0873 Rule F5
  mandates that a spend-ledger row's holder DID be the canonical DID
  derived from the holder's key. The tree implements it: `PaidQueryRequest`
  carries `holder_public_key` and `holder_proof`, and the ledger's
  `require_derived_holder` refuses anything it cannot derive. The draft's
  Rule H2 would add a **second** holder assertion beside them.
- The drain-site mission is **already done** — `WalletNode::handle_envelope`
  matches `self.config.spend_ledger` and calls `with_ledger`.
- The glue crate targets an API that **no longer exists**; the trait takes
  `&AuthenticatedIdentity`, not `WireDid`, and the raw-byte doc is stale.
- The residual work that is genuinely open — the `None` arm installing an
  in-memory ledger, and `StoolapSpendLedger` not implementing
  `SpendLedger` — is **already tracked** by
  `missions/deferred/the-persistent-spend-ledger-cannot-be-injected-so-production-runs-in-memory.md`.

**Re-baseline — rejected.** Re-baselining means rewriting §3.1 to §3.4, §4,
§5 and §8 against RFC-0975, RFC-0976 and RFC-0979. But the sections are not
merely stale: Rule B1 mandates a **weaker** authorship rule than the code
already enforces, Rule B2 violates RFC-0873 Rule F5 outright, and Rule H5's
disambiguation argument is false on its own terms. Rewriting them against
the current tree yields rules the tree already satisfies, which is a
regression guard, not an RFC.

**Split — rejected.** Splitting keeps "only the rules that are genuinely
new". The candidate remainder is the no-ledger refusal and the
`SpendLedger` implementation gap, and both are already tracked by a
deferred mission. A split would produce an RFC whose entire content
duplicates an existing mission.

### What withdrawing requires

**Performed 2026-12-07, under explicit human authorization.** The mechanical
move of `rfcs/archived/networking/0862-v131-spend-ledger-and-the-holder-rule.md`
into `rfcs/archived/` was originally left to a human, per BLUEPRINT's
assignment of the RFC lifecycle, and this mission recorded the decision
without performing it. The maintainer subsequently authorized the archive
explicitly, so the move has been carried out: the file now sits in
`rfcs/archived/networking/` with Status **Rejected (2026-12-07). Withdrawn.**

The two claims this decision rests on were re-verified against the tree
rather than taken from this mission's text: `PaidQueryRequest` in
`crates/octo-paid-query/src/lib.rs` does carry seven fields including
`holder_public_key: Option<[u8; 32]>` and a required `holder_proof:
IdentityProof`, and `crates/octo-wallet-node/src/node.rs` does match
`self.config.spend_ledger`. The draft's premises are false as recorded.

The requirement below was met in the archived file's own Status.

Withdrawal must also record, in the archived file's own Status, that the
substrate answered the wallet's asks through RFC-0975 and RFC-0976, so a
later reader does not re-derive the holder question from scratch.

### What this decision does not license

It does not license accepting any of the draft's four Condition 2 missions,
and it does not close the persistent-ledger work. The deferred mission
remains the live record of that gap.
