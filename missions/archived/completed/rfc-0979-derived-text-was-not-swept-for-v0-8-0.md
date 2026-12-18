---
name: rfc-0979-derived-text-was-not-swept-for-v0-8-0
description: "Three sites outside RFC-0979 restated claims v0.8.0 corrected. First, mission 0979 and the end-to-end vector both said a derived key is refused as Unbound by every dispatcher in the tree, which dropped v0.8.0's scoping: Unbound is the registry-attached variant, the dispatchers were registry-less when the finding was filed and returned SenderSignerMismatch, and the no-registry branch admits a key whose own canonical DID equals from_did. Second, mission 0979's heading and its budget phrasing restated the saturation framing Q6 was corrected away from. Third, four source comments stated R2's second permitted use as signing rotation linkage, omitting revocation, so a reader could conclude the root key may not sign revocation linkage."
metadata:
  node_type: mission
  type: documentation
  created: 2026-12-10T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0979
---

# Mission `rfc-0979-derived-text-was-not-swept-for-v0-8-0` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-18 by @mmacedoeu. Implemented 2026-12-18.

The seven correction groups below are applied. The mission text, the end-to-end
vector, the four source comments and the `operational_key` module doc now state
the scoped Q10 refusal, the corrected R3 accounting, the three R2 root uses,
the resolver node's two non-test `with_key_registry` callers beside the
integration test and dispatcher test module, seed vectors and the DID-document
retention home without the withdrawn phrasing.

## RFC

RFC-0979 (Networking): Operational Key Derivation From a Root Identity Key

## Dependencies

Missions that must be completed before this one:

- None. The corrections these sites must carry are already in RFC-0979 at
  v0.8.0 and later.

## Acceptance Criteria

### 1. Q10's refusal is restated with its scope

- [x] `missions/archived/completed/0979-operational-key-derivation.md` no longer says a derived key is refused as `Unbound` by every dispatcher in the tree.
- [x] It names both variants as RFC-0979's Q10 does: `SignerBinding::Unbound` when a registry is attached, `SenderSignerMismatch` when none is.
- [x] It states the split as RFC-0979 Q10 does: the identity-resolver node attaches its registry, so a derived key absent from the document is refused as `SignerBinding::Unbound` (or `UnknownIdentity` when the identity has no document), while the other three node crates' dispatchers are registry-less and return `SenderSignerMismatch`.
- [x] `crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs` carries the same correction in its module doc.
- [x] Neither site drops the scoping v0.8.0 added: without a registry the dispatcher admits a key whose own canonical DID equals `from_did`, which is the operational key signing as itself rather than for an identity.

### 2. The saturation framing is not restated as tree state

- [x] `missions/archived/completed/0979-operational-key-derivation.md` no longer titles a section "R3's home is the DID document" without the correction that the home has a write boundary and no non-test producer.
- [x] The phrase "two methods is the whole budget" is replaced by what RFC-0979's Q6 and R3 say. **Do not copy any earlier revision's wording** — R3's accounting has now been wrong in four consecutive revisions, and this criterion has prescribed two of the wrong versions. The current account is: the bound is 2; the root key is a separate field; the bound counts **every method the document holds**; a signing key must be published to be admitted **when a registry is attached**, while a non-signing key is never checked but may still occupy a slot; and — the distinction every earlier version missed — **the bound caps retention depth, not rotation count**. `register` rewrites `verification_methods` wholesale, and the write boundary calls `validate_methods` through `validate_document_write` and enforces the epoch rules, so `{current, most-recent-retired}` is within the bound and a valid write on every rotation indefinitely; the bound still costs the record of older retired epochs.

### 3. R2's second permitted use is stated completely

- [x] `crates/octo-ident/src/operational_key.rs`, `crates/octo-protocol/src/error.rs` and `crates/octo-protocol/src/dispatch.rs` (two sites) state the root key's second permitted use as signing rotation **and revocation** linkage, matching RFC-0979's R2 and §Motivation.
- [x] No site is left reading "signs rotation linkage" alone.

### 4. The cfg(test) characterization is corrected

- [x] `missions/archived/completed/0979-operational-key-derivation.md` no longer says `with_key_registry` has "no caller outside `#[cfg(test)]`".
- [x] It states the callers accurately: the RFC-0979 end-to-end test (an integration-test target carrying no `#[cfg(test)]`), the dispatcher's own test module (under `#[cfg(test)]`), and the two non-test resolver-node callers RFC-0983's implementation added.

### 5. The vectors pin seeds, not keys

- [x] `missions/archived/completed/0979-operational-key-derivation.md` Scope item 2 no longer demands vectors pinning the derived **key** for a fixed root key, epoch and purpose.
- [x] It demands the derived **seed**, matching RFC-0979's R5 and §Test Vectors, so an implementer following the mission does not write key vectors and diverge from the RFC.

### 6. The vector's header drops the retention-depth distinction

- [x] `crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs` no longer says "a third epoch would have nowhere to go", which conflates retention depth with rotation count the way RFC-0979's R3 did before v0.14.0.
- [x] It states what is true: the rotated document holds two methods, which is the whole bound, so the identity retains the most recent retired epoch and loses the record of any older one — while rotation itself remains unbounded, because `register` rewrites the method list wholesale.

### 7. The withdrawn "nowhere to retain" formulation

- [x] `crates/octo-ident/src/operational_key.rs` no longer says "there is nowhere to retain a retired epoch".
- [x] It states what RFC-0979's R3, Q5, Q7 and Q10 state: the DID document is the retention home and `register` persists methods into it through the root-authorized storage boundary (`validate_document_write`, `validate_methods` and `enforce_epoch_rules`); the publication route and derived constructors exist, but the tree lacks a **non-test caller** that constructs a derived method and an **operator-supplied write coordinator**.
- [x] No other source comment asserts the withdrawn formulation.

### Type Coverage

This mission corrects derived prose. It defines no RFC type and defers none.

| RFC Type | Implemented By |
| -------- | -------------- |
| —        | —              |

### Implementation Guide

None. Every change is a wording correction to an existing comment or section.

## Claimant

@mmacedoeu (claimed 2026-12-18)

## Pull Request

#

## Notes

**Why this is a mission and not an inline fix.** These are **Drift** findings —
substantive-class falsehoods located outside the RFC under review. The round's
verdict is evidence about RFC-0979, and a dependent document misstating it is
evidence about that document. Drift is flagged, not edited by the round that
found it.

**Measured, so the corrections do not have to be re-derived.**

- `crates/octo-protocol/src/dispatch.rs` returns `SignerBinding::Unbound` on the
  registry branch and `SenderSignerMismatch` on the no-registry branch. The
  identity-resolver node attaches its registry, so that node returns `Unbound`
  (or `UnknownIdentity` when the identity has no document); the other three
  node crates are registry-less and return `SenderSignerMismatch`.
- `MAX_VERIFICATION_METHODS` is 2 (`crates/octo-ident/src/rich_document.rs`),
  and `DidDocument` keeps the root `public_key` in its own field
  (`crates/octo-ident/src/registry.rs`), so both slots are available to
  operational methods.
- RFC-0979's R2 reads "signing rotation and revocation linkage"; §Motivation
  says the same. The four source comments drop "and revocation".

**Not in scope.** Amending RFC-0979 itself, or the D8 row in RFC-0957-a2 —
that is mission
`0957-a2-d8-row-still-asserts-the-retention-a2-43-retracts`.
