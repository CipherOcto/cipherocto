---
name: 0854p-a3-vk-registry-integration
description: "Implements Phase 3 of RFC-0854p-a: wire resolved entries into VerifierRegistry with the RFC-0859 §5.6 backend field, add the revocation refusal tests and the rotation-boundary test at epoch E, and apply the §13 acceptance edits to RFC-0854 §7/§8 and RFC-0852 §3 when the amendment is accepted. The shipped tree has no VK resolution caller, no revocation refusal tests tied to a VK manifest, and VerifierEntry has no backend field."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0854p-a
    - RFC-0859
    - RFC-0854
    - RFC-0852
    - 0854p-a2-vk-signing-rotation-resolution
    - pce-pipeline-has-no-verifier-behind-its-refusal
---

# Mission `0854p-a3-vk-registry-integration` — CLAIMED 2026-12-24

## Status

Claimed and implemented (2026-12-24); the §13 acceptance edits remain deferred until RFC-0854p-a is accepted. RFC-0854p-a remains Draft.

## RFC

RFC-0854p-a (Networking): Verification Key Lifecycle — Draft (v0.2.3),
§8, §9, §10, §13; RFC-0859 (Networking) §5.6, §10.

## Dependencies

Missions that must be completed before this one:

- `0854p-a2-vk-signing-rotation-resolution` — supplies `resolve_vk_manifest`,
  `ResolvedVk` and the DGP carrier.
- `pce-pipeline-has-no-verifier-behind-its-refusal` — supplies the
  `VerifierEntry.backend` field per RFC-0859 §5.6.

RFC dependencies: RFC-0854p-a (Draft), RFC-0859 (Draft), RFC-0854, RFC-0852.

## Scope

1. **Registry integration (§8 step 9).** Wire resolved Active records into
   `VerifierRegistry` (`dot/pce/registry.rs`, and the DPS registry pointer in
   `dps/verifier.rs` without duplicating key state) so every resolved entry
   carries `verification_key`, `registered_at = manifest.epoch`,
   `expires_at` as §8 step 9 defines, and the RFC-0859 §5.6 `backend` supplied
   by the caller. Keep one `VerifierEntry` per `proof_system_id`.
2. **Caller-side failure and epoch rules.** Ensure a failed
   `resolve_vk_manifest` leaves the caller's registry and `last_accepted`
   untouched, a successful one advances `last_accepted` to `resolved.accepted`
   even with zero Active records, and `evict_expired` removes a revoked entry at
   its first inactive epoch while never installing a successor.
3. **Revocation and rotation tests.** Add the revocation refusal tests against
   the RFC-0854p-a §revocation vectors and the rotation-boundary test at epoch
   `E` (the incoming record becomes active at its `valid_from_epoch`; the
   outgoing one stops at its `valid_until_epoch`; no overlap). Cover
   `revoked_at_epoch == valid_from_epoch` and `valid_until_epoch <
revoked_at_epoch`.
4. **Acceptance edits (§13).** Only after RFC-0854p-a is accepted, apply the
   §13 deletions/pointers in
   `rfcs/accepted/networking/0854-deterministic-proof-substrate.md` §7/§8 and
   record `GossipObjectType::VkManifest = 0x0009` in
   `rfcs/draft/networking/0852-deterministic-gossip-protocol.md` §3. Do not
   edit the Accepted RFC while the amendment is still Draft; the RFC-0854
   error-path vector at `1_048_576` is part of the same acceptance edit and is
   recorded in the RFC-0859 v2.1.3 fix record as deferred to this step.
5. **Tests.** Cover registry construction from a resolved manifest, the backend
   field round-trip, refusal non-mutation, the epoch-boundary re-resolution,
   and the revoked/rotated entry lifetime.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] Resolved entries reach `VerifierRegistry` with the RFC-0859 §5.6
      `backend` field and the §8 step 9 `expires_at`.
- [x] A failed resolution mutates neither the caller's registry nor
      `last_accepted`; a successful one advances `last_accepted`.
- [x] Revocation and rotation-boundary tests pass, including the equality and
      earlier-valid-until edges.
- [ ] The §13 edits are applied to RFC-0854 and RFC-0852 only on acceptance (deferred: RFC-0854p-a is Draft).
- [x] `cargo fmt -p octo-network` and `cargo clippy --all-targets
--all-features -- -D warnings` are clean.

### Type Coverage

| RFC-0854p-a type / surface             | Implemented By                                    |
| -------------------------------------- | ------------------------------------------------- |
| Registry integration, backend field    | This mission                                      |
| Revocation and rotation-boundary tests | This mission                                      |
| §13 acceptance edits                   | This mission (on acceptance)                      |
| `resolve_vk_manifest`, `ResolvedVk`    | `0854p-a2-vk-signing-rotation-resolution`         |
| `VerifierEntry.backend`, `PceBackend`  | `pce-pipeline-has-no-verifier-behind-its-refusal` |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

The §13 text edits are conditional on RFC-0854p-a acceptance; the code work is
not. Do not touch the Accepted RFC-0854 text while RFC-0854p-a remains Draft.
