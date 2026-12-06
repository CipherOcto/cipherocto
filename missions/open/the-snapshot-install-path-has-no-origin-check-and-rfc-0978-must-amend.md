---
name: the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend
description: "A snapshot install is a second route to a revocation row, and the install path authenticates nothing. Its only integrity check is an unkeyed CRC32, set_integrity_key does not cover it, a set may name any writer_epoch, and a set from a node of a different mission under a different integrity key installs and its row is held. The WAL path on the same engine seals entries with a keyed MAC verified against the reader's own key, so the primitive exists and the install path does not use it. Closing this is a change to RFC-0978's install contract, not to the engine. Found while scoping RFC-0957-A2's AC10."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0978
    - RFC-0957-A2
---

# Mission `the-snapshot-install-path-has-no-origin-check-and-rfc-0978-must-amend` v1.0

## Status

Open. Created 2026-12-06 from RFC-0957-A2's AC10 scoping, when the snapshot
route's exposure turned out to be demonstrable rather than arguable. **This
mission owns the decisions the sibling mission
`the-snapshot-route-to-a-revocation-row-is-uncovered` records as its items 4 and
5** — what a peer-bound install must refuse, and how a set is authenticated — so
that one gap has one owner; the sibling keeps the evidence. **The
exposure is latent, not live**: no code outside tests installs a snapshot, so no
capability can be denied by this route today. **The actionable finding is the
ordering — the install path must gain an origin check before snapshot catch-up is
wired, not after.**

**Item 4 is done (2026-12-06), and the requirement now exists.** RFC-0978 states
**R31**: a set arriving from a peer MUST be bound to that peer and authenticated
before any row is installed, the trait MUST carry a peer-bound install whose
default refuses, the check MUST be keyed rather than a checksum, and a set naming
an epoch the reader has not established for that peer MUST be refused.
`install_snapshot_from(peer, set)` is on `DatabaseSyncAdapter` with a refusing
default, and **TV-0978-32** executes that refusal against the pinned adapter
while the same set installs through the peer-less form — mutation-checked, so a
default that delegated to `install_snapshot` fails it. **What remains is the
substrate's implementation of the bound form**: the pinned adapter does not
implement it, so a set from a peer is still installable and RFC-0957-A2's AC10
stays unchecked for that one reason. **The ordering rule is now stated in the
requirement itself**, because the catch-up work will read RFC-0978 and not this
mission.

## The gap

`DatabaseSyncAdapter::install_snapshot(set)` takes a `SnapshotSet` and nothing
else. It takes **no key, no peer and no origin**. Its contract — in
`octo-sync/src/adapter.rs` — requires that every table of a set share one cut,
that rows take the reader's own row numbers, and that a row the reader wrote is
not replaced. **It says nothing about where the set came from.**

The WAL path, on the same engine and the same trait, does say so:

- entries are sealed with a **keyed MAC** (`mac_entry` under the integrity key);
- the reader verifies it against **its own** key;
- there is a peer-binding form, `apply_wal_entry_from(peer, entry)`, whose
  default **refuses** with `PeerBindingUnsupported`.

**There is no `install_snapshot_from`.**

> **Superseded 2026-12-06 — `install_snapshot_from(peer, set)` now exists on the
> trait, with a refusing default, and TV-0978-32 executes the refusal against the
> pinned adapter.** This mission's own Status block says so; the sentence above
> was left standing in §The gap and contradicted it. What remains true is
> narrower: **the pinned adapter does not implement the bound form**, so a set
> from a peer is still installable through the peer-less `install_snapshot`.

## What is demonstrated

By `crates/octo-storage-core/tests/snapshot_install_has_no_origin_authentication.rs`
against the real `revocation_events` DDL, `APPEND ONLY` and unique index
included:

1. **The path is not unguarded entirely.** An altered payload is refused, a
   truncated payload is refused, and a set whose claimed cut disagrees with its
   segment's watermark is refused. Those are pinned so they cannot be lost.
2. **The integrity check is an unkeyed CRC32.** The refusal for an altered
   payload names it. A CRC32 detects corruption and not forgery, because anyone
   can compute one.
3. **`set_integrity_key` does not cover the snapshot path.** A set produced under
   a **different** integrity key installs. This is demonstrated rather than
   inferred: an error message names the first check that failed, not the only
   one, so the CRC32 message alone would not have settled it.
4. **A set naming an unestablished `writer_epoch` installs.**
   `SnapshotSet::writer_epoch` is data the caller supplies, not a fact the reader
   establishes.
5. **A set from a node of a different mission, under a different integrity key,
   installs, and its row is held.** So the path is authenticated by neither
   mission, node, nor key.

And the contrast that makes it specific, by
`tv_0978_11b_an_entry_sealed_under_a_foreign_key_is_refused_by_the_mac` in
`crates/octo-storage-core/tests/replicated_apply_compliance.rs`: the same entry
bytes sealed under a foreign key are refused with `CorruptedWalEntry` **before**
the payload is decoded, while the same bytes under the reader's key pass the MAC
and fail only at payload decode. **So the substrate has the primitive, and the
install path does not use it.** This is a gap in the contract, not a limitation
of the engine.

