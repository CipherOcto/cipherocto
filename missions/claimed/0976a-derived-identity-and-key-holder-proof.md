---
name: 0976a-derived-identity-and-key-holder-proof
description: "The substrate can derive a DID from a key, but nothing in the tree holds an identity as a value: every identity field is a string, and a string carries no obligation. RFC-0976 gives the substrate a DerivedIdentity (a key plus the DID computed from it, with no constructor that takes a DID), an AuthenticatedIdentity (the derived identity plus a verified proof of possession), and the key-holder proof that separates 'this DID is the canonical DID of that key' from 'this presenter holds that key'. It also retires the two fabrications the tree still makes: the wallet's local Did(String) wrapper, and the fallback DID that CapabilitySigner reports for a key that has no identity form."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0976
---

# Mission `0976a-derived-identity-and-key-holder-proof`

> **CLAIMED 2026-11-28.**
>
> RFC-0976 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0976 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0976 Phase 1
(the primitive)** and carries its acceptance criteria TV-0976-1, -2, -3, -4 and -6.

## RFC

RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

## Dependencies

Missions that must be completed before this one:

- None. This is the substrate the others build on.

Missions that depend on this one:

- `missions/claimed/0976b-asserted-identity-gate.md` — the gate baselines the sites
  this mission's types make derivable.
- Every RFC-0975 mission, which carries a key and derives an identity with the types
  this mission builds.

## Scope

### In Scope

- `DerivedIdentity`, `AuthenticatedIdentity`, `IdentityProof`, `ProofPurpose` and
  `ProofContext` in `crates/octo-ident/src/lib.rs`.
- The canonical body, encoded with the substrate's DCS functions from
  `determin/src/dcs.rs`, called by path exactly as
  `crates/octo-ident/src/signable_prefix.rs` already calls them.
- The `Option<WireDid>` amendment of `CapabilitySigner::did()` in
  `crates/octo-cap-macaroon/src/signer.rs`, and the retirement of the fallback DID.
- The retirement of the wallet's local `Did(String)` wrapper in
  `crates/octo-wallet/src/identity_record.rs`.
- The by-key echo test, and the `from_public_key` derivation in
  `crates/octo-ident/src/registry.rs`.

### Out of Scope

- **Any protocol change.** The payloads that carry the key are RFC-0975's missions.
- The gate, which is `missions/claimed/0976b-asserted-identity-gate.md`.
- The unverified marker, which is `missions/claimed/0976c-unverified-identity-marker.md`.
- A curve beyond Ed25519. RFC-0976 records it as future work, and the identity here is
  the Ed25519 key.

## Acceptance Criteria

- [x] `DerivedIdentity` exists, is constructed from a 32-byte public key, and computes
      its DID **inside** the constructor. There is **no** `from_did`, and no code path
      anywhere in the workspace constructs a `DerivedIdentity` from a string. A test
      asserts the absence of the constructor by name.
- [x] `AuthenticatedIdentity` can only be produced by `authenticate`, and it holds the
      derived identity and the proof that was verified.
- [x] The signed body is **DCS** (RFC-0126 Part 3), built from
      `dcs_serialize_bytes`, `dcs_serialize_string` and `dcs_serialize_struct` by path.
      No JSON encoder is reachable from the body's construction, and the test vector
      pins the **expected bytes**, not merely the properties.
- [x] The body binds the algorithm, the purpose, the context and the identity. A proof
      made for one purpose does not verify for another, and a proof made for one
      context does not verify in another.
- [x] The body carries **no epoch and no timestamp**. A test asserts that the
      serialized body contains neither, and that the context is the digest of the
      request the proof authorizes — computed over that request's fields **excluding the
      proof itself**.
- [x] `CapabilitySigner::did()` returns `Option<WireDid>`. A signer whose key is not 32
      bytes wide returns `None`, and **no DID is fabricated** for it. Every call site
      that consumes the result handles the `None` case explicitly.
- [x] The wallet's `Did(String)` wrapper is retired: no call site constructs one, and
      the type is either removed or reduced to a type alias of the substrate's
      `WireDid`.
- [x] The by-key echo test accepts the canonical form and the signature form of **one**
      key, and refuses everything else — the legacy hex spelling, a scoped DID, and a
      string that is not a DID.
- [x] The derivation is unchanged from RFC-0873 §A1: one BLAKE3 hash and one
      base58btc encode, and the vector for a known key matches RFC-0873's vector.

### Type Coverage

| RFC type                  | Implemented by  |
| ------------------------- | --------------- |
| `DerivedIdentity`         | This mission    |
| `AuthenticatedIdentity`   | This mission    |
| `IdentityProof`           | This mission    |
| `ProofPurpose`            | This mission    |
| `ProofContext`            | This mission    |
| `CapabilitySigner::did()` | This mission    |
| The canonical body        | This mission    |
| The by-key echo test      | This mission    |
| `UnverifiedIdentity`      | Mission `0976c` |
| `UnverifiedReason`        | Mission `0976c` |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/derived-identity-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

The substrate is in `crates/octo-ident/src/derived_identity.rs`:

- `DerivedIdentity` — the key and the DID computed inside `from_public_key`. There is
  no `from_did`, and a test asserts the absence of the constructor by name.
- `AuthenticatedIdentity` — produced only by `DerivedIdentity::authenticate`, which
  recomputes the body and verifies the proof against it.
- `identity_proof_body` — the DCS body, built by path from `octo_determin::dcs`. The
  purpose signs as its **raw 16 bytes**, never its textual form (RFC-0009
  §Domain separation).
- `echo_names_this_key` — the by-key echo test. The canonical form and the signature
  form of one key are accepted; the legacy hex spelling, a scoped DID and a string
  that is not a DID are refused.

The proof's byte-exact vector is `crates/octo-ident/tests/identity_proof_body_tv.rs`
(TV-0976-6), and the possession fixtures are
`crates/octo-algo-ed25519/tests/key_holder_proof.rs`.

The trait amendment is in `crates/octo-cap-macaroon/src/signer.rs`
(`CapabilitySigner::did()` returns `Option<WireDid>`), and the wallet's `Did(String)`
wrapper is retired in `crates/octo-wallet/src/identity_record.rs` — the type is now an
alias of the substrate's `WireDid`, and `IdentityKey::did()` reports `None` for a key
that is not 32 bytes wide (`crates/octo-wallet/src/identity.rs`).

## Pull Request

#

## Notes

**Why the proof is not optional.** A derived identity says "this DID is the canonical
DID of this key". A public key is public, so that statement can be made about anyone.
The proof is what turns it into "this presenter holds that key", and RFC-0976 Rule G1
makes the verification a **precondition** rather than a call a boundary may skip.

**What must not happen.**

**Do not add a `from_did` "for convenience".** That constructor is the whole defect:
it would let a caller build an identity whose DID contradicts its key, and the type
would no longer carry the invariant. If a call site needs an identity from a DID, the
answer is that the call site needs the key.

**Do not fabricate an identity for a key of another width.** The STARK-Schnorr prover key
is not a holder identity and keeps its own verification path; the retirement of the
fallback DID is scoped to the DID derivation, and RFC-0009's model of one identity under
several algorithms is unaffected.

**Do not put an epoch or a timestamp in the body.** The tree has no authority epoch for
an identity, and the only `Epoch` it has is the governance-pulse counter, which is
clock-derived. A proof's lifetime is its context.
