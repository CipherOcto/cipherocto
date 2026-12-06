---
name: the-snapshot-route-to-a-revocation-row-is-uncovered
description: "RFC-0957-A2's D12 and R18 record that a snapshot install is a second route to the same revocation row. R13a covers DELETE, TRUNCATE and DROP but not a snapshot-borne INSERT. The install path exists and is public, and the substrate already satisfies R18's shadow half on the real revocation_events DDL — but the adapter trait has a peer-binding form of the WAL apply and no snapshot counterpart, so a snapshot set is bound to no peer and its rows skip the apply-time checks a WAL-tail row passes. Created by RFC-0957-A2's Condition 2a."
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

Open, and **its premise is stale in one direction while its central question is
answered in the other** (2026-12-06). The snapshot route **exists** and is
**proven**; the substrate already satisfies R18's **shadow** half, on the real
`revocation_events` DDL. But the **verification** half is **not** satisfied by
construction, as this mission first recorded — the install path has no
peer-binding counterpart to `apply_wal_entry_from`. **So R18 needs implementing
on the verification side**, which is the opposite of the earlier conclusion.

**SUPERSEDED 2026-12-06 — the trait-surface half of that is now closed, and the
remaining exposure is the pinned adapter's.** RFC-0978's **R31** requires a
peer-bound install whose default refuses, and `install_snapshot_from(peer, set)`
is on `DatabaseSyncAdapter` with a refusing default; **TV-0978-32** executes that
refusal against the pinned adapter while the same set installs through the
peer-less form. **The requirement exists and is executed.** What is still missing
is the **substrate's implementation of the bound form**: the pinned adapter does
not override it, so a set from a peer is still installable through
`install_snapshot`. **That is owed to the fork, not to this tree**, and it is why
AC10 stays unchecked for its fork limb.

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

The registry cannot satisfy R18's **verification** half today, and the reason is
not the registry's: **the install path takes no peer.** The tree used to record
this whole route as blocked under `TODO(mission 0977b)` on the grounds that no
public path existed — that is false, and TV-0977-9 no longer says it. The route
is open, and what it lacks is the peer binding the WAL path has.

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

**4. R18's verification half was recorded as adding nothing — that is WRONG,
and the reason is structural.** The reasoning was that verification is at
**read** time (R7, R8), so a snapshot-installed row is verified identically to a
WAL-tail row **by construction**. That conflates read-time verification with
_all_ the checks a WAL-tail row passes. A WAL-tail row also passes **apply-time**
checks: RFC-0978's R15 integrity check and the R19/R24 binding of a writer's
epoch to the peer that established it.

**The adapter trait has a peer-binding form of the WAL apply and no snapshot
counterpart.** `apply_wal_entry_from(peer, entry)` exists, and its default
**refuses** with `PeerBindingUnsupported` — an adapter that cannot bind an epoch
says so rather than applying the entry anyway. **There is no
`install_snapshot_from`.** `install_snapshot(set)` takes **no peer**, so nothing
binds a snapshot set to the peer that supplied it, and the set's `writer_epoch`
field is data the caller supplies rather than a fact the reader establishes.
Every call site in the tree passes a set and nothing else.

> **Superseded 2026-12-06 — `install_snapshot_from(peer, set)` now exists, with a
> refusing default, and TV-0978-32 executes the refusal.** The finding above is
> kept as the record of what was true when it was written. The peer-less
> `install_snapshot(set)` is unchanged and still takes no peer, and the pinned
> adapter still does not implement the bound form — so a set from a peer remains
> installable through the peer-less form, and `writer_epoch` remains a field the
> caller supplies.

**So a snapshot install is a route to a revocation row that skips the
apply-time checks entirely**, which is exactly the exposure D12 names. R18's
verification half is **not** vacuous, and it is **not** satisfied by
construction.

**Taken together: R18's shadow half holds already, and its verification half
does not.** The shadow half is satisfied by the substrate. The verification
half is a real, unmet requirement with a structural cause, so the mission's
third item ("restate R18 if it adds nothing") is answered: **R18 adds something,
and should not be restated away.**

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