## Why it matters for a revocation row

Under RFC-0957-A2's R13a a revocation row is never updated or deleted, and under
D8 a revocation cannot be revoked. **So a row installed by a party that is not
the writer is a permanent denial of the capability.** Under RFC-0977's Rule F5
and A2's D2 the capability is revoked even when the signature does not verify —
only the attribution is withheld — so the victim is not named as the revoker and
has no way to remove the row. The consequence half is already pinned
independently by `tv_0977_5`.

## What is NOT demonstrated

A **forged** segment — bytes rewritten and CRC32 recomputed — is not shown to
install; that needs the fork's segment framing. The claim is narrower and
sufficient: **the path has no origin authentication, and its only integrity check
is one an adversary can satisfy.** The difference between "not demonstrated" and
"not possible" is the whole of the remaining exposure, and it is stated rather
than assumed either way.

## A doc that described the WAL path as CRC-verified (corrected 2026-12-06)

While checking which apply paths are wired in production, `octo-sync/src/slash.rs`
turned out to state three false things about the WAL route — and to state them
about the **strong** path, which is the dangerous direction to be wrong in.

`crc32_of_entry` and `verify_wal_crc32` are called by **nothing** except their
own unit tests. Their doc said they were "the verification helper that the
`apply_wal_entry` adapter implementations call BEFORE handing the entry bytes to
the engine", that the check is a CRC32, and that a mismatch means "the peer is
slashed per `SyncSlash::from_sync_error`".

**All three are false, and the tree's own code already knew it.**
`session.rs` says the entry's check "is cryptographic, so it says more than a CRC
ever could". And every caller of `from_sync_error` is inside a `#[cfg(test)]`
module — `crates/octo-network/src/dc/slash_bridge.rs` has no production call —
while the session propagates an apply failure with `?` rather than slashing. **So
no code outside tests slashes a peer for a corrupted entry today.**

The docs are corrected. **The helpers are retained, not deleted**: whether an
unused helper should be removed is a maintainer's decision, not a side effect of
correcting its doc. The slashing question is real and open — whether a corrupted
entry should carry an economic consequence belongs to RFC-0978's economics.

**Why this belongs here.** A doc that describes the WAL route as CRC-protected
invites exactly the wrong reading of both routes: it makes the strong path look
like the weak one, and the weak one — the snapshot install, which really is
CRC32-only — look no worse. **The two routes differ in kind, and the tree said
they did not.**

## What this mission must do

1. **Decide what a snapshot install must refuse.** The WAL path's
   `apply_wal_entry_from` refuses by default; the snapshot path needs the same
   shape. This is a question for RFC-0978, not for this crate.
2. **Decide how a snapshot set is authenticated.** The engine already has
   `mac_entry`. Whether a set is sealed per segment, per set, or per cut is a
   design decision with a cost.
3. **Decide whether `writer_epoch` becomes a fact the reader establishes** rather
   than a field the caller supplies, and what the reader does when a set names an
   epoch it never established.
4. **Amend RFC-0978** with whatever 1 to 3 settle, and re-state RFC-0957-A2's
   R18 and AC10 against it. **Done (2026-12-06):** RFC-0978 carries R31,
   TV-0978-32 and a ledger row, and RFC-0957-A2's AC10 states its reason in one
   sentence. **No version is pinned here on purpose** — a version pin in prose
   goes stale the moment the RFC moves, and this mission's Status block already
   records what landed.
5. **Decide the ordering rule.** If snapshot catch-up is wired before this lands,
   the gap becomes live. That ordering constraint should be stated where the
   catch-up work will read it.

## Acceptance

- [x] `install_snapshot` refuses a set it cannot authenticate, and an adapter that
      cannot authenticate says so rather than installing. **The tree limb:**
      `install_snapshot_from` refuses with `PeerBindingUnsupported`, and
      TV-0978-32 asserts both the refusal and that the reader holds nothing.
- [ ] A set from a different mission, a different node, or a different integrity key
      is refused. **Owed to the substrate** — the bound form is not implemented.
- [ ] A set naming an unestablished `writer_epoch` is refused. **Owed to the
      substrate**, for the same reason.
- [x] The positive half still holds: an altered payload, a truncated payload and an
      inflated cut are refused.
- [x] RFC-0978 is amended, and RFC-0957-A2's R18 and AC10 are re-stated against it.

## References

- RFC-0978 — R13 (the snapshot install path), R15 (the keyed integrity check),
  R19 and R24 (the peer that establishes an epoch)
- RFC-0957-A2 — R13a, R18, D8, D12, AC10, and version rows A2.21 and A2.22
- `octo-sync/src/adapter.rs` — `install_snapshot`, and `apply_wal_entry_from` as
  the shape it lacks
- `crates/octo-storage-core/tests/snapshot_install_has_no_origin_authentication.rs`
  — the demonstrated behaviour
- `crates/octo-storage-core/tests/replicated_apply_compliance.rs` —
  `tv_0978_11b`, the keyed-MAC contrast
- The sibling mission
  `the-snapshot-route-to-a-revocation-row-is-uncovered`, which found this
