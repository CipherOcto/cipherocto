# RFC-0862 v1.3.1 — The Persistent Spend Ledger and the Holder Rule

## Status

**Rejected (2026-12-07). Withdrawn.** This draft was moved to
`rfcs/archived/` after its round-1 adversarial review found its foundational
premises false against the tree it amends. The review is recorded in
`missions/open/rfc-0862-v131-is-written-against-a-tree-that-no-longer-exists.md`.

**The substrate already answered the wallet's asks through RFC-0975 and
RFC-0976.** A later reader must not re-derive the holder question from
scratch: the holder is **derived** from a key the payload carries plus a
key-holder proof, and possession is a precondition rather than a call. This
draft's central premise — that `PaidQueryRequest` carries no holder — is
false against the tree. The struct has seven fields, including
`holder_public_key: Option<[u8; 32]>` and a **required** `holder_proof:
IdentityProof`, and the handler derives the identity and verifies possession
before touching the ledger.

**What was withdrawn, and why it is not re-baselined.** Re-baselining would
mean rewriting §3.1 to §3.4, §4, §5 and §8 against RFC-0975, RFC-0976 and
RFC-0979. The sections are not merely stale: Rule B1 mandates a **weaker**
authorship rule than the code already enforces, Rule B2 violates RFC-0873
Rule F5 outright, and Rule H5's disambiguation argument is false on its own
terms. Rewriting them against the current tree yields rules the tree already
satisfies, which is a regression guard, not an RFC. Splitting was rejected
for the same reason: the candidate remainder duplicates an existing deferred
mission.

**Rule H2 contradicted an Accepted RFC.** The draft's `holder_did: WireDid`
sixth field adds a **second** holder assertion beside the existing key and
proof, and RFC-0975 is Accepted and senior to this draft. A draft cannot
contradict an Accepted RFC without saying so.

**This withdrawal does not license** accepting any of the draft's four
Condition 2 missions, and it does not close the persistent-ledger work. The
deferred mission remains the live record of that gap.

---

**Former status, retained for history.** Draft (2026-11-27). Amendment to
RFC-0862 (v1.3.0 / v2.0.12 line) and RFC-0965 (the capability extension
format), and a binding amendment to RFC-0871's envelope authorization rule.

**Why it is a draft and not a mission:** the question this amendment answers
— _which holder's row does a paid query charge?_ — is a **wire** question.
The substrate has three facts that make a paid query non-functional today,
and only one of them is a code change. The other two are decisions that
belong to an RFC, and this document is that decision.

**Origin of the ask.** The specification that prompted this amendment is
the wallet's — `a-persistent-spend-ledger-and-a-paid-query-that-names-its-holder`
in the wallet repository, at version 3.0, which was itself corrected by an
adversarial review. The wallet is a UI over this substrate, and it asked
for this rather than implementing a second spend ledger of its own. This
amendment is the substrate's answer.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

This amendment makes a prepaid budget spendable, and it says **whose** row
is charged. It does three things:

1. **It names the holder.** A `PAID_QUERY_VERIFY` request carries the
   holder's **canonical DID**, and the holder is the **author of the
   envelope** — the identity whose key signed it. The substrate's envelope
   rule is amended so that the author is bound to its signature
   (§3.1), which is what makes a _derived_ holder sound rather than
   forgeable.
2. **It makes the ledger persistent and injectable.** The spend ledger's
   production backend is the Stoolap one RFC-0862 already specifies; this
   amendment names the glue crate that lets it satisfy the typed trait, and
   it requires the wallet node's **drain** site to read the configured
   ledger exactly as its **seed** site already does (§4).
3. **It refuses, rather than guessing.** A node with no ledger configured
   MUST refuse a paid query. The in-memory ledger MUST NOT answer "proceed"
   for a holder it has no row for (§5).

## Dependencies

**Requires:**

