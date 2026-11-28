---
name: 0975b-paid-query-payload-derives-the-ledger-holder
description: "The spend ledger keys a prepaid balance by holder_did, and both the write API and the drain API take that value as a caller-supplied string, so the path that decides which row is charged decides it by spelling — while the canonical DID and the signature DID are byte-indistinguishable, so the ledger's check proves the vocabulary and not the canonicality. RFC-0975 makes both APIs take an authenticated identity, and it requires the phase to evaluate the competing design first: re-key the ledger by the capability id and the split cannot happen at all."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0975
    - RFC-0976
    - 0976a-derived-identity-and-key-holder-proof
---

# Mission `0975b-paid-query-payload-derives-the-ledger-holder`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 1
(the paid-query payload)** and carries its acceptance criterion TV-0975-2.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the derived
  identity and the proof the payload carries.

Missions that depend on this one:

- `missions/claimed/0975e-artifacts-take-the-key.md` — the ledger's convention is
  amended there.

## Scope

### In Scope

- The paid-query payload in `crates/octo-wallet-node/src/handlers/paid_query.rs`: it
  gains the holder's key and a key-holder proof.
- The spend ledger's write and drain APIs in
  `crates/quota-router-storage/src/stoolap_spend_ledger.rs`: both take an
  authenticated identity rather than a string.
- **The drain wiring.** Today the paid-query handler that takes a holder is
  `handle_with_holder`, it takes the holder as an out-of-band hint rather than from
  the payload, and it has **no production caller**.
- The **evaluation** of the re-key-by-capability-id alternative, recorded before any
  migration is written.

### Out of Scope

- The ledger's **schema** and its migration, which are
  `missions/claimed/0975e-artifacts-take-the-key.md`.
- The capability's own mint, which is `missions/claimed/0975a-mint-request-carries-the-holder-key.md`.
- The settlement envelope.

## Acceptance Criteria

- [x] The paid-query payload carries the holder's key and a key-holder proof, and the
      ledger row's `holder_did` **equals the DID derived from that key**.
- [x] The ledger's **write API** takes an authenticated identity. A request with no key
      is refused with `IdentityError::NoKeySupplied`, and the refusal is not reported as
      an unknown holder.
- [x] The ledger's **drain API** takes an authenticated identity too. The drain is a
      read-modify-write, not a read, so changing only the write path would leave the
      charge decided by spelling.
- [x] The **drain path is wired**: the handler that takes a holder has a production
      caller, and the balance is spendable by a presentation of the same capability.
      The vector is not claimed until this is true — a vector that asserts a property
      of a path nobody calls asserts nothing.
- [x] A proof failure on the ledger path is reported as `SpendLedgerError::ProofInvalid`
      and **never** as an unknown holder. A mapping that turns every storage error into
      a lookup miss hides the attack behind a miss.
- [x] The **re-key-by-capability-id** alternative is evaluated and the decision is
      recorded in this mission's notes. If the ledger's key becomes the capability's
      id, the split cannot happen and the migration is not needed — and that is a
      legitimate outcome of this mission, not a failure of it.

### Type Coverage

| RFC type               | Implemented by |
| ---------------------- | -------------- |
| The paid-query payload | This mission   |
| The ledger's write API | This mission   |
| The ledger's drain API | This mission   |
| The drain wiring       | This mission   |
| The re-key evaluation  | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

**The payload carries the key and the proof.** `crates/octo-paid-query/src/lib.rs`:
`PaidQueryRequest` gains `holder_public_key: Option<[u8; 32]>` and
`holder_proof: IdentityProof`, and the **proof is last** in the wire form so the
request's authorized body is a **prefix** of the wire form rather than a second
encoding of the request. `PaidQueryRequestBody` is the request without its proof,
and `PaidQueryRequest::context()` is the digest of that body under
`PAID_QUERY_REQUEST_DOMAIN` (RFC-0976 §The context).

**The holder's carrier.** `crates/octo-paid-query/src/holder.rs`: `LedgerHolder`
holds the key, the proof, the purpose and the context, and `authenticate()` derives
the identity and verifies the proof. The context is bound to the **request** by the
protocol that owns it, and it travels with the proof — a ledger that took a
caller-supplied context would let the caller choose the bytes the proof is checked
against, and a proof captured from one request would then verify in another.

**The ledger takes an authenticated identity.** `crates/octo-paid-query/src/ledger.rs`:
`SpendLedger::{seed, try_deduct, balance}` take `&AuthenticatedIdentity`, and
`crates/quota-router-storage/src/stoolap_spend_ledger.rs`: `StoolapSpendLedger`'s
write and drain paths take one too. The row's key is the DID **derived** from the
holder's key, so the row cannot be filed under a spelling. The stored-row read
(`balance_stored`) is private to the module, because a **stored** row's key is what
the migration and the operator's report exist to judge.

**The refusals keep their names.** `IdentityError` gains `NoKeySupplied` and
`NoProofSupplied`; `SpendLedgerError` gains `NoKeySupplied`, `ProofInvalid` and
`Identity`; `PaidQueryError` gains `NoKeySupplied`, `ProofInvalid`, `Identity` and
`Storage`. A storage failure is no longer reported as an unknown holder — it is a
different fact, and the two now decide differently. `From<IdentityError> for
SpendLedgerError` maps the two refusals RFC-0975 names onto their own variants and
keeps every other identity failure as `Identity`.