> **Fixed 2026-12-06 — TV-0977-9 is no longer that vector.** It now asserts that
> the live reader's refusal is **not** the trait's `SnapshotInstallUnsupported`
> default and that the reason comes from the substrate's own install, so an
> adapter without an install path would fail it. Both halves are properties of
> the substrate's answer rather than of a literal the test defines. **Its
> mutation claim — "delete the override and it does" — is not checkable from this
> tree**, because the override lives in the pinned fork's adapter; what is
> checkable is that the asserted reasons are the engine's, and they are.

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

**AC10 is still not checked, but the reason has changed and it is no longer the
registry-driven proof.** The shadow half is demonstrated on the real DDL, so
"demonstrated on a plain table" is withdrawn. **What blocks the verification
half is the missing `install_snapshot_from`**, which is a trait-surface gap in
`octo-sync` rather than a substrate API decision: closing it means deciding what
a peer-bound snapshot install must refuse, and that is design work in RFC-0978's
territory, not a test to write. The registry-driven proof remains separately
blocked on `table_id_for_name`, and is now the **lesser** of the two.

**8. The install path has NO origin authentication, and this is demonstrated
(2026-12-06).**
`crates/octo-storage-core/tests/snapshot_install_has_no_origin_authentication.rs`
runs against the real `revocation_events` DDL and establishes four things.

- **The path is not unguarded entirely.** An altered payload is refused, a
  truncated payload is refused, and a set whose claimed cut disagrees with its
  segment's watermark is refused. Those are real checks and they are pinned.
- **The integrity check is an unkeyed CRC32.** The refusal names it. A CRC32
  detects corruption and not forgery, because anyone can compute one.
- **`set_integrity_key` does not cover the snapshot path, and that is
  demonstrated rather than inferred.** The foreign node below runs under a
  **different integrity key** from the reader's, and its set still installs. So
  the path is authenticated by neither mission, node, nor key.
- **A set claiming a `writer_epoch` the reader never established installs.**
  `SnapshotSet::writer_epoch` is data the caller supplies, not a fact the reader
  establishes.
- **A snapshot from a node of a different mission installs, and its row is
  held.** The foreign node has a different mission id and a different node id
  and never spoke to the reader.

**Why it is severe for a revocation row specifically.** Under R13a a revocation
row is never updated or deleted, and under D8 a revocation cannot be revoked. So
a row installed by a party that is not the writer is a **permanent** denial of
the capability. Under F5 and D2 the capability is revoked even when the signature
does not verify — only the attribution is withheld — so the victim is not even
named as the revoker, and has no way to remove the row.

**The substrate already has the primitive, and does not apply it here.** The WAL
path on the same engine seals each entry with a **keyed MAC** and the reader
verifies it against its **own** key: the same entry bytes sealed under a foreign
key are refused with `CorruptedWalEntry` **before** the payload is decoded, while
the same bytes under the reader's key pass the MAC and fail only at payload
decode. That is pinned by `tv_0978_11b_an_entry_sealed_under_a_foreign_key_is_refused_by_the_mac`,
which also settles something TV-0978-11's byte-tampering could not: the check is
**keyed**, not merely self-consistent. **So this is a gap in the install path and
not a limitation of the substrate** — the snapshot path takes no key, no peer and
no origin, while the WAL path takes all three.

**The exposure is LATENT, not live — and the ordering is the finding.** Every
`install_snapshot` call site in the tree is a **test**: the proofs in
`octo-storage-core` and `octo-ident-storage`, and the `MockAdapter` in
`octo-sync/src/test_util.rs`, which is gated on
`#[cfg(any(test, feature = "test-util"))]`. **No code outside tests installs a
snapshot**, re-checked 2026-12-06. The standing record that no composition root
wires the row channel is **now false** — `open_replicating_registry` wires it —
so the exposure stays latent for the install path alone. **What is
actionable is the ordering: the install path must gain an origin check before
snapshot catch-up is wired, not after** — wiring it first would make the gap
live, and the gap is one an adversary can satisfy.

