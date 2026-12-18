---
name: 0010-verification-relationships-and-key-rotation
description: "The DID document already separates the root key from additional keys, and the registry already stores and validates them, but a verification method carries no relationship and no validity window. Nothing says what a key is for, so a cold root key and a hot signing key are indistinguishable by type, and nothing records which operational key is current or which key succeeded it. RFC-0853 specifies the rotation shape for overlay identity; this mission binds that shape to the DID document's verification methods and raises the method bound, which the dual-format design is intended to occupy but which no code currently uses."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0010
    - RFC-0853
    - RFC-0976
    - mission:0976a-derived-identity-and-key-holder-proof
---

# Mission `0010-verification-relationships-and-key-rotation` v1.0

## Status

**Closed 2026-12-18 — superseded by RFC-0979, RFC-0983, RFC-0984 and RFC-0985.**
The substrate now supplies the properties this mission's scope named:

- **Purpose per key (scope 1).** `VerificationMethod.derivation` carries
  `OperationalKeyProvenance { purpose: OperationalPurpose, key_epoch }`
  (RFC-0979), and `check_key_binding` refuses a method whose purpose is not
  `envelope-sign`. The W3C verification-relationship discriminator is dropped:
  no accepted RFC allocates it, and `capability_delegations` remains the
  document-level delegation field.
- **Rotation representation (scope 2).** `key_epoch` and `revoked_at` give the
  retired, current and ordered epochs; `validate_methods`, `enforce_epoch_rules`
  and RFC-0984's retention policies and RFC-0985's ledger carry the retirement
  record and the epoch high-water. A separate successor-linkage field would
  duplicate the epoch record.
- **The method bound (scope 3).** `MAX_VERIFICATION_METHODS` stays 2: RFC-0979
  Q6 measures the bound as unused by any non-test producer, RFC-0984's retention
  seam carries the rotation record independently of the bound, and RFC-0983
  W7's E4 is settled against RFC-0984 rather than a bound change.
- **DID stability (scope 4).** Covered by RFC-0979 R3 and the registry tests;
  the canonical hash covers only the root key.

The two stale comments the mission named are the only residue and are corrected
with this closure.

## What already exists, measured

The registry's document type carries a root key plus a key set, and the
production storage already persists and validates it.

| Capability                             | Where                                                                                                                                                                                            | State                                              |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------- |
| Root key distinct from additional keys | `crates/octo-ident/src/registry.rs`                                                                                                                                                              | present — `public_key` plus `verification_methods` |
| Adding a key does not move the DID     | `crates/octo-ident/src/registry.rs`                                                                                                                                                              | present — the canonical hash covers only the root  |
| Per-key revocation with a timestamp    | `crates/octo-ident/src/rich_document.rs`                                                                                                                                                         | present — `revoked_at`                             |
| Custody posture per key                | `crates/octo-ident/src/rich_document.rs`                                                                                                                                                         | present — hardware, software, threshold            |
| Caller-supplied key id                 | `crates/octo-ident/src/rich_document.rs`                                                                                                                                                         | present — not derived from the algorithm name      |
| Rich-column persistence                | `crates/quota-router-storage/migrations/v009__add_service_endpoints_and_controllers.sql`, `crates/quota-router-storage/migrations/v010__add_verification_methods_and_capability_delegations.sql` | present                                            |
| Decode-time validation of the key set  | `crates/octo-ident-storage/src/did_registry.rs`                                                                                                                                                  | present — bound and key length enforced            |

Two comments in the tree say this work is outstanding and are **stale**: the
note that rich-document persistence is a separate mission, and the header of
`crates/octo-ident-storage/tests/register_roundtrip.rs`, which describes the
production registry as a stub. The migrations and the implementation are both
present.

## The finding

A verification method carries no **relationship** and no **validity window**.

Without a relationship, a document cannot say what a key is for. A cold root
key held in hardware and a hot operational key held in software are both
`VerificationMethod` values distinguished only by `CustodyPosture`, which
describes custody and not purpose. A consumer that must decide "may this key
sign an envelope" has no field to read.

Without a validity window, rotation has no representation. `revoked_at` says a
key stopped; nothing says when a key started, which key is current, or which
key succeeded it. A rotated-out key leaves no successor record, so a verifier
cannot answer "was this signature valid when it was made".

The key-id design is a recorded near-miss and should not be reopened: an
earlier version derived the id from the literal algorithm name, which gave
every key of one algorithm in every document the same id, so two keys of one
identity produced an identical signable prefix and a revocation on one could
not be told apart from the other. Two passing tests asserted the constant, so
the defect was pinned rather than caught. Forcing the caller to supply the id
made the collision a decision instead of an accident.

## Scope

1. Add a **verification relationship** to `VerificationMethod`, in the shape
   W3C DID Core uses — authentication, assertion, key agreement, capability
   invocation — as a typed discriminator rather than a central enum, so a
   consumer dispatches without a central edit. A key's relationship is what
   makes a cold root and a hot operational key distinguishable by type.
2. Add a **key epoch and successor linkage**, reusing the shape RFC-0853
   specifies for overlay identity — signed successor linkage, a revocation
   carrying the compromised key, the revocation epoch and the successor key —
   rather than inventing a second rotation vocabulary.
3. Raise `MAX_VERIFICATION_METHODS`. The dual-format design is intended to
   occupy both slots, and both this mission's requirements push against that: a
   root plus a rotatable operational key, with history, is more than the current
   bound. **The bound is not saturated in the tree** — no non-test code writes
   any verification method today, so an identity uses none of it (RFC-0979 Q6).
   Raising it is still required, because the design intends to fill it.
   The bound is enforced at decode in
   `crates/octo-ident-storage/src/did_registry.rs`, so raising it is a live
   change to a validator, not a comment.
4. Keep the DID stable across all of the above. The canonical hash covers only
   the root key and the revocation flag; a relationship, an epoch and a
   successor are document updates and must not move the identity. This is the
   property that makes reputation survive rotation, and a test must pin it.

## Acceptance criteria

- A verification method carries a relationship and a validity window, and a
  consumer can decide what a key may do by reading a field.
- A rotation is representable: the retired key, the current key and the
  successor linkage are all recoverable from the document.
- The DID does not change when a key is added, rotated or revoked, and a test
  pins that.
- The method bound is raised with its decode-time validator updated in the same
  change.
- `crates/octo-ident-storage/src/did_registry.rs` round-trips the new fields,
  and the legacy-shape decode fallback still reports both errors when neither
  shape decodes.
- The two stale comments named above are corrected in the same change.

## Why this is filed rather than attempted

The relationship vocabulary is a design decision with a W3C shape available and
a CipherOcto-specific `capability_delegations` field already occupying adjacent
ground. Whether capability invocation is a relationship on a key or stays a
delegation hash on the document is a choice that should be made once, in an
RFC amendment, rather than discovered by whichever consumer needs it first.
