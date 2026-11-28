---
name: 0975a-mint-request-carries-the-holder-key
description: "The mint request carries a holder_did string that the wallet checks for shape and stores, and the capability token it produces carries the ISSUER's key in a field named holder_pub — so the holder's key appears nowhere on the path that mints for the holder. RFC-0975 makes the request carry the holder's key and a proof of possession, the wallet derive the identity, and the asserted string become a non-authoritative echo. It also names the regression this causes: a third party can no longer mint for a holder it cannot prove anything about."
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

# Mission `0975a-mint-request-carries-the-holder-key`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 1
(the mint request)** and carries its acceptance criterion TV-0975-1.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the derived
  identity and the key-holder proof the request carries.

## Scope

### In Scope

- The mint request in `crates/octo-wallet-node/src/handlers/mint.rs`: it gains the
  holder's public key and a key-holder proof, and its `holder_did` becomes a
  non-authoritative echo.
- The capability-issuer node's issue request in
  `crates/octo-capability-issuer-node/src/handlers/issue.rs`: the same change.
- The capability token's field rename in `crates/octo-cap-macaroon/src/token.rs`:
  `holder_pub` becomes `issuer_pub` and `holder_sig` becomes `issuer_sig`, because
  both hold the issuer's material.
- The issuer binding the holder's derived DID in the caveat chain it mints with.

### Out of Scope

- The paid-query payload, the revocation request and the settlement envelope.
- The spend ledger's write and drain APIs.
- A **delegation** mechanism, so a third party can mint for a named holder. RFC-0975
  records the gap as future work and names it as its own RFC.

## Acceptance Criteria

- [x] The mint request carries the holder's public key and a key-holder proof, and the
      wallet **derives** the identity from that key. The wallet never stores the
      request's asserted `holder_did`, and the field survives only as a display echo.
- [x] The proof's context is the digest of the request it authorizes, and the proof
      does not verify for a different request.
- [x] A request whose asserted `holder_did` disagrees with the DID derived from the
      supplied key is **refused**, and the diagnostic names both values. The refusal is
      **by key**: the canonical form and the signature form are accepted for the same
      key, and any other value is refused.
- [x] The capability token's `holder_pub` and `holder_sig` are renamed to `issuer_pub`
      and `issuer_sig`, and the rename is **source-level**: the bytes do not move,
      because borsh serializes positionally.
- [x] The issuer binds the holder's **derived** DID in the caveat chain, so the token's
      chain commits to the holder's identity.
- [x] The token carries **no holder key**, and the consequence is stated in the code
      comment where a consumer might look for one: a later path that needs the holder
      carries the key itself.

### Type Coverage

| RFC type                        | Implemented by |
| ------------------------------- | -------------- |
| The mint request                | This mission   |
| The capability issue request    | This mission   |
| The capability token's rename   | This mission   |
| The caveat-chain holder binding | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

- The mint request is `crates/octo-wallet-node/src/handlers/mint.rs`: it carries
  `holder_public_key: [u8; 32]` and `holder_proof`, and its `holder_did` is a
  non-authoritative echo. The request's authorized body — the request without its
  proof — is `MintRequestBody`, and the duplication between the two is guarded by a
  test that asserts the wire form is the body followed by the proof.
- The issue request is `crates/octo-capability-issuer-node/src/handlers/issue.rs`: the
  same change, with `IssueRequestBody`.
- The boundary derives the identity from the key, refuses an echo that does not name
  it (the refusal names both values), verifies the proof, and stores the **derived**
  DID — in the registry record, in the envelope's audience and in the spend ledger's
  seed.
- The token's rename is `crates/octo-cap-macaroon/src/token.rs`: `holder_pub` is
  `issuer_pub`, `holder_sig` is `issuer_sig`, and the `HolderSignature` type is
  `IssuerSignature` with it. The consequence — the token carries **no holder key** —
  is stated in the field's own doc comment.
- The issuer binds the holder's derived DID in the caveat chain it mints with, so
  the chain commits to the holder's identity.
- The gate's data: the two request fields become reviewed exemptions under RFC-0976
  Rule G5, and the baseline shrinks by two.

## Pull Request

#

## Notes

**The regression this mission causes, stated up front.** Requiring possession means a
third party can no longer mint for a named holder. That is a legitimate pattern — a
market maker, a relay, an onboarding service — and it stops working. The fix is a
**delegation**, which is its own RFC and is named in RFC-0975 §Future Work. Do not
paper over it by making the proof optional: an optional proof proves nothing, and the
thing this family exists to remove is a boundary that stores an identity it cannot
check.

**The token's rename is not cosmetic.** `CapabilityToken::mint` takes the **issuer** as
its signer, so the field named `holder_pub` has always held the issuer's key. A type
whose name lies about its contents is the same defect as a DID whose spelling lies
about its key, one layer down.

**What must not happen.**

**Do not keep the holder's key out of the request and call the derivation a
derivation.** The wallet cannot derive an identity it has no key for.

**Do not make the holder's proof optional on this path.** It is a precondition.
