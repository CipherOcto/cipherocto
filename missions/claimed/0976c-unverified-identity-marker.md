---
name: 0976c-unverified-identity-marker
description: "A stored identity that no key can re-derive has to be marked, kept and reported, and the rule that says so has no mechanism behind it: the artifacts that store identities have no unverified set, so a doubt about a spelling would today be resolved by destroying the row or by leaving it silently wrong. The marker is implemented and inert, because the tree is pre-production and has no stored identity to mark."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0976
    - 0976a-derived-identity-and-key-holder-proof
---

# Mission `0976c-unverified-identity-marker`

> **CLAIMED 2026-11-28.**
>
> RFC-0976 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0976 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0976 Phase 3
(the marker)** and carries its acceptance criterion TV-0976-5.

**This mission is deliberately inert.** The tree is pre-production: there is no stored
DID and no artifact holding an identity, so the marker has nothing to mark. It is built
now, with the classification decided, so that the **first** data is handled by a rule
rather than by an improvisation. The mission is claimed when there is a reason to claim
it, and RFC-0975's artifact phase depends on it.

## RFC

RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the marker
  classifies a stored identity against a derived one, and the derived identity is this
  mission's dependency.

Missions that depend on this one:

- `missions/claimed/0975e-artifacts-take-the-key.md` — the artifacts persist the
  marker and report it.

## Scope

### In Scope

- The `UnverifiedIdentity` and `UnverifiedReason` types.
- The marker set's persistence in the artifacts that store identities, and the
  operator report that names each marked record **with the balance it holds**.
- The exclusion of a marked record from verified aggregates.

### Out of Scope

- The adjudication of a marked record. RFC-0976 §Algorithms (B4) specifies it, and the
  operator's decision is an audited act.
- The artifacts' **migration** of their existing rows. That is
  `missions/claimed/0975e-artifacts-take-the-key.md`.
- Destroying, rewriting or refunding a marked record automatically. Nothing does that
  without an explicit operator decision.

## Acceptance Criteria

- [x] A record whose identity cannot be derived is **marked**, **kept**, and **reported**
      with the balance it holds. It is excluded from the verified aggregate.
- [x] The marker **survives a reopen**: the artifact is closed and reopened, and the
      record is still marked, still excluded from the aggregate, and still reported.
- [x] The three reasons are distinguished — `NoKeyAvailable`, `ContradictsItsKey` and
      `RetiredSpelling` — because they are different problems with different remedies,
      and a single reason would hide the one that matters.
- [x] **No path destroys a marked record.** A test asserts that a marked row is still
      readable and still holds its balance after the artifact is reopened. A doubt about
      a spelling is not a licence to destroy a balance.
- [x] The report names the record, the reason and the balance, so the operator can
      adjudicate without opening the database.

### Type Coverage

| RFC type             | Implemented by |
| -------------------- | -------------- |
| `UnverifiedIdentity` | This mission   |
| `UnverifiedReason`   | This mission   |
| The persistence      | This mission   |
| The operator report  | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/derived-identity-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

The marker is `crates/octo-ident/src/unverified.rs`: `UnverifiedIdentity`,
`UnverifiedReason`, the persisted `UnverifiedMarkerSet`, the operator report, and the
one place a verified aggregate is computed.

The artifact that holds the marks is the spend ledger, which stores an identity **and**
a balance: `crates/quota-router-storage/src/stoolap_spend_ledger.rs` gains
`mark_unverified`, `clear_unverified`, `unverified_markers`, `unverified_report`,
`unverified_balance_total` and `verified_balance_total`, and the marks live in the
ledger's own database
(`crates/quota-router-storage/migrations/v023__create_unverified_identity_markers.sql`),
so a mark survives a restart.

The lifecycle is pinned by `crates/quota-router-storage/tests/tv_0976_unverified_marker.rs`
(TV-0976-5a to TV-0976-5d).

The marker is **inert**: nothing marks a row by itself yet. RFC-0975's artifact phase
(`missions/claimed/0975e-artifacts-take-the-key.md`) is what marks a row the
migration cannot canonicalize.

## Pull Request

#

## Notes

**Why inert is the right state.** The temptation with a mechanism that has nothing to
act on is to leave it out until there is something to act on. That is how the
classification gets decided twice — once in a hurry, against live data, by whoever is
nearest. Deciding it now, in an RFC, costs one document.

**What must not happen.**

**Do not resolve a doubt by destroying the row.** The rule is explicit: keep, mark,
report. A holder's balance is not the price of an operator's uncertainty.

**Do not treat a marked row as a normal row.** A marked row is excluded from the
verified aggregate, and the total it holds is reported separately. Folding it into the
aggregate is how a doubt disappears.
