---
name: 0976b-asserted-identity-gate
description: "The tree asserts an identity on six protocol inputs today, and nothing stops the next protocol from doing the same. The gate is a build-failing lint that finds a DID-shaped field on a protocol input type, with a reviewed exception list for the two cases the RFCs permit and a baseline that may only shrink, so the pattern cannot return through a field name or a representation the scan does not recognise."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0976
    - 0976a-derived-identity-and-key-holder-proof
---

# Mission `0976b-asserted-identity-gate`

> **CLAIMED 2026-11-28.**
>
> RFC-0976 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0976 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0976 Phase 2
(the gate)** and carries its acceptance criterion TV-0976-7.

**The gate is already in the tree.** `scripts/lint-asserted-identity.py`,
`scripts/lint-asserted-identity-exemptions.toml` and
`scripts/lint-asserted-identity-baseline.txt` exist and run in CI. What this mission
does is make the gate's data **the RFC's data**: every exemption carries the rule it
rests on, every baseline entry names the mission that migrates it, and the gate's
coverage is widened to the tree's four string-carrying identity types.

## RFC

RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the gate's
  findings are the sites the derived identity makes fixable, and the exemption reasons
  cite the substrate's rules.

Missions that depend on this one:

- Every RFC-0975 mission — each one shrinks the gate's baseline.

## Scope

### In Scope

- `scripts/lint-asserted-identity.py`, `scripts/lint-asserted-identity-exemptions.toml`
  and `scripts/lint-asserted-identity-baseline.txt`.
- The CI step in `.github/workflows/lint.yml`.
- The gate's coverage: tuple structs, the tree's string-carrying wrappers
  (`WireDid`, `Did`, `HolderDid`, `OwnerDid`), the field-name set, and the scope
  derived from the workspace manifest.

### Out of Scope

- **Migrating the baselined sites.** Those are RFC-0975's missions, and the baseline
  shrinks as they land.
- An annotation-based gate. RFC-0976 records it as the closure deadline for the
  name-heuristic residual, and it is not this mission's work.
- A check for an identity held in bytes or in a JSON value. RFC-0976 states that
  residual rather than claiming the gate is complete.

## Acceptance Criteria

- [x] The gate runs in CI and **fails** the build on a DID-shaped field on a protocol
      input type that is neither baselined nor exempted. A probe type is a finding.
- [x] `--write-baseline` **refuses to widen** the baseline: a finding that is new is
      not absorbed by rewriting the file, and the refusal is explicit. Widening
      requires an **amnesty record** — file, finding, reason, reviewer, date — in the
      exception file.
- [x] A **stale** baseline entry — a finding that disappeared because its migration
      landed — **fails** the build, so the baseline cannot rot into a permanent amnesty.
- [x] The scope is derived from the workspace manifest's member globs and path
      dependencies, so a new member is scanned from the day it lands. A crate outside
      `crates/` is scanned today, and a test asserts the scope is non-empty.
- [x] A tuple struct's field is scanned. The revocation request — `RevokeRequest`, a
      tuple struct with one string — is a finding, and it is the reason the scanner
      reads positional fields.
- [x] The tree's four string-carrying identity types are flagged: `WireDid`, `Did`,
      `HolderDid` and `OwnerDid`. A field typed `OwnerDid` is a finding even though
      `OwnerDid` is an alias of `String`.
- [x] Every exemption in the exception file names the rule it rests on — RFC-0976 Rule
      G6 for the envelope's signer field, RFC-0976 Rule G9 for a **subject** — and
      carries a reason, a reviewer and a review date. An exemption missing any of them
      is a finding, not an exemption.
- [x] Every baseline entry names the mission that migrates it.

### Type Coverage

| RFC type                    | Implemented by |
| --------------------------- | -------------- |
| The gate script             | This mission   |
| The reviewed exception list | This mission   |
| The shrinking baseline      | This mission   |
| The CI step                 | This mission   |
| The scope derivation        | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/derived-identity-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

The gate is `scripts/lint-asserted-identity.py`. Its data is
`scripts/lint-asserted-identity-exemptions.toml` (the exemptions, each naming the
rule it rests on, and the amnesty records, each naming its mission) and
`scripts/lint-asserted-identity-baseline.txt` (the tree's current inventory, each
entry naming the RFC-0975 mission that migrates the site). It runs in CI at
`.github/workflows/lint.yml`.

The gate's behaviour is pinned by `crates/octo-cli/tests/asserted_identity_gate.rs`,
which drives it through its `--baseline` and `--exemptions` overrides: a probe type is
a finding, a stale baseline entry fails the build, `--write-baseline` refuses to
widen, the scope comes from the workspace manifest, the four string-carrying identity
types are flagged, and an exemption without its rule is a finding.

## Pull Request

#

## Notes

**Why the baseline is not an amnesty.** The baseline is the tree's current inventory,
and the gate's value is that it fails on anything **new**. A baseline that could grow
by a command would be a list of things someone once decided were fine, and the decision
would be made by whoever ran the command. The amnesty record is the fix: it names the
site, the reason, the reviewer and the date, and it lives in the same file under the
same discipline as an exemption.

**What must not happen.**

**Do not widen the baseline to make the build green.** That is the one move that turns
the gate into decoration. The amnesty record is the path, and it is reviewed.

**Do not exempt a field because it is inconvenient.** The two sanctioned classes are
narrow: an envelope's signature-form signer field, which is a signed artifact that
cannot be re-signed, and a DID carried as a **subject** — the target of a lookup — which
is not an assertion of the caller's identity. A field that is neither is a finding, and
the fix is a redesign of the protocol that carries it.
