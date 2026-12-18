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

Open. RFC-0984 §Future Work names the ledger substrate and RFC-0985 Q3 leaves
the ledger's location to the deployment. This mission is the deployment
substrate for the record shape, chaining and proofs RFC-0985 §C7 already
specifies; it does not invent a second record shape or a second verification
construction.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C7, §C7.2, §C7.3, §C7.4;
RFC-0984 (Networking): The Epoch Retention Policy Seam — §R2 and §Determinism.

## Precedence and dependencies

- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) §C7 for the record, the
  link, the inclusion proof and the root-key authorized write (§C7.4).
- **Requires RFC-0984** (Accepted 2026-12-16, v0.3.12) §R2 and §Determinism for
  `retained_epochs` as agreed state.
- **Requires RFC-0983** for the authorized write path a ledger record is written
  through.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for the record
  types and pure verification functions, and on
  `missions/claimed/0984-the-epoch-retention-policy-seam.md` for the write
  boundary and `RetainedEpochsSource`.

## What exists, measured

| Fact                                                                                   | Where                                       | State                                     |
| -------------------------------------------------------------------------------------- | ------------------------------------------- | ----------------------------------------- |
| `EpochRetentionRecord`, `SignedEpochRecord`, `ConsistencyProof` and their DCS encoders | `crates/octo-ident/src/retention_record.rs` | present                                   |
| `genesis_previous`, `record_link`, `expected_previous`, `append_epoch_record`          | `crates/octo-ident/src/retention_record.rs` | present; pure functions, nothing persists |
| `verify_signed_epoch_record`, `verify_retention_ledger`, `verify_consistency_proof`    | `crates/octo-ident/src/retention_record.rs` | present; pure verification                |
| `RetainedEpochsSource` and the `NoRetainedEpochs` default                              | `crates/octo-ident/src/registry.rs`         | present; default returns no records       |
| Persistent storage of a ledger, its append path and its read path                      | none                                        | absent                                    |
| `APPEND_ONLY_LEDGER` seeing a default deployment's retained epochs                     | none                                        | sees an empty slice today                 |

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

- [ ] Ledger storage is persisted with a migration if Stoolap-backed, and reads
      back the record's `identity`, `epoch`, `previous` and `body` unchanged.
- [ ] An authoring helper computes a new record's `previous` from the greatest
      retained epoch strictly lower than its own, or `genesis_previous` when
      none exists; non-contiguous epochs link correctly rather than to epoch
      minus one.
- [ ] Appending verifies the signature before linkage and refuses a forged
      signature, a malformed payload, a reserved epoch, a non-ascending epoch, a
      broken `previous` link and a rewrite of an earlier record.
- [ ] `RetainedEpochsSource` over the storage returns the persisted epochs and
      feeds `APPEND_ONLY_LEDGER`'s admission so a reused retained epoch is
      refused and an unretained eviction is refused as RFC-0984 §R2 defines.
- [ ] `resolve_in_chain` and the retention boundary's constructed `store`
      read the same ledger; no per-node ledger state is kept outside storage.
- [ ] Tests cover append, read, refusal cases, non-contiguous linking,
      inclusion proofs over the stored records, and rebuilding after restart.
- [ ] The ledger substrate does not create a second record encoding or a second
      link/leaf construction; the RFC-0985 constants and field ids are reused.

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
  `missions/open/0985-the-retention-anchor.md`.
