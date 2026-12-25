---
name: 0854p-a2-vk-signing-rotation-resolution
description: "Implements Phase 2 of RFC-0854p-a: the HKDF-BLAKE3 vk_signing_seed derivation and manifest signing preimage (§5), resolve_vk_manifest in the §8 order with the §6 non-overlap invariant and §7 revocation bounds, and the GossipObjectType::VkManifest = 0x0009 DGP carrier with its payload binding. The shipped tree has no VK signing key, no manifest signature, no resolution procedure and returns None for 0x0009 in dgp::object::GossipObjectType::from_u16."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0854p-a
    - RFC-0853
    - RFC-0850
    - 0854p-a1-vk-record-manifest-codec
---

# Mission `0854p-a2-vk-signing-rotation-resolution` — CLAIMED 2026-12-24

## Status

Claimed and implemented (2026-12-24). RFC-0854p-a is Accepted (v0.3.0); the implementation follows its v0.2.3 text, and no rule changed in the acceptance edit.

## RFC

RFC-0854p-a (Networking): Verification Key Lifecycle — Accepted (v0.3.0),
§5, §6, §7, §8, §9.

## Dependencies

Missions that must be completed before this one:

- `0854p-a1-vk-record-manifest-codec` — supplies the `VkRecord`/`VkManifest`
  codecs, `vk_root`, `VkRecordState` and `VkError` this mission builds on.

RFC dependencies: RFC-0854p-a (Accepted), RFC-0853, RFC-0850.

## Scope

1. **`vk_signing_seed` and manifest signature (§5).** Derive the signing seed
   with RFC-0853 §1.1's `HKDF-BLAKE3` using the RFC's named arguments (salt
   `"cipherocto/dps/vk/sign/v1"`, `ikm = mission_root_key`, info verbatim,
   length 32), with any salt longer than 32 bytes truncated per RFC-0853 §1.1;
   derive `vk_signing_public_key = Ed25519_public_key(vk_signing_seed)`. Build
   the domain-separated signing preimage `"cipherocto/vk/manifest/v1" || unsigned
manifest` (25-byte tag) and verify it with `vk_signing_public_key`, refusing
   a bad signature with `VkError::InvalidSignature`.
2. **`resolve_vk_manifest` (§8).** Implement the ordered procedure over the
   manifest bytes, mission context (`network_id`, `mission_id`,
   `vk_signing_public_key`), `current_epoch`, and
   `last_accepted: Option<AcceptedVkManifest>`, returning
   `ResolvedVk { registry: VerifierRegistry, accepted: AcceptedVkManifest }` or
   `VkError`:
   - steps 1–7 are refusals, with the listed error precedence and no mutation
     of the caller's registry or `last_accepted` on failure;
   - step 7 refuses a first manifest with a predecessor
     (`PreviousRootMismatch`), a successor whose `previous_vk_root` does not
     equal the held `vk_root` (`PreviousRootMismatch`), and a successor whose
     `epoch` is not strictly greater (`NonMonotonicEpoch`);
   - step 8 classifies each record at `current_epoch` in the Revoked →
     NotYetActive → Expired → Active precedence, omitting non-Active records;
   - step 9 builds `VerifierRegistry` entries keyed by `proof_system_id` from
     the Active records with `verification_key`, `registered_at =
manifest.epoch`, and `expires_at = valid_until_epoch.or(revoked_at_epoch)`
     for `status = 0x01` else `valid_until_epoch`. The `backend` field is set
     by the caller (mission `0854p-a3`), not by the manifest;
   - `accepted` is `AcceptedVkManifest { vk_root: manifest.vk_root, epoch:
manifest.epoch }`; the caller advances `last_accepted` to it on success
     even with zero Active records.
     Enforce the §6 non-overlap invariant (`EntryOverlap` on overlapping active
     intervals for one proof system) and the §7 revocation bounds
     (`revoked_at_epoch` inside the validity interval as §7 requires).
3. **`VkRecordState` classification tests (§9).** Cover
   `valid_until_epoch = None`, `revoked_at_epoch == valid_from_epoch`, and a
   revoked record still before its revocation epoch (`expires_at` is the
   earlier present bound; `valid_until_epoch = None` yields
   `Some(revoked_at_epoch)`).
4. **DGP carrier (§8).** Add `GossipObjectType::VkManifest = 0x0009` in
   `crates/octo-network/src/dgp/object.rs` (enum, `from_u16`, and any
   to-u16 mapping), with the `MISSION` gossip domain and manifest
   `mission_id`; the object payload is the canonical manifest bytes of at most
   `16_781_587` bytes. Document the forwarding vs consuming rule: a relay MAY
   forward unverified bytes, a consumer MUST run `resolve_vk_manifest`.
5. **Epoch-boundary re-resolution.** Document (and, where a caller exists, wire)
   the mandatory re-resolution at each shared epoch boundary; a cached registry
   MUST NOT be reused past its next `valid_from_epoch`/`valid_until_epoch`/
   `revoked_at_epoch` boundary.
6. **Tests.** Cover the signing preimage byte length and tag, bad signature,
   chain check in both directions, non-monotonic epoch, overlap, duplicate
   record, `UnknownProofSystem`, `VerificationKeyTooLarge`, `TooManyRecords`,
   `previous_vk_root` mismatch, zero-Active success, failure non-mutation,
   and the §Rotation and Revocation refusal vectors.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [x] `vk_signing_seed` matches RFC-0853 §1.1's `HKDF-BLAKE3` with the §5 named
      arguments and the preimage verifies under `vk_signing_public_key`.
- [x] `resolve_vk_manifest` follows the §8 order, returns `ResolvedVk`, and
      leaves the caller's registry and `last_accepted` untouched on failure.
- [x] The §6 non-overlap invariant and §7 revocation bounds are enforced.
- [x] `expires_at` follows the §8 step 9 expression for active and revoked
      records.
- [x] `GossipObjectType::VkManifest = 0x0009` is added with its payload bound
      and domain.
- [x] The refusal vectors pass; `cargo fmt -p octo-network` and `cargo clippy
--all-targets --all-features -- -D warnings` are clean.

### Type Coverage

| RFC-0854p-a type / surface                     | Implemented By                      |
| ---------------------------------------------- | ----------------------------------- |
| `vk_signing_seed`, manifest signature preimage | This mission                        |
| `resolve_vk_manifest`                          | This mission                        |
| `AcceptedVkManifest`, `ResolvedVk`             | This mission                        |
| `GossipObjectType::VkManifest = 0x0009`        | This mission                        |
| `VerifierEntry.backend` integration            | `0854p-a3-vk-registry-integration`  |
| `VkRecord`, `VkManifest`, `vk_root`            | `0854p-a1-vk-record-manifest-codec` |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

The RFC is Draft; `GossipObjectType::VkManifest` is recorded in RFC-0852 §3 on
acceptance (mission `0854p-a3` carries the acceptance edits). Do not duplicate
key state outside the manifest: `resolve_vk_manifest` is the single resolution
path and `VerifierRegistry` keeps one entry per `proof_system_id`.
