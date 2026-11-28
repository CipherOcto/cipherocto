---
name: 0976d-rfc-0873-amendments
description: "RFC-0976 amends two sites in RFC-0873 — §A1.1, which still named the retired hex form as the fallback DID for a key that is not 32 bytes wide, and the non-32-byte-key row of the Implicit Assumptions Audit — and RFC-0976 states the replacement text once, in its own §Status. This mission applies it, so that RFC-0873 stops describing a fallback the substrate retired in mission 0976a."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-28T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0976
    - 0976a-derived-identity-and-key-holder-proof
---

# Mission `0976d-rfc-0873-amendments`

> **CLAIMED 2026-11-28.**
>
> RFC-0976 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.
>
> This mission is the **gap** mission `0975f` recorded: RFC-0976's amendment set
> names two sites in RFC-0873, and neither had been applied when RFC-0975's
> amendment set landed.

## Status

**Claimed 2026-11-28.** RFC-0976 was promoted to Accepted on 2026-11-28, which
cleared this mission's blocker. This mission applies **RFC-0976's amendment set** —
the two sites its §Status names in RFC-0873.

## RFC

RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the substrate
  half, whose `Option<WireDid>` amendment is the change RFC-0873 §A1.1 has to
  describe.
- `missions/claimed/0975f-rfc-amendments.md` — RFC-0975's amendment set, which landed
  first and recorded this gap rather than closing it.

## Scope

### In Scope

- The in-place amendments to **RFC-0873** (§A1.1 and the non-32-byte-key row of the
  Implicit Assumptions Audit), in the replacement text RFC-0976 states once, in its
  §Status.
- The version-history row and the status header that carry them.
- The cite check: the places in RFC-0873 that still described the retired fallback DID
  as current.

### Out of Scope

- **RFC-0873's A6** and its §Error Handling row. RFC-0976's amendment set names two
  sites, and these are not among them. RFC-0976 governs "the derivation of an
  identity"; RFC-0873 governs everything else about identity forms, and the
  migration's abort is not a derivation.
- **RFC-0876, RFC-0874 and RFC-0009.** Not amended: the amendment set does not name
  them.
- **The code.** Mission `0976a` already landed the trait amendment and the
  retirement of the fallback; this mission is the published text catching up.

## Acceptance Criteria

- [x] RFC-0873 §A1.1 carries RFC-0976's replacement text **verbatim** as RFC-0976
      states it.
- [x] RFC-0873's Implicit Assumptions Audit, the non-32-byte-key row, carries
      RFC-0976's replacement text **verbatim** as RFC-0976 states it.
- [x] The amended trait is stated **once**: RFC-0873 refers to RFC-0976
      §Data Structures and does not repeat the declaration.
- [x] RFC-0873's version history gains a row naming the amendment, and its status
      header's version is bumped.
- [x] A cite check finds no document describing the retired fallback DID as current.
- [x] **No other RFC is amended**, and the mission's notes say which documents were
      deliberately left alone and why.

### Type Coverage

| RFC type                               | Implemented by |
| -------------------------------------- | -------------- |
| RFC-0873 §A1.1                         | This mission   |
| The non-32-byte-key audit row          | This mission   |
| The version-history row and the header | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/derived-identity-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

**RFC-0873 goes to v1.12.** Two sites, carried from RFC-0976's §Status table, plus
the cite-check corrections that keep the document from contradicting them.

- **§A1.1** — the fallback is gone. The section now reads: a key that is not 32 bytes
  wide has no canonical DID, and none is fabricated; a signer whose key is another
  width reports **no identity**, and the caller treats the value as unverified (Rule
  F8). The retired hex form the section used to name as the fallback is **retired**
  with it (RFC-0976 Rule G3), and the `CapabilitySigner::did()` contract is amended
  with it — **referred** to, in RFC-0976 §Data Structures, which is where the amended
  trait is stated.
