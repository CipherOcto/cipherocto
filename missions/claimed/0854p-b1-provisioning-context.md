---
name: 0854p-b1-provisioning-context
description: "Implements Phase 1 of RFC-0854p-b: the creator-signed VkSigningContext DCS record (fields 1–20), its §2 validation procedure with VkContextError, the ProvisionedVkAuthority resolution input, and the advisory-only mission_root_key comparison. The shipped tree has no provisioning record, no ProvisionedVkAuthority and resolve_vk_manifest takes a single public key."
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
---

# Mission `0854p-b1-provisioning-context` — CLAIMED 2026-12-26

## Status

Claimed and implemented (2026-12-26). RFC-0854p-b is Accepted (v0.2.0);
the implementation follows its §2 and §Test Vectors.

## RFC

RFC-0854p-b (Networking): Verification Key Lifecycle — Provisioning, Chain
Fetch, Advertisement, Threshold Signing and Admission Checks — Accepted
(v0.2.0), §2, §8, §10, §Test Vectors.

## Dependencies

Missions that must be completed before this one:

- None. This mission is Phase 1 of RFC-0854p-b; `0854p-b2` depends on it.

RFC dependencies: RFC-0854p-b, RFC-0854p-a, RFC-0854, RFC-0859, RFC-0855,
RFC-0853, RFC-0851, RFC-0852.

## Scope

1. **Provisioning module (§2).** Add `dot/pce/vk_context.rs` with
   `VkSigningContext`, fields 1–20 in declared order, `encode_unsigned`,
   `to_canonical_dcs_bytes`, `from_canonical_dcs_bytes`, `signing_preimage`,
   `sign_with_seed`, `verify_signature`, `ProvisionedVkAuthority`
   (`single_key`, `multi_key`, `is_single_key`), `ValidatedVkSigningContext`,
   `VkContextError`, `derive_creator_peer_id`, `compute_mission_hash` and
   `validate_vk_signing_context`.
2. **Step order (§2).** Decode with the step-1 order (version, fields 1–16
   and field 17 id, count bound `TooManySigners` before key bytes and the
   852-byte length bound, remaining fields), then mission binding, key-list
   precedence (empty, duplicate, unsorted, threshold), identity binding,
   mission-hash binding, creator signature and held-context epoch ordering.
   No acceptance step consumes `mission_root_key`; a local comparison is
   advisory only.
3. **Resolution input.** Change `resolve_vk_manifest` to take
   `&ProvisionedVkAuthority`; a single-key authority reproduces the old
   single-key input exactly.
4. **Tests.** Pin the 372-byte context vector (hex, BLAKE3, preimage,
   signature and full hash), the multi-key context, the step-order refusals
   and the stale-root-key acceptance case.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] `VkSigningContext` codec and validation follow §2's step order.
- [x] `resolve_vk_manifest` takes `&ProvisionedVkAuthority`.
- [x] The context vector and refusal tests pass; `cargo fmt -p octo-network`
      and `cargo clippy -p octo-network --all-targets --all-features -- -D warnings` are clean.

### Type Coverage

| RFC-0854p-b type / surface           | Implemented By |
| ------------------------------------ | -------------- |
| `VkSigningContext`, `VkContextError` | This mission   |
| `ProvisionedVkAuthority`             | This mission   |
| Threshold manifest `0x0002`          | `0854p-b2`     |
| Chain fetch and retention            | `0854p-b3`     |
| Gateway advertisement v2             | `0854p-b4`     |
| Acceptance edits and pins            | `0854p-b5`     |
