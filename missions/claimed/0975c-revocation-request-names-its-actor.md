---
name: 0975c-revocation-request-names-its-actor
description: "The revocation request names the identity to revoke and no caller identity reaches the check at all: the handler parses the DID, the write coordinator submits the hash, and the registry revokes the hash. Nothing ties the caller to the target, so any envelope the dispatcher admits can revoke any DID the registry knows. The gate's tuple-struct support surfaced this — a wire input whose only content is an asserted DID was invisible to it — and RFC-0975 Rule P3 makes the revoking party's key travel in the request."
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

# Mission `0975c-revocation-request-names-its-actor`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 1
(the revocation request)**.

**This mission closes a live defect, not a design gap.** Any caller that reaches the
revocation handler can revoke any identity the registry knows about.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the derived
  identity and the proof the request carries.

## Scope

### In Scope

- The revocation request in
  `crates/octo-identity-resolver-node/src/handlers/registration.rs`: it gains the
  revoking party's public key and a key-holder proof.
- The boundary check: the derived identity must equal the target, and a revocation of
  any other identity is refused.
- The registry's write path in `crates/octo-ident-storage/src/did_registry.rs`, which
  takes the key.

### Out of Scope

- **Any other authority that may revoke an identity.** The tree has none, and RFC-0975
  Rule P3 says so: only the holder revokes its own identity. Adding an authority is a
  design decision this mission does not make.
- The revocation's **mechanism** — the registry's revoke call and its idempotence —
  which is specified and implemented.

## Acceptance Criteria

- [x] The revocation request carries the revoking party's public key and a key-holder
      proof over the request body.
- [x] The boundary derives the identity from that key and **refuses** a revocation
      whose target is not the derived identity. The refusal names both values.
- [x] A caller that does not hold the target's key **cannot** revoke it. A test asserts
      this, and the test is mutation-checked: a boundary that skips the comparison must
      turn it red.
- [x] The registry's write path takes the key, so the binding is discharged at the
      boundary that stores the record rather than only in the handler.
- [x] The **baseline entry** for this site is removed when the migration lands, and
      the gate's stale-entry check is what forces that removal — the entry cannot
      outlive the finding.

### Type Coverage

| RFC type                  | Implemented by |
| ------------------------- | -------------- |
| The revocation request    | This mission   |
| The revocation check      | This mission   |
| The registry's write path | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

- The revocation request is
  `crates/octo-identity-resolver-node/src/handlers/registration.rs`: it was a tuple
  struct holding one string, and it is now a named struct carrying the target, the
  revoking party's key and the revoking party's proof. `RevokeRequestBody` is the
  request without its proof, and a test guards the duplication.
- The boundary derives the revoker's identity from the key, **refuses** a revocation
  whose target is not that identity — the refusal names both values — and verifies
  the proof before anything is submitted to the coordinator or the registry.
- The registry's write path takes the key: `DidRegistry::revoke` now takes the
  public key beside the hash and carries the A5 binding check (RFC-0873 Rule F7), so
  the binding is discharged where the record is stored.
- The gate's data: the old tuple-struct baseline entry is removed — the gate's
  stale-entry check is what forces the removal — and the target's field becomes a
  reviewed exemption under RFC-0976 Rule G5. The amnesty record that covered the
  tuple-struct finding goes with it, because the finding it covered is gone.

## Pull Request

#

## Notes

**Why the gate did not see it.** `RevokeRequest` is a **tuple struct** — `pub struct
RevokeRequest(pub String)` — and the scanner read named fields only. A wire input whose
only content is an asserted identity was invisible to the scan that exists to find
exactly that. The scanner now reads positional fields, and the first thing it found was
this site.

**What must not happen.**

**Do not treat the revocation target as a subject.** A subject is the party being talked
**about** — the target of a lookup. Here the subject and the actor are the same party,
and confusing the two is how an assertion becomes a permission.

**Do not widen the rule to "any admitted caller".** The rule is the holder revokes its
own identity, and the tree has no other revocation authority. If one is wanted, it is a
design decision that needs an RFC, not a widening of this check.
