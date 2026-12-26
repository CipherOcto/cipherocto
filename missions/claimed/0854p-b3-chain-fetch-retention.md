---
name: 0854p-b3-chain-fetch-retention
description: "Implements Phase 3 of RFC-0854p-b: VkManifestFetch = 0x000A with its directed carrier and responder obligations, the acquire_manifest_chain driver with 16-round / 16-candidate bounds, acquisition start bounds, the served-mission gate and the 17-manifest retention store with deterministic eviction. The shipped tree returns None for 0x000A and has no fetch or retention code."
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
  - 0854p-b2-threshold-manifest-stwo
---

# Mission `0854p-b3-chain-fetch-retention` — CLAIMED 2026-12-26

## Status

Claimed and implemented (2026-12-26). RFC-0854p-b is Accepted (v0.2.0);
the implementation follows its §1, §3, §7, §10 and §Test Vectors.

## RFC

RFC-0854p-b (Networking) §1, §3, §7, §10, §Test Vectors; RFC-0852 §3.

## Dependencies

- `0854p-b1-provisioning-context` — supplies the authority input.
- `0854p-b2-threshold-manifest-stwo` — supplies the format dispatch.

## Scope

1. **DGP type and codec.** Add `GossipObjectType::VkManifestFetch = 0x000A`,
   `GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH`, and the `VkManifestFetch` DCS codec
   (fields 1–4; 55/87 bytes).
2. **Carrier and responder.** Build the directed `MISSION`-domain carrier with
   `FLAG_DIRECTED` and `ttl_hops = 1`, validate received carriers, drop
   multi-neighbour copies, enforce the served-mission gate, reply at most once
   on the receiving peer link with an ordinary `VkManifest = 0x0009` directed
   object, and enforce the configured per-peer-link reply limit keyed to the
   link.
3. **Acquisition driver.** Add `acquire_manifest_chain` with the §3
   preconditions, 16-round / 16-candidate bounds, candidate classification
   and verification, ordinary-gossip handling, `ChainFetchLimit`, step-4
   ordered resolution and `AcquisitionStartLimiter` for per-mission and
   per-peer starts.
4. **Retention.** Add `VkRetentionStore` with the served-mission set, the
   17-manifest window, configured chain count `M` and byte cap, deterministic
   eviction, duplicate-root reply selection and removal from the served set.
5. **Tests.** Add fetch vectors/refusals, responder/per-link limit tests,
   acquisition driver tests and retention/eviction tests.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] `VkManifestFetch = 0x000A` and its codec/carrier match §3.
- [x] `acquire_manifest_chain` enforces the bounds and state rules.
- [x] Retention and eviction follow §7.
- [x] The tests pass; fmt and clippy are clean.

### Type Coverage

| RFC-0854p-b type / surface             | Implemented By |
| -------------------------------------- | -------------- |
| `VkManifestFetch`, carrier, responder  | This mission   |
| `acquire_manifest_chain`, start bounds | This mission   |
| `VkRetentionStore`                     | This mission   |
| Gateway advertisement v2               | `0854p-b4`     |
