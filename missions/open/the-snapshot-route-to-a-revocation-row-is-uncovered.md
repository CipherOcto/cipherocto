---
name: the-snapshot-route-to-a-revocation-row-is-uncovered
description: "RFC-0957-A2's D12 and R18 record that a snapshot install is a second route to the same revocation row. R13a covers DELETE, TRUNCATE and DROP but not a snapshot-borne INSERT, and the registry has no public path that installs a snapshot segment into a live reader — the tree records this as blocked under TODO(mission 0977b). A revocation could be installed without passing the checks the WAL tail applies. Created by RFC-0957-A2's Condition 2a."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0978
---

# Mission `the-snapshot-route-to-a-revocation-row-is-uncovered` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2a** when that RFC was accepted on
2026-12-06. AC10 is unchecked and depends on this.

## The gap

RFC-0957-A2's R13a states that a revocation row is never updated or deleted, and
the `revocation_events` table is declared `APPEND ONLY` so the substrate refuses
`DELETE`, `TRUNCATE` and `DROP`. That covers the destructive routes.

**It does not cover a snapshot-borne `INSERT`.** A snapshot install is a second
route to the same row: a revocation row arriving by snapshot could be installed
without passing the checks a WAL-tail row passes, and a snapshot could remove or
shadow a revocation row the reader already holds.

R18 states the requirement: a revocation row that arrives by snapshot install
MUST be verified exactly as one that arrives over the WAL tail, and a snapshot
MUST NOT remove or shadow a revocation row the reader already holds.

The registry cannot satisfy R18 today, for a reason that is not its own: **there
is no public path that installs a snapshot segment into a live reader.** The tree
records this as blocked under `TODO(mission 0977b)`, and the blocked reason names
RFC-0978's R13.

## A note on R18's two halves

RFC-0957-A2 records that R18's **verification** half may be close to vacuous:
read-time verification is arrival-agnostic, so "verified exactly as a WAL row"
may add nothing beyond R7 and R8. Its **shadow** half may duplicate what
RFC-0978 already forbids. This mission should settle both rather than assume
either — if the verification half adds nothing, R18 should be restated rather
than implemented for its own sake.

## What this mission must do

1. Give the registry a public path that installs a snapshot segment into a live
   reader, or record why it cannot have one.
2. Extend R13a's coverage to a snapshot-borne `INSERT`.
3. Settle whether R18's verification half adds anything beyond R7 and R8, and
   restate R18 if it does not.

## Acceptance

- A revocation row arriving by snapshot passes exactly the checks a WAL-tail row
  passes.
- A snapshot can neither remove nor shadow a revocation row the reader already
  holds.
- D12 is discharged, or re-recorded with the remaining exposure stated.
- AC10 is checked.

## References

- RFC-0957-A2 §3.4 (R13a), §3.5 (R18), §4 (D12), §5 (AC10), §10 Condition 2a
- RFC-0978 — R12 (the append-only refusal) and R13 (the snapshot install path)
- `crates/octo-ident-storage/tests/revocation_proofs.rs` — the blocked vector under
  `TODO(mission 0977b)`
