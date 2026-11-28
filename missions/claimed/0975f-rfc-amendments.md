---
name: 0975f-rfc-amendments
description: "RFC-0975 changes what four other RFCs say — RFC-0873's Rule F5, its Rule F8, its migration mechanism, RFC-0862's no-DID-validation convention and RFC-0957's mint — and the house rule is that an amendment set is stated once, consistently, with replacement text. This mission applies the replacements those two RFCs already carry, so the documents and the code stop disagreeing."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0975
    - RFC-0976
---

# Mission `0975f-rfc-amendments`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 3
(the amendments)**.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the substrate
  half, which amends RFC-0873's §A1.1 in its own right.
- Every other RFC-0975 mission, whose behaviour the amendments describe.

## Scope

### In Scope

- The in-place amendments to **RFC-0873** (Rule F5, Rule F8, §Data Migration Mechanism
  item 5, and the FW-4 closure), **RFC-0862** (§No-DID-validation convention) and
  **RFC-0957** (§Mint), in the replacement text RFC-0975 states once, in its §Status.
- The version-history rows and the status headers that carry them.

### Out of Scope

- **RFC-0873 §A1.1** and the non-32-byte-key audit row. Those are **RFC-0976's**
  amendment, and RFC-0976 states them once in its own §Status.
- RFC-0874, which is **not** amended: it governs how the DID forms are
  _discriminated_, and these RFCs change what a boundary is _given_.
- RFC-0009, which is **not** amended: the algorithm registry is used, not changed.

## Acceptance Criteria

- [ ] Each amended document carries its replacement text **verbatim** as RFC-0975
      states it, and the text is stated **once** — the RFC-0862 row refers to the
      RFC-0873 row rather than repeating it, so the two cannot drift apart.
- [ ] Each amended document's version history gains a row naming the amendment, and its
      status header's version is bumped.
- [ ] RFC-0873 FW-4 is marked **closed**, with the closing RFC named.
- [ ] **No other RFC is amended**, and the mission's notes say which documents were
      deliberately left alone and why.
- [ ] A cite check finds no document citing an amended rule's **old** text as current.

### Type Coverage

| RFC type                 | Implemented by |
| ------------------------ | -------------- |
| RFC-0873's amendments    | This mission   |
| RFC-0862's amendment     | This mission   |
| RFC-0957's amendment     | This mission   |
| The version-history rows | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Pull Request

#

## Notes

**The house rule.** An amendment set is stated **once**, **consistently**, and with
**replacement text** — RFC-0874 set that for itself when it amended RFC-0873. An
amendment that says "this changes" without saying what it changes to leaves two
documents to disagree, and the reader cannot tell which is current.

**What must not happen.**

**Do not amend a document the amendment set does not name.** The set is closed, and
RFC-0874's discrimination mechanism and RFC-0009's algorithm registry are explicitly
outside it.

**Do not repeat the replacement text in two places.** State it once and refer to it,
or the two copies will drift.
