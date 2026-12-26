---
name: 0854p-b2-threshold-manifest-stwo
description: "Implements Phase 2 of RFC-0854p-b: format-0x0002 VkThresholdManifest with the v2 signing preimage and slot verification, STWO structural validation at §8 step 6, the raised manifest bound and the VkError extensions. The shipped tree has format 0x0001 only and no STWO admission check."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-25T00:00:00.000Z
  v: "1.0"
depends_on:
  - RFC-0854p-b
  - RFC-0854p-a
  - RFC-0854
  - RFC-0859
  - RFC-0855
  - RFC-0853
  - RFC-0851
  - RFC-0852
  - 0854p-b1-provisioning-context
---

# Mission `0854p-b2-threshold-manifest-stwo` — CLAIMED 2026-12-26

## Status

Claimed and implemented (2026-12-26). RFC-0854p-b is Accepted (v0.2.0);
the implementation follows its §5, §6, §10 and §Test Vectors.

## RFC

RFC-0854p-b (Networking) §5, §6, §10, §Test Vectors; RFC-0854p-a §3, §8.

## Dependencies

- `0854p-b1-provisioning-context` — supplies `ProvisionedVkAuthority` and the
  resolution input change.

## Scope

1. **Format `0x0002` (§5).** Add `VkThresholdManifest` (fields 1–8 where
   field 8 is `DVEC<Option<[u8; 64]>>`, one slot per authorized key), the `v2`
   signing preimage, `sign_slot_with_seed`, `compute_vk_root`, order and
   non-overlap checks and the `VersionContextMismatch` / `SignerCountMismatch`
   / `InsufficientSignatures` refusals.
2. **Bounds.** Add `MAX_VK_FORMAT_V1_MANIFEST_LEN = 16_781_587`,
   `MAX_VK_THRESHOLD_MANIFEST_LEN = 16_782_567` and
   `MAX_VK_MANIFEST_LEN = 16_782_567`; format-`0x0001` decode still refuses
   input above `16_781_587`.
3. **STWO admission (§6).** Add `is_valid_stwo_verification_key` and refuse a
   non-conformant STWO record at §8 step 6 with `InvalidStwoVerificationKey`,
   after the existing step-6 checks and before step 7.
4. **Updates and tests.** Update the four shipped tests that resolve
   non-conformant STWO keys to conformant keys or the new refusal; add the
   threshold manifest vector (409 bytes), the STWO boundary/refusal tests and
   the v2 refusal tests.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] Format `0x0002` codec, preimage and slot verification match §5.
- [x] STWO structural validation runs at step 6 with the new error variant.
- [x] The threshold vector and refusal tests pass; fmt and clippy are clean.

### Type Coverage

| RFC-0854p-b type / surface         | Implemented By |
| ---------------------------------- | -------------- |
| `VkThresholdManifest`, v2 preimage | This mission   |
| STWO structural validation         | This mission   |
| `VkManifestFetch`, retention       | `0854p-b3`     |
| Gateway advertisement v2           | `0854p-b4`     |
