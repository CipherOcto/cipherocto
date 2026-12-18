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

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Implemented 2026-12-18.

Named by RFC-0985 §C7.1.1 and §C7.5 as the mission that closes the
truncation gap and `RetentionGap::WholeChainRewrite`; the RFC says filing it is
the maintainer's step and deliberately leaves the anchor's publication cadence,
its witness set and its storage location to this mission.

Implementation: the witness is the chain's governance authority fixed at
genesis (`ChainGenesis::amendment_authority.authority_did`), its key read from
that DID's document in the registry, and it may not be the ledger holder
(`resolve_anchor_witness`). An anchor is published at most once per identity
per chain epoch with `head_epoch <= current_epoch`
(`publish_anchor_over_ledger`). Anchors persist beside the ledger in migration
`v026__create_did_retention_anchors.sql` (table `did_retention_anchors`),
keyed by canonical hash and `published_at_epoch`; pruning marks ledger rows
pruned so the full written prefix — the anchor input — is unchanged.

The anchor surface itself is implemented and exercised as a value: the signed
five-field layout, the witness-signature preimage under
`RETENTION_ANCHOR_DOMAIN`, and the three presented-ledger verification rules
live in `crates/octo-ident/src/retention_record.rs`. What this mission adds is
the missing infrastructure, not a second construction.

## RFC

RFC-0985 (Networking): The Configuration Carrier

## Precedence and dependencies

- **Requires RFC-0985** §C7.1.1 and §C7.5.
- **Requires RFC-0984** for the retention ledger this anchor commits to and for
  `RetentionGap`.
- Depends on `missions/archived/completed/0985-the-configuration-carrier.md` for the
  retention record chain and the anchor surface, and on
  `missions/archived/completed/0985-retention-ledger-storage.md` for a persistent ledger to
  anchor.

## What exists, measured

| Fact                                                                                     | Where                                                     | State                                                               |
| ---------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------- |
| `RetentionAnchor` six-field value and its DCS five-field signed layout                   | `crates/octo-ident/src/retention_record.rs`               | present                                                             |
| `anchor_signature_preimage` and `verify_retention_anchor` over `RETENTION_ANCHOR_DOMAIN` | `crates/octo-ident/src/retention_record.rs`               | present; pure verification, no producer                             |
| Presented-ledger verification rules §C7.1.1(a) to (c)                                    | `verify_presented_ledger`                                 | present; no storage system calls it                                 |
| Anchor storage, publication cadence and witness set                                      | `crates/octo-ident/src/registry.rs`, migration v026       | present; witness is the genesis governance authority                |
| A witness signature producer whose key the ledger holder does not control                | `AnchorWitness` over `resolve_anchor_witness`             | present; holder cannot witness its own ledger                       |
| Truncation detection and `RetentionGap::WholeChainRewrite` closure                       | `verify_presented_ledger` against a witness-signed anchor | closed when an anchor exists and verifies; no anchor keeps the gaps |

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

- [x] The witness set, its key source and its signature authority are specified
      from agreed state, and a test shows a ledger holder cannot produce an
      accepted anchor without the witness. `resolve_anchor_witness` reads
      `ChainGenesis::amendment_authority.authority_did` and that DID's
      `DidDocument.public_key`; `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority`
      asserts a holder-named witness is refused (`WitnessAuthorityMismatch`) and
      an authority equal to the holder is refused (`WitnessIsLedgerHolder`).
- [x] Anchor storage and publication cadence are implemented, persisted (with a
      migration where storage is Stoolap-backed) and exposed through a read
      path. `RetentionAnchorStore` has in-memory and Stoolap implementations
      over migration `v026__create_did_retention_anchors.sql`;
      `latest_anchor` / `latest_retention_anchor` is the read path;
      `ledger_and_anchor_persist_across_restart` and the cadence refusal
      (`AnchorAlreadyPublishedAtEpoch`) are exercised across a reopen in
      `crates/octo-ident-storage/tests/retention_ledger.rs`.
- [x] A verified anchor is produced from an identity's full written prefix and
      carries `identity`, `head_epoch`, `head_record_hash`, `record_count`,
      `root` and `witness_signature` in the RFC-0985 §C7.1.1 layout.
      `unsigned_retention_anchor` builds the five fields over
      `full_prefix_records`; `publish_anchor_over_ledger` signs and verifies
      them; `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority`
      asserts every field and `verify_retention_anchor`.
- [x] Presented-ledger verification enforces the three §C7.1.1 rules in order,
      with the witness signature checked first. `verify_presented_ledger` calls
      `verify_retention_anchor` first; `anchor_layout_signature_and_presented_ledger_rules`
      asserts a bad witness signature on a head-mismatched anchor reports
      `WitnessSignatureInvalid`, and `verify_ledger_against_anchor` resolves
      the witness and holder keys from agreed state.
- [x] A policy prune removes records from the oldest end, leaves the head
      intact, and still verifies through a `ConsistencyProof` against the
      anchor's root; the same ledger without the inclusion proof is refused when
      it holds fewer records than `record_count`. Exercised by
      `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority`,
      `pruned_presented_ledger_and_record_count_lower_bound`
      (`LedgerShorterThanRecordCount`) and
      `pruned_ledger_verifies_against_anchor_after_restart`.
- [x] Truncation removes records from the newest end and is refused because
      `head_epoch` and `head_record_hash` fail. Asserted in
      `anchor_layout_signature_and_presented_ledger_rules`
      (`AnchorHeadEpochMismatch`) and
      `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority`.
- [x] A whole-chain rewrite re-signed from genesis fails against the original
      witness-signed anchor because `root` and `head_record_hash` differ. In
      `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority` the
      rewrite keeps the same three epochs, so `record_count` is equal and the
      root and head link both change; the verification refuses because the
      rewritten head link changes first (`AnchorHeadHashMismatch`). Rule 1
      checks the head before the root, so the rewrite is refused at that check.
- [x] The pinned domain bytes and the five signed field ids are unchanged;
      verification remains a pure (RFC-0008 class A) function of its inputs. The
      unchanged assertions in
      `anchor_layout_signature_and_presented_ledger_rules` pin
      `RETENTION_ANCHOR_DOMAIN` and field ids 1..=5 byte-for-byte;
      `verify_retention_anchor` and `verify_presented_ledger` are pure functions.
- [x] No test or document claims either gap closed until the witness-signed
      anchor path is exercised end to end. The end-to-end path is exercised by
      `anchor_end_to_end_prune_truncation_rewrite_and_witness_authority` and
      `pruned_ledger_verifies_against_anchor_after_restart`; RFC-0985 §C7.5 and
      §C7.1.1 state that a deployment publishing no anchor retains both gaps.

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
