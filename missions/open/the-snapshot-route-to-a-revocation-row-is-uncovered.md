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

Open, but **the mission's premise is stale and its central question is now
answered** (2026-12-06). See "Scoped against the tree" below: the snapshot route
**exists**, it is **proven**, and **neither half of R18 needs implementing** —
the substrate already satisfies the shadow half and read-time verification
already satisfies the other. What remains is a proof against
`revocation_events` specifically, and a separate anomaly the probes surfaced.

Created by RFC-0957-A2's **Condition 2a** when that RFC was accepted on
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

## Scoped against the tree — the route exists, and R18 may add nothing

**1. The route is not missing. `install_snapshot` is public and proven.**
`octo_sync::adapter::DatabaseSyncAdapter` exposes `regenerate_snapshot`,
`read_snapshot_segment` and `install_snapshot`, and
`crates/octo-storage-core/tests/replicated_apply_compliance.rs`'s **TV-0978-12**
installs a snapshot into a live reader and asserts the watermark becomes the
snapshot's cut. **It passes.** So the blocked reason carried by
`revocation_proofs.rs`'s TV-0977-9 — "the reader has no public path that
installs a snapshot segment into a live reader and advances its watermark to the
snapshot's cut" — **is false of the tree as it stands.**

**2. A snapshot set shares ONE cut, and a mixed set is refused.** Segments
generated at different cuts cannot be combined: the substrate answers
`SchemaDrift { reason: "the segment's cut is 4 and the set's cut is 6; the
tables of one snapshot set share one cut" }`. So a partial or stitched set
cannot be used to assemble a state the writer never published. That closes an
attack the mission did not name.

**3. An older snapshot install does NOT remove a row the reader holds.**
`crates/octo-storage-core/tests/snapshot_install_cannot_shadow_a_held_row.rs`
installs a newer set and then re-installs the older one. The install **succeeds**
and reports the older cut, and **the row from the later cut is still held**. The
install is a **merge, not a replace**. **So R18's shadow half is already
satisfied by the substrate**, and a revocation row a snapshot could remove — a
capability that revives — is not reachable by this route.

**4. R18's verification half adds nothing, which confirms the mission's own
suspicion.** Verification is at **read** time (R7, R8): `is_revoked` reads the
row and `attribution()` checks it, and neither knows how the row arrived. A
snapshot-installed row is therefore verified identically to a WAL-tail row **by
construction**. There is no separate arrival-time check to add.

**Taken together: R18 may not need implementing at all.** Both halves hold
already — one by the substrate, one by construction. The mission's third item
("restate R18 if it adds nothing") is therefore the live one, and R18 should be
restated rather than implemented for its own sake.

**5. The advertised cut REGRESSES, and that is a real anomaly.** After
re-installing the older set, the reader holds a row from cut 6 while advertising
cut 4. No row is lost, so R18's shadow half still holds — but a reader that
under-reports its own position is a distinct defect, and it is pinned by a test
rather than left to be found later.

**6. TV-0977-9 cannot fail, and that is the worse problem.** Its body is
`assert!(reason.contains("R13"), ...)` where `reason` is a string literal the
test itself defines. It asserts a property of its own constant. The same file's
TV-0977-10 says outright that "a vector that says _blocked_ when it is met is as
false as one that passes for the wrong reason" — and TV-0977-9 is a vector that
says blocked about a thing that is now met, while being unable to fail either
way.

## What this changes about the mission

The three items below were written against the belief that the route was
missing. Item 1 is **already satisfied by the substrate** and needs no work.
Item 2's extension of R13a to a snapshot-borne `INSERT` is now **unnecessary**,
because the route cannot remove or shadow a held row and cannot be stitched
across cuts. Item 3 is the live question and its answer is leaning towards
"restate R18".

**7. Both halves now hold on the real `revocation_events` DDL, including
`APPEND ONLY`.** The open question was whether the append-only property — which
RFC-0978's R12 enforces by refusing `DELETE`, `TRUNCATE` and `DROP` — also
constrains a **snapshot install**.
`crates/octo-storage-core/tests/revocation_snapshot_on_append_only.rs` settles
it three ways against the DDL copied verbatim from
`migrations/v002__create_revocation_events.sql`:

- **`APPEND ONLY` does not refuse a snapshot install.** The route is **open**,
  so D12 is a real gap and not a closed door. If the property had refused it,
  R18 would have been satisfied for free.
- **An older snapshot install does not remove a revocation row the reader
  holds**, so R18's shadow half holds on this table — the append-only property
  is consistent with the merge behaviour.
- **The unique index still refuses a duplicate after a snapshot install.** That
  matters because `UNIQUE(cap_root_hash)` is the per-capability bound R11a
  relies on, and the snapshot route is the other way a second row for one
  capability could have appeared.

**Where this test lives, and why.** It needs `table_id_for_name`, which is the
pinned engine's and is deliberately **not** re-exported through the substrate's
`pub mod stoolap` block (RFC-0206 §Substrate Re-export Block excludes the inner
`Database` type for the same reason). Reaching the registry instead would have
meant a **Layer A → Layer C** dev-dependency, which inverts the layer model.
`octo-storage-core` already depends on the engine, so the question is asked
there without piercing the newtype.

**AC10 is still not checked, and the reason has narrowed.** The table is the real
DDL but it is created by the test rather than by the registry's migration
runner, and the rows are inserted by SQL rather than through
`StoolapHolderRegistry::revoke`. What remains is the same proof driven through
the registry — which needs `table_id_for_name` reachable from
`octo-ident-storage`, and that is a substrate API decision rather than a
missing test.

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
