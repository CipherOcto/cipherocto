---
name: 0854p-b5-acceptance-edits
description: "Applies the RFC-0854p-b §11 acceptance edits to RFC-0854p-a, RFC-0851, RFC-0852 and RFC-0854 on acceptance, updates the RFC index row and architecture version pins, and records VkManifestFetch = 0x000A."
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

# Mission `0854p-b5-acceptance-edits` — CLAIMED 2026-12-26

## Status

Claimed and implemented (2026-12-26). RFC-0854p-b was promoted to Accepted
(v0.2.0) on 2026-12-26 and the §11 edits were applied with the promotion.

## RFC

RFC-0854p-b (Networking) §11; RFC-0854p-a §3, §5, §6, §7, §8, §9, §10, §12,
§Security, §Performance, §Future Work; RFC-0851 §4, §10; RFC-0852 §3, §6, §10,
§Forward Compatibility; RFC-0854 §8.

## Dependencies

- RFC-0854p-b accepted; `0854p-b1`–`0854p-b4` implemented.

## Scope

1. Apply every RFC-0854p-b §11 row to RFC-0854p-a, RFC-0851, RFC-0852 and
   RFC-0854.
2. Bump the target RFC versions and add their Version History rows.
3. Move RFC-0854p-b to `rfcs/accepted/networking/`, set Status Accepted,
   version `0.2.0` and add its Version History row; update the `rfcs/README.md`
   index row.
4. Update the architecture version pins and repoint the fix record to the
   accepted path.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] All §11 edits applied to the four target RFCs.
- [x] RFC index row and architecture pins updated.
- [x] Prettier, fix-protocol check and crate lint/tests are clean.
