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

- [x] The envelope's holder is written from a **derived** identity, never from a
      caller-supplied string.
- [x] The settlement hash **includes** the holder. A test asserts that changing the
      holder changes the hash, and that the envelope's bytes change accordingly.
- [x] The exemption in the exception file is **corrected**: it no longer claims the
      envelope is a signed artifact. The site becomes a migration site, and its
      baseline entry is removed when the migration lands.
- [x] The envelope's `holder_did` is not a subject and not an echo: it is a **derived**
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

## Implementation

**The hash binds the holder.** `crates/quota-router-storage/src/ask.rs`:
`SettlementEnvelope::compute_settlement_hash` is the **v2.1** preimage — v2.0's
`cost_vault_id` and `chain_id` Option-encoded bytes, with the holder's DID **in the
preimage** between the timestamp and the two tags. The envelope carries no signature
field of its own, so its hash **is** its integrity: until v2.1, nothing bound the
holder to the settlement it named.

**The field says what it is.** The `holder_did` field's documentation states the
derivation chain — the holder's key → the capability's derived holder DID (bound in the
capability's caveat chain since mission 0975a) → this field → this hash — and says why
the envelope's own integrity is the binding.

**The exemption is corrected, and the site is a migration site.** The old exemption
claimed the envelope was a signed artifact that could not be re-signed. The envelope
carries no signature field, so the claim was false, and a false reason is worse than
no reason. The exemption is gone and the site is a **baseline entry** naming mission
`0975e`, which is where the stored envelopes' hashes are recomputed. The gate
(`scripts/lint-asserted-identity.py`) is the authority on that: it names the mission
that migrates the site, and a stale entry FAILS the build.

**Where the holder comes from, in this tree.** The tree contains no producer for this
envelope — it is a **record** the tree reads, verifies and replays-defends against, and
the settlement path that writes one lives outside the tree's shape. What the tree does
reach is the **chain** the holder travels: the mint derives the holder's canonical DID
from the request's key and binds it in the capability's caveat chain (mission 0975a),
`crates/quota-router-core/src/ingress/capability_verifier.rs` reads the holder DID from
the **verified token** rather than from the wire, and the settlement's holder is that
value. So the holder the envelope names is a derived identity, not a string a caller
supplied — and the envelope's hash now binds it, so a record that names a holder it
cannot derive is **detectable** rather than merely present.

**The second implementation of the hash, and the golden.** This mission's own note
warned: "Do not add the holder to the preimage without checking who computes the hash.
The tree has more than one implementation of settlement hashing. Find them all before
the change." The tree does: `crates/quota-router-core/tests/eleven_step.rs` carries a
hand-rolled reference implementation (`tv_settlement_hash_impl2`) beside the production
one, and the cross-implementation test asserts they agree byte for byte. The
reference implementation binds the holder in the same position as the production one,
and the golden fixture
(`crates/quota-router-core/tests/fixtures/exercise/eleven_step_goldens.json`) is
re-pinned for the v2.1 preimage.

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
