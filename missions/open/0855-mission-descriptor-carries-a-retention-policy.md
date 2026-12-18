---
name: 0855-mission-descriptor-carries-a-retention-policy
description: "RFC-0985 §C6.3 requires every mission to carry a retention policy, binds MissionParams.retention_policy above the chain floor, and then records that RFC-0855 §2.2's MissionDescriptor has no retention field and §2.1's mission_hash does not cover one. The amendment is specified and named here: add retention_policy as a u16 after flags in the canonical serialization order and widen mission_hash to cover it, then implement the field and the hash change."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0855
    - RFC-0985
    - mission:0985-the-configuration-carrier
---

# Mission `0855-mission-descriptor-carries-a-retention-policy` v1.0

## Status

Open. RFC-0985 §C6.3 names this mission and this path as the carrier of the
amendment to RFC-0855 that gives `MissionDescriptor` a retention policy field.
Filing it is the maintainer's step and is done here; the amendment belongs in
its own change with its own review, not inside another RFC's fix pass.

## RFC

RFC-0855 (Networking): Mission Overlay Networks — §2.1 `mission_hash` and §2.2
`MissionDescriptor`, amended as specified by RFC-0985 §C6.3.

## Precedence and dependencies

- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) §C6.3, which states the
  exact amendment: append `retention_policy: u16` after `flags` in
  `MissionDescriptor`'s canonical serialization order and widen
  `mission_hash` to cover it.
- **Requires RFC-0855** (Accepted), whose §2.1 and §2.2 are amended.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for
  `MissionParams`, `MissionBounds` and the chain configuration that supplies
  the regime and the floor.

## What exists, measured

| Fact                                                                                         | Where                                     | State                                     |
| -------------------------------------------------------------------------------------------- | ----------------------------------------- | ----------------------------------------- |
| `MissionParams` carries `retention_policy` and `validate_against` narrows against the bounds | `crates/octo-ident/src/chain.rs`          | present as a validation view              |
| `MissionDescriptor` fields and canonical serialization order end at `flags`                  | `crates/octo-network/src/mon/topology.rs` | present; no retention field               |
| `mission_hash = BLAKE3-256(creator_peer_id ‖ creation_epoch ‖ genesis_nonce)`                | `crates/octo-ident/src/mission.rs`        | present; does not cover descriptor fields |
| `retention_policy` in the mission descriptor                                                 | none                                      | absent — the field this amendment adds    |
| `MissionParams` reading its policy from the descriptor and refusing when absent              | none                                      | absent                                    |

## Target

Apply the RFC-0985 §C6.3 amendment as one change:

- **Amend RFC-0855 §2.2.** Add `retention_policy: u16` to `MissionDescriptor`,
  appended after `flags` in the canonical serialization order. No existing
  field is reordered. The value is an `EpochRetentionPolicyId` inner value
  encoded big-endian in two bytes, as RFC-0984's type allocates it.
- **Amend RFC-0855 §2.1.** Widen `mission_hash` to cover `retention_policy`
  alongside the descriptor fields it must cover. Two missions with the same
  creator, epoch and nonce but different retention policies must not collide.
- **Implement the descriptor field.** Update `MissionDescriptor` in
  `crates/octo-network/src/mon/topology.rs` to carry `retention_policy`, and
  update the canonical serialization and any descriptor byte fixture with the
  field appended after `flags`.
- **Implement the hash widening.** Update `MissionId::derive_hash` and its
  callers in `crates/octo-ident/src/mission.rs` to cover the policy (and the
  descriptor fields the amendment covers), with a test that changing only
  `retention_policy` changes `mission_hash`.
- **Wire `MissionParams` to the descriptor.** Read `MissionParams.retention_policy`
  from the descriptor field; an implementation that cannot produce that field
  must refuse mission creation rather than accept a `MissionParams` whose
  `retention_policy` has no serialized home (RFC-0985 §C6.3). Do not introduce
  a parallel mission carrier.

## Acceptance Criteria

- [ ] RFC-0855 §2.2's canonical serialization order carries
      `retention_policy: u16` appended after `flags`, with its byte encoding
      pinned.
- [ ] RFC-0855 §2.1's `mission_hash` preimage covers `retention_policy`; a
      changed policy with identical creator, epoch and nonce changes the hash.
- [ ] `MissionDescriptor` in `crates/octo-network/src/mon/topology.rs` carries
      the field in the same position and serialization order.
- [ ] `MissionParams.retention_policy` is read from the descriptor and mission
      creation is refused when the descriptor cannot supply it.
- [ ] A behaviour test pins the append position, the two-byte encoding and the
      hash derivation; existing descriptor and mission-id fixtures are updated
      for the clean break.
- [ ] No parallel descriptor or retention-only carrier is introduced.

## Key Files to Modify

- `crates/octo-network/src/mon/topology.rs` — `MissionDescriptor` field and
  serialization.
- `crates/octo-ident/src/mission.rs` — `MissionId::derive_hash` and mission id
  construction.
- `crates/octo-ident/src/chain.rs` — `MissionParams` to descriptor binding and
  refusal when the field is absent.
- RFC-0855 and RFC-0985's cross-reference remain consistent with the amendment
  once accepted.

## Notes

- RFC-0985 §C6.3 states this amendment is the same change as the wider
  `mission_hash` widening it lists under Future Work; the scope here is the
  amendment as §C6.3 specifies it.
- The amendment changes an Accepted RFC's hash preimage; it is a clean break
  with no compatibility window, per `docs/BLUEPRINT.md` §Compatibility.