- RFC-0862: Writer Election + Bootstrap Integration (the spend-ledger
  substrate, the canonical-validation convention, and the layer discipline
  this amendment's glue crate obeys)
- RFC-0871: Specialized Node Protocol Envelope (the envelope, its
  authorization vector, and §Adversary Analysis A6)
- RFC-0965: Capability Extension Format (the `PaymentCaveat` the budget is
  carried in)

**Optional:**

- RFC-0873: DID String Forms and Migration (the canonical form, which is
  the ledger's row key)

## Design Goals

| Goal                                  | Target                                                                              | Metric                                                                                                                                 |
| ------------------------------------- | ----------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| **G1: Per-holder isolation**          | a paid query charges exactly one holder's row, and no other holder's row is touched | two holders seeded, one charged, the second untouched — asserted by a test                                                             |
| **G2: The charge is authenticated**   | the row charged is the row of the identity that made the request                    | an envelope whose `from_did` names one identity and whose signature is made with another key is refused before any ledger is consulted |
| **G3: The budget survives a restart** | a seeded balance is still there after the node restarts                             | seed, restart, drain — asserted by a test                                                                                              |
| **G4: No ledger-less "proceed"**      | a node that cannot charge refuses                                                   | a node with no ledger configured refuses the paid query; a node with an empty in-memory ledger refuses it too                          |
| **G5: One row per identity**          | the two forms of one identity are one row                                           | the row key is the canonical form, and the signature form is never a key                                                               |

## Motivation

Three facts, in the order they matter.

### 1. The payload carries no holder, so there is nothing to charge

`PaidQueryRequest` is `{macaroon_id, caveat, query_cost, query_model,
now_unix_ms}`. There is no holder in it, and the handler says so plainly:

> **This always refuses.** The `PAID_QUERY_VERIFY` envelope carries no
> holder DID, so there is no holder to charge, and this boundary is exactly
> where RFC-0862 puts canonical holder validation: _"canonical validation
> lives at the wallet-node boundary"_ (RFC-0862). Substituting an empty DID
> here is not that validation.
>
> — `crates/octo-wallet-node/src/handlers/paid_query.rs`

That refusal is correct, and it is deliberate: the handler used to
substitute `WireDid::new(String::new())` and call `try_deduct` with it.
RFC-0862's substrate accepts an empty `holder_did` as a valid, distinct
key — TV-0862-14 pins exactly that — so the fallback did not produce
`UnknownHolder`. It produced **a draw against a shared, holder-less pool**.

### 2. The drain site is not injectable, so the production node drains memory

The **seed** site reads the configured ledger:

```rust
// crates/octo-wallet-node/src/node.rs
match self.config.spend_ledger.as_ref() {
    Some(ledger) => MintHandler::with_ledger(identity, registry, ledger.clone()).handle(&req),
    None => MintHandler::new(identity, registry).handle(&req),
}
```

The **drain** site does not:

```rust
// crates/octo-wallet-node/src/node.rs
PaidQueryVerifyHandler::new().handle(&req)
```

and `new()` is the in-memory backend. The handler's own documentation says
the whole of it: "**The only implementation of the trait is
`InMemorySpendLedger` … The Stoolap-backed ledger this was written for does
not implement `SpendLedger` and cannot be injected yet. The production node
uses `new()`.**"

So the budget a node seeds is not the budget it drains, and the budget that
survives a restart is not the budget that is charged.

### 3. The order of those two facts matters

The refusal happens **before** the ledger is consulted. So the ledger is
not the blocker yet: a perfectly injected, perfectly persistent ledger
changes nothing until the holder question is settled. Fixing the injection
alone would not make a single paid query work; it would only make the
remaining fix possible.

That is why this amendment answers the holder question **first**, and why
the injection and the persistence are §4 rather than §3.

## Roles and Authorities

| Role              | Identifier                                           | Authority Scope                                                            | Lifecycle                        | Source/Ref |
| ----------------- | ---------------------------------------------------- | -------------------------------------------------------------------------- | -------------------------------- | ---------- |
| **Holder**        | the canonical DID of the key that signed the request | read + spend, over its own row only                                        | stateless — a row, not a process | §3         |
| **Issuer**        | the node that minted the capability                  | write — seed the holder's row                                              | stateless per seed               | RFC-0965   |
| **Ledger**        | the `SpendLedger` implementation behind the boundary | write — seed and deduct                                                    | per-node process                 | RFC-0862   |
| **Node operator** | the operator of the wallet node                      | none over the holder's row — it configures _which_ ledger, not _whose_ row | stateless                        | §4         |

**Authorities.**

| Action              | Granted by                               | Scope                               | Expiry                            | Audit trail          |
| ------------------- | ---------------------------------------- | ----------------------------------- | --------------------------------- | -------------------- |
| Seed a row          | the mint path, under the `PaymentCaveat` | one `(holder_did, macaroon_id)` key | the caveat's `expires_at_unix_ms` | the ledger's own row |
| Deduct from a row   | a paid query whose author is the holder  | one `(holder_did, macaroon_id)` key | the caveat's expiry               | the ledger's own row |
| Refuse a paid query | anything else                            | none                                | —                                 | the refusal          |

**Out of scope.** Who may _grant_ a budget to a holder — the payment
caveat's asset, the settlement path, the market — is RFC-0965's and
RFC-0959's business. This amendment is about the **charge**, not the
**grant**.

**Role transitions.** None. The holder is an identity, not a process; it
holds a row, and the row's lifecycle is the caveat's.

## Specification

### 3.1 The envelope's author is bound to its signature (amends RFC-0871)

RFC-0871 §Adversary Analysis A6 gives the authorization vector its rule:
**every** authorization in it must verify, and a failure of any one refuses
the envelope. This amendment adds one rule to the same set.

> **Rule B1 (authorship).** An envelope MUST carry at least one
> authorization that is a signature made under the key its `from_did` names.
> An envelope whose authorizations are all made by other identities MUST be
> refused with `ProtocolError::AuthorizationFailed`.
>
> **Rule B2 (the key a DID names).** The key an envelope's `from_did` names
> is recovered from the `from_did` itself, which carries the **signature
> form** (RFC-0873 Rule F2). An authorization's `signer_did` names its key
> in the same form. "The same identity" is decided by the substrate's own
> comparison, `octo_ident::identity_dids_equal_checked` (RFC-0873 Rule F4),
> and a comparison that **cannot be made** is a refusal — not a `false`.

**Why this is needed here.** Without B1, `from_did` is a free-text field
that the signature does not cover in any binding sense: the verifying key
comes from `signer_did` alone, the signed preimage carries `from_did` as
text, and nothing requires the two to name the same identity. A sender
could therefore name any identity in `from_did` and sign with its own key —
and, under a derived-holder rule, the **named** identity's row would be
the one charged. B1 closes that.

**Why B1 is not stricter.** Every signature authorization need not be the
author's: a co-signature by a second identity is a legitimate thing for an
envelope to carry. What must hold is that the **author** is among the
signers. A wallet's stricter rule — every signature must be the author's —
is a valid subset of this one.

**This amendment does not change the wire form.** No field is added, no
field is removed, and the preimage is unchanged. It changes which
envelopes are admitted.

### 3.2 The holder of a paid query (the holder rule)

> **Rule H1 (the holder is the author).** The holder a paid query charges is
> the identity whose key signed the request envelope — the envelope's
> author, as bound by Rule B1. The holder's **canonical DID** is the
> ledger's row key.
>
> **Rule H2 (the payload's holder is a cross-check).** A
> `PAID_QUERY_VERIFY` request MAY carry an explicit `holder_did` field. When
> it is present, it MUST equal the author's canonical DID, compared with
> `identity_dids_equal_checked`; a mismatch MUST be refused with
> `ProtocolError::AuthorizationFailed` and no ledger row is touched. The
> field is **redundant by construction**: it can confirm, and it cannot
> redirect.
>
> **Rule H3 (the row key is the canonical form).** The ledger's row key is
> the holder's **canonical** DID (RFC-0873's identity form). The **signature**
> form is never a row key. The two forms are byte-indistinguishable to a
> decoder, so the boundary canonicalizes the author's DID **before** the row
> is touched.
>
> **Rule H4 (one identity, one row).** Two forms of one identity MUST NOT
> be two rows. This follows from H3 and is asserted by a test that seeds one
> row under the canonical form and drains it with a request whose author
> names the same identity.

**The payload change.** `PaidQueryRequest` gains one field:

```rust
// crates/octo-paid-query/src/lib.rs (amended)
pub struct PaidQueryRequest {
    pub macaroon_id: MacaroonId,
    pub caveat: PaidQueryCaveat,
    pub query_cost: Dqa,
    pub query_model: String,
    pub now_unix_ms: u64,
    /// NEW. The holder this query charges.
    ///
    /// The holder is derived from the request's authenticated author
    /// (Rule H1), so this field cannot redirect the charge — it can only
    /// confirm it (Rule H2).
    pub holder_did: WireDid,
}
```

**This is a wire change, and the dual-parse is specified.** The payload is
borsh-encoded and its fields are positional, so a sixth field is not
"additive" on the wire: the five-field encoding and the six-field encoding
are two different byte strings. The decoder therefore accepts **both**, and
the two are unambiguous because the sixth field has a fixed width and the
first five do not:

> **Rule H5 (the payload's two forms).** A `PAID_QUERY_VERIFY` payload is
> decoded as the six-field form when the buffer holds the trailing holder
> field, and as the five-field form otherwise. The five-field form is the
> **legacy** form: a sender that has not adopted this amendment sends no
> holder, and the boundary derives it. The six-field form is the **current**
> form: the sender asserts the holder, and the boundary checks it. **Both
> paths produce the same row**, because in both the row is keyed by the
> derived holder (Rule H1) and the asserted holder can only confirm it
> (Rule H2).

A receiver that has not adopted this amendment does not understand the
six-field form, so this amendment's adoption is a **fleet-wide** change
rather than a rolling one: the new payload is understood only after the
peers have adopted it. That is stated here rather than hidden, because a
"purely additive" claim would be false.

**Why the field exists at all, if the holder is derived.** Two reasons, and
the second is the important one. First, it makes the **charged party
explicit** on the wire, so an operator reading a request can see who is
being charged without reconstructing the derivation. Second, it is the
**cross-check**: a sender that asserts a holder other than its own is
refused before any row is touched (Rule H2), which is a property the
derived rule alone cannot have — a derived holder is always "right" by
construction, and can never disagree.

### 3.3 What the handler does, in order

The `PAID_QUERY_VERIFY` boundary, in this order:

1. **Verify the request** — the caveat, the cost, the model and the clock,
   exactly as today (`verify_paid_query`).
2. **Authenticate the author** — Rule B1. The envelope's author is bound to
   its signature before the ledger is consulted. _The ledger is not touched
   before this._
3. **Derive the holder** — Rule H1: the author's canonical DID.
4. **Cross-check the asserted holder** — Rule H2, when the payload carries
   one.
5. **Drain** — `try_deduct(canonical_holder, macaroon_id, query_cost)` on
   the **configured** ledger (§4). Atomic per key, as the trait already
   requires.
6. **Answer** — `Proceed` with the remaining balance, or `Reject` with the
   reason. A `Reject` never mutates the row.

### 3.4 System architecture

```mermaid
graph TB
    Q[Paid query request] --> D[Dispatcher: RFC-0875 check set]
    D --> B[Rule B1: the author is bound to its signature]
    B --> H[Rule H1/H3: the holder is the author's canonical DID]
    H --> X[Rule H2: the asserted holder is cross-checked]
    X --> L[try_deduct on the configured SpendLedger]
    L --> S[(Stoolap spend_ledger table)]
```

## 4. The persistent ledger and the drain site

> **Rule L1 (the drain site reads the configured ledger).** The wallet
> node's paid-query path MUST read `WalletNodeConfig::spend_ledger`, exactly
> as its mint path does. A node with no ledger configured MUST refuse the
> paid query; it MUST NOT fall back to an in-memory ledger.
>
> **Rule L2 (the production backend is the Stoolap one).** RFC-0862's
> production drain substrate is the Stoolap-backed spend ledger, keyed
> `(holder_did, macaroon_id)`, with the per-instance `drain_lock` and the
> fail-closed behaviour when an external `flock` holds
> `.spend_ledger.lock` (TV-0862-11b). It MUST be the backend a production
> node drains.
>
> **Rule L3 (the glue crate).** RFC-0862 §Layer discipline names the
> extension point: "**A glue crate is the documented extension point if a
> typed-API surface becomes necessary.**" The glue crate MUST:
>
> - be a **crate of its own**, above both `quota-router-storage` and
>   `octo-paid-query`, and depend on both — the raw-byte API exists
>   precisely so that `octo-paid-query` does not depend on
>   `quota-router-storage`, and a dependency edge between the two would be
>   the cycle RFC-0862 refuses;
> - translate the Stoolap ledger's raw-byte API to the trait's typed one
>   (`WireDid`, `MacaroonId`, `Dqa`), and canonicalize the holder's DID to
>   the canonical form **before** the row is touched (Rule H3);
> - preserve the trait's **atomicity per `(holder_did, macaroon_id)` key**,
>   which the trait states and the implementation must honour.

The trait's three methods — `seed`, `try_deduct`, `balance` — are exactly
the surface a persistent backend needs, and the trait is dyn-friendly. The
glue crate implements it; no second trait is introduced.

## 5. What a node that cannot charge does

> **Rule F1 (no ledger-less proceed).** A node with no ledger configured
> MUST refuse a paid query with `ProtocolError::AuthorizationFailed` naming
> the missing ledger. It MUST NOT answer "proceed".
>
> **Rule F2 (an unknown holder is a refusal).** A ledger that holds no row
> for the holder MUST refuse the query. The empty in-memory ledger is such
> a ledger, and "proceed" is not an answer it may give.
>
> **Rule F3 (no partial charge).** A refusal MUST NOT mutate the row. The
> drain is atomic per key, and a failed drain leaves the balance untouched.

**Why this is spelled out.** The refusal is the safe answer, and it is
also the _honest_ one: a node that cannot charge has no basis for saying
the holder may proceed. The hazard this amendment exists to prevent is a
node answering "proceed" against a row it does not have, because that
converts a missing capability into a wrong charge.

## 6. Adversary Analysis

**A1 — Forging a charge against another holder.** An attacker sends a
request whose `from_did` names the victim and whose signature is made with
the attacker's key. Rule B1 refuses it: no authorization is made under the
key the `from_did` names. Rule H2's field cannot help the attacker, because
the field is compared against the _derived_ holder, not trusted.

**A2 — Two rows for one identity.** An attacker presents the same identity
in the signature form in one request and in the canonical form in another,
hoping for two rows and a double spend. Rule H3 canonicalizes at the
boundary, so both requests address one row, and the drain is atomic per
key.

**A3 — The empty holder as a shared pool.** An attacker seeds the
empty-holder row and then sends unpaid queries. Rule F2 refuses: the empty
holder is a valid _storage_ key (RFC-0862, TV-0862-14) but it is never an
_author's_ canonical DID, because a canonical DID is derived from a key and
an empty key is not one.

**A4 — A drain against a node that cannot charge.** The attacker reaches a
node with no ledger configured and expects "proceed". Rule F1 refuses, and
Rule F3 leaves any row untouched.

**A5 — Replay of a paid query.** The same request replayed must not charge
twice — or, if it does, it must not exceed the budget. The envelope
dispatcher's `(from_did, nonce)` window (RFC-0875 Rule G5.15) refuses the
replay before the handler runs. The drain's atomicity is the second line,
not the first.

**A6 — A "proceed" that drains the wrong row because two nodes disagree.**
Two nodes hold two ledgers and disagree about the balance. The ledger is
per-node and the drain is per-key atomic on a node; cross-node balance
agreement is the settlement layer's business (RFC-0959), and this
amendment does not pretend otherwise.

## 7. Acceptance Criteria

- [ ] **AC1 (G2).** An envelope whose `from_did` names one identity and
      whose signature is made with another key is **refused** by the
      dispatcher, before any handler runs. _(This is the binding rule, and
      it is the one that makes the derived holder sound.)_
- [ ] **AC2 (G2).** An envelope carrying **only** co-signatures — none of
      them the author's — is refused.
- [ ] **AC3 (H2).** A paid query whose payload carries a `holder_did` that
      is **not** the author's canonical DID is refused, and **no** row is
      touched.
- [ ] **AC4 (H1, G1).** Two holders are seeded, one is charged, and the
      second's row is **untouched** — asserted by a test. Per-holder
      isolation has no test anywhere today, because there has never been a
      way to say which holder is being charged.
- [ ] **AC5 (H3, G4).** The same identity in the canonical form and in the
      signature form addresses **one** row: seeded under one, drained by the
      other.
- [ ] **AC6 (G3).** A seeded balance **survives a restart** of the node, and
      the production path drains the **injected** ledger — asserted by a
      test that seeds, restarts, and drains.
- [ ] **AC7 (L1).** The drain site reads `self.config.spend_ledger`: a node
      configured with a persistent ledger drains **that** ledger and not
      `InMemorySpendLedger`. _(A node with no ledger configured still
      refuses — AC1 of the refusal rule below.)_
- [ ] **AC8 (L3).** The glue crate exists, is a crate of its own above
      both, and translates the Stoolap ledger's raw-byte API to the trait's
      typed one — with the canonical DID as the row's key.
- [ ] **AC9 (F1).** A node with no ledger configured **refuses** the paid
      query, and the refusal names the missing ledger.
- [ ] **AC10 (F2).** A node with an empty in-memory ledger **refuses** the
      paid query rather than answering "proceed".
- [ ] **AC11 (F3).** A refused query leaves the holder's balance unchanged.

## 8. What this amendment does not change

- **The ledger's schema.** RFC-0862's `spend_ledger` table, keyed
  `(holder_did, macaroon_id)`, is unchanged. Only the _form_ of the key is
  pinned (canonical, never the signature form), and that is a rule about
  what callers pass, not a schema change.
- **The caveat.** `PaymentCaveat` and its budget, model and expiry are
  unchanged. The budget is still minted by the issuer and seeded by the
  mint path.
- **The drain's atomicity.** It is the trait's existing requirement, and
  the glue crate preserves it. This amendment does not strengthen it.
- **The cross-node balance.** Settling one holder's balance across nodes is
  RFC-0959's subject.
- **The empty holder as a storage key.** RFC-0862's rule stands: it is a
  valid, distinct key. What changes is that it is never the key a _charge_
  uses.

## 9. Version History

| Version | Date       | Change                                                                                                                                                                     |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.3.1   | 2026-11-27 | Initial draft of this amendment: the holder rule (H1–H4), the authorship binding (B1–B2), the persistent ledger and the drain site (L1–L3), and the refusal rules (F1–F3). |

## 10. The ask this answers

The wallet's specification `a-persistent-spend-ledger-and-a-paid-query-that-names-its-holder`
(version 3.0, itself corrected by an adversarial review) asked for four
things. This amendment answers three of them and **declines** the fourth,
and the declining is the interesting part:

| the wallet's ask                           | this amendment                                                                                                      |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- |
| the glue crate RFC-0862 names              | **Rule L3** — a crate of its own, above both, translating the raw-byte API to the typed one                         |
| the drain site reads the configured ledger | **Rule L1** — and a node with no ledger refuses rather than falling back                                            |
| bind `from_did` to the signing key         | **Rule B1** — the author must be among the signers                                                                  |
| settle the holder rule                     | **Rules H1–H5** — the holder is the author, the asserted holder is a cross-check, the row key is the canonical form |

The fourth ask — "which form names the holder" — the wallet's review had
already corrected once. Its first answer was that the holder is **derived**
from the envelope, which the review found **forgeable**, because the
dispatcher never required `signer_did == from_did`. This amendment keeps the
derived rule and **closes the hole it was derived through**: with Rule B1
in force, the author's key is bound to the envelope, so the derivation is
sound. The payload's holder field is then a **cross-check** rather than the
source of truth — which is the property the wallet's review asked for, and
which no derived-only rule can have.

The wallet's remaining acceptance criteria — per-holder isolation, and a
seeded balance surviving a restart — are this amendment's AC4 and AC6.

## 11. Promotion Path

**Condition 1 — the RFC review.** The amendment needs a multi-round
adversarial review of its own before it may be accepted. It changes a
security boundary (who may charge a row), and a change of that kind is not
accepted on the strength of the asker's review alone.

**Condition 2 — the missions.** Acceptance creates missions for: the
authorship binding in the dispatcher; the payload field and the handler's
new order; the glue crate; and the drain-site injection. The missions are
independent and may be claimed separately.

**Condition 3 — the wallet.** The wallet holds no ledger of its own, and
this amendment does not ask it to. When this amendment is accepted, the
wallet passes the substrate's persistent ledger into
`WalletNodeConfig::spend_ledger` and the wallet's battery grows two rows:
ask a peer to mint a capability with a prepaid budget, and ask a peer
whether a query may be paid against it.
