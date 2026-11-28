---
name: 0975d-settlement-envelope-binds-its-holder
description: "The settlement envelope names the holder it settles for, and nothing binds that name: the envelope carries no signature field, and its settlement hash excludes holder_did from the preimage, so the field is an unbound asserted string on a record the tree reads and writes. RFC-0975 makes the holder derived and binds it in the hash, so a record that names a holder it cannot derive becomes detectable rather than merely present."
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

# Mission `0975d-settlement-envelope-binds-its-holder`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 1
(the settlement envelope)**.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the derived
  identity the holder is written from.

## Scope

### In Scope

- `crates/quota-router-storage/src/ask.rs`: the settlement envelope's holder is written
  from a derived identity, and the settlement hash **binds** it.
- The `compute_settlement_hash` preimage, which today excludes `holder_did`.
- The **exemption** for this site, which claims the envelope is a signed artifact that
  cannot be re-signed — a claim the code does not support, since the envelope carries
  no signature field.

### Out of Scope

- The settlement **cost** and the cost's binding, which are separate questions.
- The **hash's** other preimage fields.
- The artifacts' migration, which is `missions/claimed/0975e-artifacts-take-the-key.md`.

## Acceptance Criteria

- [ ] The envelope's holder is written from a **derived** identity, never from a
      caller-supplied string.
- [ ] The settlement hash **includes** the holder. A test asserts that changing the
      holder changes the hash, and that the envelope's bytes change accordingly.
- [ ] The exemption in the exception file is **corrected**: it no longer claims the
      envelope is a signed artifact. The site becomes a migration site, and its
      baseline entry is removed when the migration lands.
- [ ] The envelope's `holder_did` is not a subject and not an echo: it is a **derived**
      value, and the envelope's own integrity is what binds it.

### Type Coverage

| RFC type                         | Implemented by |
| -------------------------------- | -------------- |
| The settlement envelope's holder | This mission   |
| The hash binding                 | This mission   |
| The corrected exemption          | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Pull Request

#

## Notes

**A bound field and a present field are different things.** The envelope names a holder
today, and the tree reads that name as an identity. But a name that nothing binds is a
label: change it and the hash does not move, so the record can say one thing and mean
another. Binding it in the preimage is what turns the label into a commitment.

**What must not happen.**

**Do not add the holder to the preimage without checking who computes the hash.** A
preimage change is a wire change for everything that computes it, and the tree has
more than one implementation of settlement hashing. Find them all before the change.

**Do not leave the old exemption reason in place.** An exemption whose stated reason is
false is worse than no exemption, because a reader trusts it.
