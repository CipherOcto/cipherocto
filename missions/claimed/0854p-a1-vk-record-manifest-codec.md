---
name: 0854p-a1-vk-record-manifest-codec
description: "Implements Phase 1 of RFC-0854p-a: the VkRecord and VkManifest DCS codecs with the §2-§3 bounds and VkError, the domain-separated RFC 6962 vk_root commitment and top-down inclusion proof (§4), and the §Test Vectors regression asserting the byte layout and root. The shipped tree has no VkRecord, no VkManifest, no VkInclusionProof, no VkError and no vk_root computation under dot/pce."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0854p-a
    - RFC-0854
    - RFC-0853
    - RFC-0126
    - RFC-0127
---

# Mission `0854p-a1-vk-record-manifest-codec` — CLAIMED 2026-12-24

## Status

Claimed and implemented (2026-12-24). RFC-0854p-a is Accepted (v0.3.0); the implementation follows its v0.2.3 text, and no rule changed in the acceptance edit.

## RFC

RFC-0854p-a (Networking): Verification Key Lifecycle — Accepted (v0.3.0),
§2, §3, §4, §12, §Test Vectors.

## Dependencies

Missions that must be completed before this one:

- None. This mission is Phase 1 of RFC-0854p-a; `0854p-a2` depends on it.

RFC dependencies: RFC-0854p-a (Accepted), RFC-0854, RFC-0853, RFC-0126, RFC-0127.

## Scope

1. **New VK module.** Add a `vk` module under `dot/pce/` and re-export
   `VkRecord`, `VkManifest`, `VkInclusionProof`, `VkRecordState` and `VkError`
   from the PCE module root. Add `VkError` with the exact §12 variants:
   `Malformed`, `TooManyRecords`, `VerificationKeyTooLarge`,
   `DuplicateRecord`, `EntryOverlap`, `InvalidValidityRange`,
   `CommitmentMismatch`, `InvalidSignature`, `UnknownProofSystem`,
   `PreviousRootMismatch`, `NonMonotonicEpoch`. Do not add `KeyRevoked` or
   expiry variants (they are `VkRecordState` values, §9).
2. **`VkRecord` (§2).** Add the struct and canonical DCS codec for field ids
   1–7 in declared order with the §2 bounds: allocated `proof_system_id`,
   non-zero `vk_version`, RFC-0127 `Blob` `verification_key` with
   `1 <= len <= MAX_VERIFICATION_KEY_SIZE = 262_144`, `status` `0x00`/`0x01`,
   `valid_from_epoch`, `Option<u64>` `valid_until_epoch` and `revoked_at_epoch`.
   Enforce: `valid_until_epoch = Some(t)` requires `t > valid_from_epoch`
   (`InvalidValidityRange`); `status = 0x00` requires `revoked_at_epoch = None`
   and `status = 0x01` requires `Some(t)` (`Malformed`); decoder rejects
   bad/out-of-order field ids, trailing bytes, zero `vk_version`, empty or
   oversized key, and never allocates past the declared length.
3. **`VkManifest` (§3).** Add the struct and canonical DCS codec for field ids
   1–8: `version = 0x0001`, `network_id`, `mission_id`, `epoch`, `records`
   (`1..=MAX_VK_RECORDS = 64`), `vk_root`, `previous_vk_root` (`Option<[u8;
32]>`), and the manifest signature field. Enforce sorted/unique
   `(proof_system_id, vk_version)` records and the §3 decoder rules.
4. **`VkRecordState` and `state_at` (§9).** Add the four-state enum and the
   panic-free `state_at(current_epoch)` in Revoked → NotYetActive → Expired →
   Active precedence, documenting the §2 validation precondition.
5. **`vk_root` Merkle commitment (§4).** Add the domain-separated RFC 6962
   Merkle root over canonical record bytes and `VkInclusionProof` with the
   top-down direction path folded bottom-up (the `n = 3` non-leftmost vector
   must verify); reject a proof against a different root with
   `CommitmentMismatch`.
6. **Tests.** Assert the computed manifest test vector and root from
   §Test Vectors, the `n = 3` inclusion vector, the `vk_root` is never zero,
   every §2/§3 decoder refusal, the `InvalidValidityRange` boundary and the
   `state_at` boundary cases.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] `VkRecord` and `VkManifest` canonical codecs match §2–§3 byte for byte
      with the bounds and refusal variants.
- [x] `vk_root` and `VkInclusionProof` match §4, including the `n = 3`
      non-leftmost path.
- [x] `VkError` carries exactly the §12 variants.
- [x] `VkRecordState::state_at` is panic-free and follows the §9 precedence.
- [x] The §Test Vectors manifest vector and root pass.
- [x] `cargo fmt -p octo-network` and `cargo clippy --all-targets
--all-features -- -D warnings` are clean.

### Type Coverage

| RFC-0854p-a type / surface                    | Implemented By                            |
| --------------------------------------------- | ----------------------------------------- |
| `VkRecord`                                    | This mission                              |
| `VkManifest`                                  | This mission                              |
| `VkInclusionProof`                            | This mission                              |
| `VkError`                                     | This mission                              |
| `VkRecordState`, `state_at`                   | This mission                              |
| `MAX_VERIFICATION_KEY_SIZE`, `MAX_VK_RECORDS` | This mission                              |
| `vk_signing_seed` derivation                  | `0854p-a2-vk-signing-rotation-resolution` |
| `resolve_vk_manifest`                         | `0854p-a2-vk-signing-rotation-resolution` |
| `GossipObjectType::VkManifest`                | `0854p-a2-vk-signing-rotation-resolution` |
| Registry integration                          | `0854p-a3-vk-registry-integration`        |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

No VK type exists in shipped code; `dot/pce/registry.rs::VerifierEntry` is the
closest existing type and is not replaced by this mission. Keep the new codec
independent of the PCE envelope codec so the two wire shapes cannot drift.
