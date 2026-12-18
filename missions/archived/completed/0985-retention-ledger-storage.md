---
name: 0985-retention-ledger-storage
description: "RFC-0985 §C7 defines the chained epoch retention record, its link, its inclusion proof and the root-key authorized write, and RFC-0984 §R2 makes retained_epochs agreed state, but no storage holds the ledger. The write boundary injects a RetainedEpochsSource whose default is NoRetainedEpochs, so APPEND_ONLY_LEDGER admission sees no retained records and the ledger policy is inert in a default deployment. This mission adds the persistent ledger substrate and wires the provider to it."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - RFC-0984
    - RFC-0983
    - mission:0985-the-configuration-carrier
    - mission:0984-the-epoch-retention-policy-seam
---

# Mission `0985-retention-ledger-storage` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Implemented 2026-12-18.

RFC-0984 §Future Work names the ledger substrate and RFC-0985 Q3 leaves
the ledger's location to the deployment. This mission is the deployment
substrate for the record shape, chaining and proofs RFC-0985 §C7 already
specifies; it does not invent a second record shape or a second verification
construction.

Implementation: the ledger lives beside the DID rows in the same Stoolap
database (migration `v025__create_did_retention_ledger.sql`, table
`did_retention_ledger`) and has the in-memory counterpart
`InMemoryRetentionLedger`. `RetentionLedger` is the storage-neutral contract;
`verify_append_record` reuses `verify_signed_epoch_record`, `expected_previous`
and `RetentionRecordError`; `LedgerRetainedEpochs` is the storage-backed
`RetainedEpochsSource` installed by `with_ledger()` on both registries. A
default construction keeps `NoRetainedEpochs`.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C7, §C7.2, §C7.3, §C7.4;
RFC-0984 (Networking): The Epoch Retention Policy Seam — §R2 and §Determinism.

## Precedence and dependencies

- **Requires RFC-0985** §C7 for the record, the link, the inclusion proof and
  the root-key authorized write (§C7.4).
- **Requires RFC-0984** §R2 and §Determinism for `retained_epochs` as agreed
  state.
- **Requires RFC-0983** for the authorized write path a ledger record is written
  through.
- Depends on `missions/archived/completed/0985-the-configuration-carrier.md` for the record
  types and pure verification functions, and on
  `missions/archived/completed/0984-the-epoch-retention-policy-seam.md` for the write
  boundary and `RetainedEpochsSource`.

## What exists, measured

| Fact                                                                                   | Where                                                                                              | State                                       |
| -------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| `EpochRetentionRecord`, `SignedEpochRecord`, `ConsistencyProof` and their DCS encoders | `crates/octo-ident/src/retention_record.rs`                                                        | present                                     |
| `genesis_previous`, `record_link`, `expected_previous`, `append_epoch_record`          | `crates/octo-ident/src/retention_record.rs`                                                        | present; pure functions, nothing persists   |
| `verify_signed_epoch_record`, `verify_retention_ledger`, `verify_consistency_proof`    | `crates/octo-ident/src/retention_record.rs`                                                        | present; pure verification                  |
| `RetainedEpochsSource` and the `NoRetainedEpochs` default                              | `crates/octo-ident/src/registry.rs`                                                                | present; default returns no records         |
| Persistent storage of a ledger, its append path and its read path                      | `crates/octo-ident-storage/src/did_registry.rs`, `crates/octo-ident/src/in_memory_did_registry.rs` | present; migration v025                     |
| `APPEND_ONLY_LEDGER` seeing a default deployment's retained epochs                     | `LedgerRetainedEpochs` installed by `with_ledger()`                                                | present when installed; default stays empty |

## Target

Add the persistent ledger substrate and wire it into the write boundary:

- **Storage.** Choose the ledger's physical location (beside the identity's DID
  row, a chain-level store, or another deployment choice) and implement it in
  the storage crates with a migration where a Stoolap table or column is added.
  One ledger per identity, records retained in ascending epoch order.
- **Append path.** An append accepts a `SignedEpochRecord` and verifies before
  persisting: the root key's signature over the record first (RFC-0985 §C7.2),
  then the identity, the `RESERVED_EPOCH` refusal, the strictly ascending epoch
  rule, and the `previous` link against the greatest retained epoch strictly
  less than the new one (or `genesis_previous` when none exists), computed with
  `record_link`, never a leaf hash. A rewrite of an earlier record or a bad
  signature is refused at the boundary and nothing is persisted (§C7.4).