- **The Implicit Assumptions Audit, the non-32-byte-key row** — the residual cell now
  reads: the residual is **stated, not closed**; an identity in this substrate is an
  Ed25519 key, and a record whose key is another width keeps its existing spelling
  and is marked.

The cite check found and fixed three places that still described the retired fallback
as current: §A1.1 itself, and the two §Key Files rows that named the fallback DID
(`crates/octo-cap-macaroon/src/signer.rs` and `crates/octo-wallet/src/identity.rs`).
The rows now say that the accessor returns `Option<WireDid>` — the canonical DID for
a 32-byte key and **no identity** for a key of another width.

**The readings, and why.**

- **"Is marked" is read as the record being marked, not the migration being
  re-specified.** RFC-0976 amends the audit row's _residual_ cell, and its
  replacement says a record whose key is another width "keeps its existing spelling
  and is marked". RFC-0873's A6 and its §Error Handling row — neither of which
  RFC-0976 amends — still govern the migration: the wallet index **aborts**, stays at
  version 1, and the offending record is **named** in the diagnostic. The two agree on
  what happens to the record (it keeps its spelling, and it is flagged); they differ
  on whether the migration completes, and that difference is A6's to make, not this
  amendment's. RFC-0976 itself says it governs "the derivation of an identity" and
  RFC-0873 governs "everything else about identity forms".
- **The trait is referred, not repeated.** RFC-0976's row says the contract "is
  amended with it — see §Data Structures". RFC-0873's §A1.1 therefore points at
  RFC-0976 §Data Structures instead of restating the declaration, so the two copies
  cannot drift apart. This is the same discipline RFC-0862's row used in mission
  `0975f`.

**What was deliberately left alone.**

- **RFC-0873's A6 and its §Error Handling row.** Not in RFC-0976's amendment set, and
  they govern the migration rather than the derivation.
- **RFC-0976 §Data Structures.** The amended trait is stated once, there. RFC-0873
  points at it.
- **RFC-0975's three documents** (RFC-0873 Rule F5, Rule F8 and §Data Migration
  Mechanism; RFC-0862's convention; RFC-0957's mint). RFC-0976 says explicitly that
  Rule F5, Rule F8 and §Data Migration Mechanism "are **not** amended here": they
  govern what a _protocol_ carries and what an _artifact_ does with a stored identity,
  and that is RFC-0975's scope.
- **RFC-0874 and RFC-0009.** Not amended: RFC-0976 says so in its own §Status.
- **The code.** Mission `0976a` already returned `Option<WireDid>` from the trait and
  retired the fallback in `crates/octo-wallet/src/identity.rs`. This mission is the
  published text catching up with code that is already there — which is the order the
  house rule wants: the text is the oracle, and the tree was already on the oracle's
  side of this particular change.
- **`docs/07-developers/derived-identity-implementation-guide.md`.** It already shows
  the amended trait and narrates the retirement; it describes the change rather than
  the old state as current, so it needed nothing.

## Pull Request

#

## Notes

**The house rule.** An amendment set is stated **once**, **consistently**, and with
**replacement text** — RFC-0874 set that for itself when it amended RFC-0873. An
amendment that says "this changes" without saying what it changes to leaves two
documents to disagree, and the reader cannot tell which is current.

**What must not happen.**

**Do not amend a document the amendment set does not name.** The set is closed.

**Do not repeat the replacement text in two places.** State it once and refer to it,
or the two copies will drift.

**The remaining question, recorded and not answered.** If a future mission wants the
**wallet index** to hold an RFC-0976 unverified marker for a record whose key is not
32 bytes wide — instead of aborting the migration and naming the record in the
diagnostic — that is a change to A6's behaviour and to RFC-0873's §Error Handling
row, and it needs its own amendment set. RFC-0976's Rule G7 says a stored identity
that cannot be derived MUST be marked unverified, and the wallet index does not yet
mark: it aborts. The mission that closes that gap has to amend both the code and
RFC-0873's A6, and RFC-0976's own amendment set is already closed. It is named here
rather than quietly assumed.