**The consequence half is already pinned, so route and consequence are both
established.** `revocation_proofs.rs`'s **TV-0977-5** proves that a revocation row
whose signature does not verify **keeps the capability revoked and withholds only
the attribution**, and that test does not care how the row arrived. **So the two
halves meet: this file shows a party that is not the writer can install a row,
and TV-0977-5 shows such a row revokes the capability and names nobody.** The
exposure is a route to a permanent, unattributable denial — not a route without a
consequence.

**What is NOT demonstrated, and is the remaining exposure.** A _forged_ segment —
bytes rewritten and CRC32 recomputed — is not shown to install; that needs the
fork's segment framing. The claim here is narrower and sufficient: **the path has
no origin authentication, and its only integrity check is one an adversary can
satisfy.** The gap between "not demonstrated" and "not possible" is stated rather
than assumed either way, and closing it is item 5.

## What this mission must do

1. ~~Give the registry a public path that installs a snapshot segment into a
   live reader, or record why it cannot have one.~~ **DONE — the path exists and
   is public**, and TV-0977-9 no longer claims otherwise.
2. ~~Extend R13a's coverage to a snapshot-borne `INSERT`.~~ **Unnecessary**, on
   the evidence: the route cannot remove or shadow a held row, cannot be
   stitched across cuts, and the unique index survives an install.
3. ~~Settle whether R18's verification half adds anything beyond R7 and R8.~~
   **SETTLED — it does**, and the cause is structural: there is no
   `install_snapshot_from` to bind a set to the peer that supplied it.
4. **NEW, and now the live item: decide what a peer-bound snapshot install must
   refuse.** The WAL path's `apply_wal_entry_from` refuses by default with
   `PeerBindingUnsupported`; the snapshot path needs the same shape, and what it
   must refuse is a question for RFC-0978, not for this crate.
   **OWNED BY THE SIBLING MISSION**
   `the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend`, which
   was created from this finding and carries the decision, the RFC-0978 amendment
   and the ordering rule. **This mission keeps the evidence; it does not own the
   decision**, so the work is not done twice.
5. **NEW, and more urgent: decide how a snapshot set is AUTHENTICATED.** Item 4
   binds a set to a peer; this asks how a reader knows the bytes are the
   writer's at all. The WAL path has R15's keyed integrity check. The snapshot
   path has an unkeyed CRC32, which is a checksum and not a MAC.
   **Also owned by the sibling mission**, which is where the authentication
   design, the `writer_epoch` question and the ordering constraint are stated.

## Acceptance

- A revocation row arriving by snapshot passes exactly the checks a WAL-tail row
  passes. **NOT MET, and the reason has moved (2026-12-06).** The requirement now
  exists — R31, with a peer-bound trait method whose default refuses and
  TV-0978-32 executing the refusal — but the **pinned adapter does not implement
  the bound form**, so a set from a peer is still installable through the
  peer-less `install_snapshot` and still skips the apply-time checks. Owed to the
  fork.
- A snapshot can neither remove nor shadow a revocation row the reader already
  holds. **MET** — demonstrated on the real DDL, `APPEND ONLY` included.
- A snapshot set is authenticated as the writer's. **NOT MET** — the check is an
  unkeyed CRC32, and a set from a foreign mission installs. **Owned by the
  sibling mission**, whose acceptance states it as the refusal it must produce.
- D12 is discharged, or re-recorded with the remaining exposure stated.
- AC10 is checked.

## References

- RFC-0957-A2 §3.4 (R13a), §3.5 (R18), §4 (D12), §5 (AC10), §10 Condition 2a
- RFC-0978 — R12 (the append-only refusal) and R13 (the snapshot install path)
- `crates/octo-ident-storage/tests/revocation_proofs.rs` — TV-0977-9, the vector
  that used to record this route as blocked, and no longer does
- The sibling mission
  `the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend` — **the
  owner of this mission's items 4 and 5**, created from the finding recorded in
  §"The install path has NO origin authentication" above
