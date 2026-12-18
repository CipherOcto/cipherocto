---
name: 0985-the-retention-anchor
description: "RFC-0985 specifies the RetentionAnchor surface and names this mission to land it, but the anchor's storage, its publication cadence and its witness set are deliberately left to the mission and are not yet chosen or built. Until a witness the ledger holder does not control commits to an identity's ledger head and full written prefix, truncation and whole-chain rewrite remain declared gaps and no implementation may claim either closed."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - RFC-0984
    - mission:0985-the-configuration-carrier
    - mission:0985-retention-ledger-storage
---

# Mission `0985-the-retention-anchor` v1.0

## Status

Open. Named by RFC-0985 §C7.1.1 and §C7.5 as the mission that closes the
truncation gap and `RetentionGap::WholeChainRewrite`; the RFC says filing it is
the maintainer's step and deliberately leaves the anchor's publication cadence,
its witness set and its storage location to this mission.

The anchor surface itself is implemented and exercised as a value: the signed
five-field layout, the witness-signature preimage under
`RETENTION_ANCHOR_DOMAIN`, and the three presented-ledger verification rules
live in `crates/octo-ident/src/retention_record.rs`. What this mission adds is
the missing infrastructure, not a second construction.

## RFC

RFC-0985 (Networking): The Configuration Carrier

## Precedence and dependencies

- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) §C7.1.1 and §C7.5.
- **Requires RFC-0984** (Accepted 2026-12-16, v0.3.12) for the retention ledger
  this anchor commits to and for `RetentionGap`.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for the
  retention record chain and the anchor surface, and on
  `missions/open/0985-retention-ledger-storage.md` for a persistent ledger to
  anchor.

## What exists, measured

| Fact                                                                                     | Where                                       | State                                                          |
| ---------------------------------------------------------------------------------------- | ------------------------------------------- | -------------------------------------------------------------- |
| `RetentionAnchor` six-field value and its DCS five-field signed layout                   | `crates/octo-ident/src/retention_record.rs` | present                                                        |
| `anchor_signature_preimage` and `verify_retention_anchor` over `RETENTION_ANCHOR_DOMAIN` | `crates/octo-ident/src/retention_record.rs` | present; pure verification, no producer                        |
| Presented-ledger verification rules §C7.1.1(a) to (c)                                    | `verify_presented_ledger`                   | present; no storage system calls it                            |
| Anchor storage, publication cadence and witness set                                      | none                                        | absent — deliberately left to this mission by RFC-0985 §C7.1.1 |
| A witness signature producer whose key the ledger holder does not control                | none                                        | absent                                                         |
| Truncation detection and `RetentionGap::WholeChainRewrite` closure                       | none                                        | declared gaps, not claimed closed                              |

## Target

Implement the anchor infrastructure RFC-0985 §C7.1.1 leaves to this mission:

- **Choose and specify the witness set and its authority.** The witness is the
  chain's governance authority or a consensus-committed publisher, never the
  ledger holder. The derivation or lookup of witness keys must come from agreed
  state, and a holder must not be able to mint an anchor for itself.
- **Choose and implement anchor storage and publication cadence.** The anchor
  commits to the full written prefix of an identity's ledger: `head_epoch`,
  `head_record_hash` (the §C7.1 link hash of the record at `head_epoch`),
  `record_count` and the Merkle `root` over every record ever written at its
  original index, including records the retention policy has since pruned.
  Pruning must never change an anchor.
- **Wire anchor verification onto the presented-ledger read path.** Verify the
  witness signature over `RETENTION_ANCHOR_DOMAIN ‖ dcs(anchor_fields)` first;
  then refuse unless the presented head record's link hash equals
  `head_record_hash` and its epoch equals `head_epoch`; refuse a presented
  record whose `previous` names a predecessor the presented ledger does not hold
  unless it is the earliest presented record and a `ConsistencyProof` shows it
  included in the anchor's `root` at its original index; refuse a presented
  ledger holding fewer records than `record_count` when no such inclusion proof
  is supplied.
- **Close the two declared gaps only when tests prove them.** A whole-chain
  rewrite changes `root` and `record_count` and fails against an anchor signed
  by a witness the holder does not control; a policy prune from the oldest end
  leaves the head intact and still verifies through the inclusion proof; a
  truncation from the newest end changes the head and fails.

## Acceptance Criteria

- [ ] The witness set, its key source and its signature authority are specified
      from agreed state, and a test shows a ledger holder cannot produce an
      accepted anchor without the witness.
- [ ] Anchor storage and publication cadence are implemented, persisted (with a
      migration where storage is Stoolap-backed) and exposed through a read
      path.
- [ ] A verified anchor is produced from an identity's full written prefix and
      carries `identity`, `head_epoch`, `head_record_hash`, `record_count`,
      `root` and `witness_signature` in the RFC-0985 §C7.1.1 layout.
- [ ] Presented-ledger verification enforces the three §C7.1.1 rules in order,
      with the witness signature checked first.
- [ ] A policy prune removes records from the oldest end, leaves the head
      intact, and still verifies through a `ConsistencyProof` against the
      anchor's root; the same ledger without the inclusion proof is refused when
      it holds fewer records than `record_count`.
- [ ] Truncation removes records from the newest end and is refused because
      `head_epoch` and `head_record_hash` fail.
- [ ] A whole-chain rewrite re-signed from genesis fails against the original
      witness-signed anchor because `root` and `record_count` differ.
- [ ] The pinned domain bytes and the five signed field ids are unchanged;
      verification remains a pure (RFC-0008 class A) function of its inputs.
- [ ] No test or document claims either gap closed until the witness-signed
      anchor path is exercised end to end.

## Key Files to Modify

- `crates/octo-ident/src/retention_record.rs` — anchor production and
  verification over a stored ledger prefix; keep the existing value types.
- `crates/octo-ident-storage/src/did_registry.rs` and a new migration under
  `crates/quota-router-storage/migrations/` if anchor storage shares the
  existing DID storage backend.
- The chain governance or consensus publisher that will sign anchors — the
  witness cannot be the ledger holder.
- `crates/octo-ident/src/registry.rs` — the presented-ledger read boundary that
  consults a supplied anchor.

## Notes

- RFC-0985 §C7.1.1 explicitly withdraws the earlier claim that chaining detects
  truncation. The genesis constant distinguishes an absent predecessor from a
  present one; it cannot distinguish an honest start from a truncation.
- A `ConsistencyProof` is single-leaf inclusion only; the anchor-root use is
  what makes the pruned-ledger case checkable.
- Publication cadence and witness set are choices this mission owns; the RFC
  does not choose them, and an implementation must not inherit a default from
  the ledger holder.
