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

- [ ] The paid-query payload carries the holder's key and a key-holder proof, and the
      ledger row's `holder_did` **equals the DID derived from that key**.
- [ ] The ledger's **write API** takes an authenticated identity. A request with no key
      is refused with `IdentityError::NoKeySupplied`, and the refusal is not reported as
      an unknown holder.
- [ ] The ledger's **drain API** takes an authenticated identity too. The drain is a
      read-modify-write, not a read, so changing only the write path would leave the
      charge decided by spelling.
- [ ] The **drain path is wired**: the handler that takes a holder has a production
      caller, and the balance is spendable by a presentation of the same capability.
      The vector is not claimed until this is true — a vector that asserts a property
      of a path nobody calls asserts nothing.
- [ ] A proof failure on the ledger path is reported as `SpendLedgerError::ProofInvalid`
      and **never** as an unknown holder. A mapping that turns every storage error into
      a lookup miss hides the attack behind a miss.
- [ ] The **re-key-by-capability-id** alternative is evaluated and the decision is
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
