---
name: 0977a-notice-channel-and-the-peer-set
description: "The row channel carries what happened; it cannot say who did it, because a WAL entry carries no signature. This mission lands the other half: the signed notice of a revocation, the named peer set it travels over, and the stub that claims to be a sync and is not."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - RFC-0957-A2
    - 0977-sync-propagation-the-row-channel
---

# Mission `0977a-notice-channel-and-the-peer-set`

> **Open — blocked on RFC-0977's promotion to Accepted, and on mission `0977`.**

## Status

**Open.** RFC-0977 is a Draft (v0.1, 2026-11-29), and this mission needs mission
`0977` to have landed: the notice applies a tombstone, and the tombstone is `0977`'s.

This mission is the **notice channel**: the signed notice of a revocation, the peer set
it travels over, and the `sync_peers` stub that currently returns `Ok(())` and names a
completed mission as its owner.

RFC-0957-A2 already wrote the rules this mission implements — the record, the canonical
bytes, the signature check, the authority check, the fail-closed apply, the terminality
— and this mission does not restate them. What it adds is the **layering** RFC-0977
states: the fan-out carries notices, not rows; the notice is the attribution channel;
and the row channel is what guarantees completeness.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state, the notice
carries the authority

## Dependencies

Missions that must be completed before this one:

- `missions/open/0977-sync-propagation-the-row-channel.md` — the tombstone the notice
  writes, and the registry's file-backed database the notice is applied to.
- RFC-0957-A2 must reach Accepted: this mission implements its Rules R5–R8, R11, R14–R16.

## Scope

### In Scope

- **The notice type.** `RevocationRecord`, its canonical bytes and its signature
  (RFC-0957-A2's Rules R5–R6), in the crate RFC-0957-A2 names.
- **The notice apply.** The signature check, the authority check, the refusal for a
  capability the peer does not hold, and the tombstone write (RFC-0977's Rules N1–N6).
- **The peer set.** The named, configured `SyncPeerSet` (Rules S1–S3). Membership is a
  grant of read access, so it is configuration and never an advertisement.
- **The fan-out.** `HolderRegistry::sync_peers` stops being a stub: it fans the
  registry's revocations to the peer set, as notices.
- **The stub's deletion.** The stub is deleted in the same change. It is not left
  behind as a second, quieter way to say the same thing.
- **The envelope.** The notice travels as an envelope payload kind, per RFC-0871.

### Out of Scope

- **The row channel** — mission `0977`.
- **The convergence and terminality proofs** — mission `0977b`.
- **The wallet node's call site.** RFC-0957-A2's Rule R16 says a node that serves
  requests against a registry invokes the sync. That call site lands with the proofs,
  because it is the thing the proofs exercise.
- **A new envelope kind.** This mission introduces none: the notice rides the envelope
  RFC-0871 defines. A change to the notice's shape gets a new kind id, and the kind is
  the version.

## Acceptance Criteria

- [ ] `RevocationRecord` exists with RFC-0957-A2's fields, and its canonical bytes are
      the record's encoding with the signature slot zeroed.
- [ ] A peer verifies a notice's signature under the DID the record names **before** it
      applies anything, and a notice whose signature does not verify leaves the
      capability **active**.
- [ ] A notice whose revoker is neither the holder, nor the issuer, nor a delegate with
      a live caveat is refused, and the capability stays **active**.
- [ ] A notice for a capability the peer does not hold is refused: no holder row and no
      tombstone is written.
- [ ] A valid notice for a capability the peer holds writes the tombstone, and the
      capability is refused by `lookup_active` immediately — before the row channel
      delivers the row.
- [ ] The same notice delivered twice leaves one tombstone and changes nothing the
      second time.
- [ ] The notice never carries a bare `HolderRecord`, and the notice path never clears a
      tombstone.
- [ ] `SyncPeerSet` is a named, configured artifact; a peer that cannot authenticate
      against the mission key is not served; an unauthenticated advertisement cannot add
      a peer to the set.
- [ ] `HolderRegistry::sync_peers` fans out notices to the peer set, and the stub is
      deleted — not commented out.
- [ ] The convergence measurement is instrumented: the time from a local revocation to
      the peer's tombstone is measurable, against RFC-0977's ≤ 30s target.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] The eight lint gates pass, and the touched files are prettier clean.

### Type Coverage

| RFC Type              | Implemented By | Notes                                          |
| --------------------- | -------------- | ---------------------------------------------- |
| `RevocationRecord`    | This mission   | RFC-0957-A2's Rule R5 type, unchanged in shape |
| `SyncPeerSet`         | This mission   | the named peer set                             |
| `SyncPeer`            | This mission   | one peer: an identifier and an endpoint        |
| `RevocationTombstone` | Mission `0977` | the tombstone this mission writes              |

No RFC type is unaccounted for.

## Implementation Guide

RFC-0977 §Specification, §Data Structures and §Algorithms carry the specification. The
transport is the envelope RFC-0871 defines and the gossip RFC-0852 describes; the
existing registry-level gossip path (`apply_gossip_record` / `serialize_for_gossip`) is
the seam the notice replaces — it carries records with no signature and no authority,
which is exactly what RFC-0957-A2's Rules R11 and R15 forbid.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**The stub is the point of this mission.** `sync_peers` today returns `Ok(())` under a
comment that names "0959-c / 0862 integration" as its owner — and 0959-c is archived and
completed. RFC-0957-A2's Rule R14 requires that, while the fan-out is unimplemented, the
stub says so in a way that cannot be read as done. The honest reading of that rule is
that this mission either replaces the stub or deletes it, and it must not be left in
place as a second thing that looks like a sync.