- **Read path.** Implement `RetainedEpochsSource` over the storage so the
  retention boundary reads agreed state; expose the ordered records for
  presented-ledger verification and inclusion proofs. The existing
  `NoRetainedEpochs` default stays as the honest state for a deployment that
  holds no ledger.
- **Wiring.** Provide the builder method that installs the storage-backed
  provider on `InMemoryDidRegistry` and `StoolapDidRegistry`; a default
  construction must not silently fabricate retained epochs.

## Acceptance Criteria

- [x] Ledger storage is persisted with a migration if Stoolap-backed, and reads
      back the record's `identity`, `epoch`, `previous` and `body` unchanged.
      Migration `v025__create_did_retention_ledger.sql`; exercised by
      `crates/octo-ident-storage/tests/retention_ledger.rs`
      (`ledger_and_anchor_persist_across_restart`) and
      `InMemoryRetentionLedger` round-trip in
      `crates/octo-ident/src/in_memory_did_registry.rs`.
- [x] An authoring helper computes a new record's `previous` from the greatest
      retained epoch strictly lower than its own, or `genesis_previous` when
      none exists; non-contiguous epochs link correctly rather than to epoch
      minus one. `append_epoch_record` over `expected_previous`, exercised by
      `ledger_round_trip_links_non_contiguous_epochs_and_proves_inclusion`
      (epochs 2, 9, 20).
- [x] Appending verifies the signature before linkage and refuses a forged
      signature, a malformed payload, a reserved epoch, a non-ascending epoch, a
      broken `previous` link and a rewrite of an earlier record.
      `verify_append_record` checks the signature first; each refusal is
      asserted in `append_refuses_bad_signature_reserved_epoch_order_link_rewrite_and_hash`
      (forged signature, tampered body, reserved epoch 0, lower epoch 3, broken
      link, duplicate epoch 5 rewrite, wrong root key) and nothing refused is
      persisted.
- [x] `RetainedEpochsSource` over the storage returns the persisted epochs and
      feeds `APPEND_ONLY_LEDGER`'s admission so a reused retained epoch is
      refused and an unretained eviction is refused as RFC-0984 §R2 defines.
      `LedgerRetainedEpochs` reads the stored presented ledger;
      `ledger_backed_source_feeds_append_only_ledger_admission` asserts a reuse
      of retained epoch 9 is refused (`EpochReused { epoch: 9 }`), eviction of
      unretained epoch 4 is refused (`EpochEvicted { epoch: 4 }`), and a default
      construction without a ledger source fabricates no retained epochs.
- [x] `resolve_in_chain` and the retention boundary's constructed `store`
      read the same ledger; no per-node ledger state is kept outside storage.
      Both registries own one ledger `Arc`: `with_ledger()` installs
      `LedgerRetainedEpochs` over that same `Arc`, and
      `ledger_builder_shares_storage_across_rebuilt_registries` shows a rebuilt
      registry sees the same storage while a fresh construction holds none.
- [x] Tests cover append, read, refusal cases, non-contiguous linking,
      inclusion proofs over the stored records, and rebuilding after restart.
      `crates/octo-ident/tests/tv_0985_retention_record.rs` and the test modules
      in `in_memory_did_registry.rs` and `crates/octo-ident-storage/tests/retention_ledger.rs`.
- [x] The ledger substrate does not create a second record encoding or a second
      link/leaf construction; the RFC-0985 constants and field ids are reused.
      `verify_append_record` and the storage code call the existing
      `verify_signed_epoch_record`, `expected_previous`, `record_link`,
      `epoch_record_signature_preimage` and `encode_epoch_retention_record_dcs`.

## Key Files to Modify

- `crates/octo-ident/src/retention_record.rs` — storage-neutral append and
  ordered-read contracts over the existing types and verifiers.
- `crates/octo-ident/src/registry.rs` — the storage-backed
  `RetainedEpochsSource`; keep the trait.
- `crates/octo-ident-storage/src/did_registry.rs` and a migration under
  `crates/quota-router-storage/migrations/` for the persisted ledger.
- `crates/octo-ident/src/in_memory_did_registry.rs` — the in-memory counterpart
  and the builder wiring.

## Notes

- RFC-0985 Q3 leaves the ledger's location to the deployment. A deployment
  choice is not a freedom to change the record bytes or the link construction.
- The ledger's writer is not a second authority (§C7.4): the identity's root key
  authorizes each record and a record that does not verify against it is
  refused at the storage boundary.
- The anchor surface and its publication cadence are the separate mission
  `missions/archived/completed/0985-the-retention-anchor.md`.
