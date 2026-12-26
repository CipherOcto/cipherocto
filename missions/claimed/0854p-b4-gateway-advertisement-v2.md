---
name: 0854p-b4-gateway-advertisement-v2
description: "Implements Phase 4 of RFC-0854p-b: vk_roots_root in GatewayAdvertisement, version bump to 2, the canonical DCS fields-1–12 signing preimage covering overlay_endpoints, the five-field endpoint order validation, and the vk_roots_root computation and vector tests."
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

# Mission `0854p-b4-gateway-advertisement-v2` — CLAIMED 2026-12-26

## Status

Claimed and implemented (2026-12-26). RFC-0854p-b is Accepted (v0.2.0);
the implementation follows its §4 and §Test Vectors.

## RFC

RFC-0854p-b (Networking) §4, §9, §Test Vectors; RFC-0851 §4, §10.

## Dependencies

- None within RFC-0854p-b; depends on RFC-0851 and RFC-0852 acceptance edits
  by `0854p-b5`.

## Scope

1. **Advertisement v2 (§4).** Add `vk_roots_root` as field 11, bump the
   advertisement version to `0x0002`, define `to_signing_bytes` over the
   canonical DCS encoding of fields 1–12 (including the field-12 endpoint
   DVEC), `validate_v2`, `sign_with_seed` and `verify_signature`.
2. **Endpoint ordering.** Encode and validate endpoints in the strictly
   ascending five-field order `(transport_type, endpoint_hash, priority,
bandwidth_class, flags)`, refusing a non-ascending list at verification.
3. **`vk_roots_root`.** Add the domain-separated non-duplicating Merkle tree
   over sorted `(mission_id, vk_root)` pairs, with the empty-set zero root.
4. **Tests.** Pin the 400-byte GADV v2 preimage, hash, public key and
   signature, the two- and three-entry `vk_roots_root` vectors, and the
   version/ordering refusals; update `tests/gdp_discovery.rs`.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] `GatewayAdvertisement` v2 carries `vk_roots_root` and signs fields 1–12.
- [x] Endpoint ordering and `vk_roots_root` computation match §4.
- [x] Vectors and refusal tests pass; fmt and clippy are clean.