**The drain path is wired.** `crates/octo-wallet-node/src/handlers/paid_query.rs`:
`handle_with_holder` is **gone** — a caller that named the holder out of band chose
which row was charged, and that is the defect the path removes. `handle` is now the
drain path, it derives the identity from the payload's key, verifies the proof, and
only then charges. `crates/octo-wallet-node/src/node.rs`: the dispatcher hands the
handler the node's **configured** spend ledger, so the balance the mint seeded is
the balance the path charges.

**The vectors.** `crates/octo-wallet-node/src/node.rs`:
`envelope_paid_query_verify_drains_the_configured_ledger` measures TV-0975-2's
second half at the **production boundary** — the envelope, the dispatcher, the
configured ledger — rather than at the handler. A vector that asserts a property of
a path nobody calls asserts nothing, and this path is called by the dispatcher.

**One degree of difference from the RFC's sketch.** RFC-0975 §Algorithms draws the
ledger call as `ledger.upsert(authenticated.did(), capability, balance)` — the DID
taken off the authenticated identity. The implementation passes the **identity**
itself, so the ledger computes the row's key rather than trusting a copy of it that
the caller handed over. The RFC's prose is what the implementation follows ("the
write API and the drain API both take an **authenticated identity**"), and the
sketch is a sketch of the algorithm rather than a second specification of the
signature. The difference is one of degree: a caller that passes `authenticated.did()`
of the identity it holds gets the same row, and a caller that passes anything else
gets a row it does not own.

**The fixture that signs.** `crates/octo-algo-ed25519/src/test_helpers.rs`: an
`AuthenticatedIdentity` cannot be **built**, only **earned**, so a test fixture has
to sign. The fixture signs the substrate's own canonical body and the substrate
verifies it, so the identity a test holds is one the substrate verified rather than
one the test asserted.

## Pull Request

#

## Notes

**The economic claim, stated precisely.** The exploit is **one allowance counted
twice**, not "two budgets for one holder". Two capabilities produce two balances under
any spelling and under any key. The RFC's headline threat model is only honest if the
re-key option is on the table, which is why the evaluation is an acceptance criterion
rather than a footnote.

**Why the drain is named separately.** The write path decides which row exists; the
drain decides which row is **charged**. A change that covers only the write path
leaves the money moving by spelling.

**What must not happen.**

**Do not change only the write API.** The drain is where a charge is decided.

**Do not skip the re-key evaluation because it is cheaper to migrate.** The evaluation
is cheap. The migration is the expensive part, and it is the part that may be
unnecessary.

**The re-key-by-capability-id evaluation (RFC-0975 Phase 1's required
evaluation).** The alternative is to make the ledger's key the **capability's id**
(`macaroon_id`), keeping the holder DID as a label, so the split cannot happen at
all and the migration of stored identities is not needed. It was evaluated, and it
is **rejected**. The reasons are about what the ledger would then be, not about the
cost of the change.

**What the re-key buys.** The split this mission closes is a split of **one
holder's** balance into two rows, one per spelling of that holder's DID. Keying the
row by the capability's id removes the spelling from the key, so the split cannot
happen. That is real, and it is the reason the RFC records the option as "a serious
competing design, not dismissed".

**What it does not buy.** The economic claim is untouched by it. Two capabilities for
one holder are two balances under any keying — under the holder's DID, under the
capability's id, or under the holder's **key** — because the budget is per
capability (the caveat's budget, RFC-0957 §Algorithms). The mission's own note says
so: "two capabilities produce two balances under any spelling and under any key".
The re-key does not change that, and it does not change it for the better.

**Why it is rejected.**

1. _It moves the doubt from the key to a label; it does not remove it._ The re-key
   keeps the holder DID as a **label** on the row. That label is an **asserted
   identity string** — a string no key re-derives — in the very table RFC-0976 Rule
   G7 is about and that this family just built a gate (RFC-0976 Rule G9) and an
   unverified marker (RFC-0976 Phase 3) to handle. So the marker, the report and
   the migration classification are **still needed**: the re-key avoids the
   _re-keying_ of stored identities, not the work. It buys a ledger whose row's
   subject is a string forever, in exchange for a property that derivation gives
   for free.
2. _It changes what a drain proves_ (the RFC's own con, and the reason it says
   "whose balance is this becomes a lookup rather than a key"). Under the identity
   keying, the drain charges **the holder's** row for **that** capability, and the
   ledger can say which holder spent what. Under the re-key, one capability is one
   balance shared by whoever presents it, and "whose balance is this" becomes a
   lookup. A future multi-holder capability — one capability usable by several
   holders — has no meaning at all under a per-capability balance, and the RFC
   names that consequence as the cost.
3. _The ledger stops being about the holder._ The row's subject changes from "this
   holder's prepaid balance for this capability" to "this capability's remaining
   balance", and the operator's report on unverified identities would then be
   reporting a column the row's key says nothing about.

**The decision.** Keep the holder in the key, and take the **authenticated
identity** — which is what this mission implements. The re-key's only benefit is the
elimination of the spelling split, and the derivation of the row's key from the
holder's key eliminates it **by construction**: the row's key is not a spelling at
all, so there is nothing to split. The re-key removes the holder from the ledger's
key while the holder remains the ledger's subject, its reported identity, and the
one whose row is charged — and it hands back, as a label, the very string the rest
of this family exists to stop trusting.
