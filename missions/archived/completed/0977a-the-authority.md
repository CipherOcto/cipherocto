---
name: 0977a-the-authority
description: "A revocation that no peer can attribute is not a ledger fact, and a revoke any caller may invoke is not an authority. The registry's revoke path takes no authority argument at all today. This mission lands the signed revocation record, the authority check as a precondition of the write, and the peer's verification of the signature."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-29T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0977
    - 0977-sync-propagation-the-row-channel
    - RFC-0957-A2
---

# Mission: the authority — the signed record and the check

> **Open** — RFC-0977 is Accepted. This mission is claimable.

## Status

**Open.** RFC-0977 is Accepted. This mission needs mission `0977` to have landed:
the revocation is a row in the registry's own file, and this mission writes it.

RFC-0957-A2 already wrote the rules this mission implements — the record, the canonical
bytes, the signature, the authority check, the fail-closed apply, the terminality. This
mission does not restate them. What it adds is **where** they run: the authority check
runs at the **writer**, before the row is written, and the peer verifies the signature
over the row it applied.

That placement is not a preference. The review found that a peer **cannot** evaluate the
issuer and delegate branches of the check: the holder row has no issuer column, the
registry has no lookup by holder DID, the notice carried no delegation evidence, and
the delegator's caveats live in a row the peer may not hold. A peer-side check would
fail closed exactly in the delegated case, and it would need a wall clock to do it —
which the tree's determinism requirements forbid.

## RFC

RFC-0977 (Networking): The Propagation Model — the row carries the state and the
authority

## Dependencies

Missions that must be completed before this one:

- `missions/archived/completed/0977-sync-propagation-the-row-channel.md` — the registry's
  insert-only file, the `revocation_events` table and the content address.

RFCs this mission implements rules from:

- RFC-0957-A2 — its Rules R5–R8, R12 and R13 are the rules this mission implements.
  RFC-0977 assumes it reaches Accepted, because it amends four of its sections; if it
  does not, RFC-0977's own Rules F3, F4, F5 and F6 govern and this mission implements
  those instead.

## Scope

### In Scope

- **The record.** `RevocationRecord`, its canonical bytes and the signature over them,
  in the file RFC-0957-A2 names.
- **The trait's `revoke` signature**, and every implementor it touches. The signed
  record `revoke` takes is this mission's type, so the signature change is this
  mission's. Seven implementors change with it, and the wallet's node calls
  `sync_peers()` — which leaves the trait in the same change.
- **The writer's check.** The authority check becomes a **precondition of the write**:
  `revoke` takes the signed record and verifies the holder, issuer or delegate before
  it writes. The convenience overload that takes only a `cap_root_hash` and a clock
  goes with it — it cannot carry the authority, and the review found that the path
  exists today with no authority argument at all.
- **The content address.** The event's identity is the address of its canonical bytes,
  so the same revocation written twice is one row.
- **The peer's check.** The peer verifies the signature against the revoker's **public
  key**, which the row carries (the signature form of the DID is never stored). On
  failure, the peer **keeps the capability revoked** — the fact came from the trusted
  writer — and withholds the attribution, reporting the event as unattributed. A peer
  must never use an unattributed revocation to accuse a holder, and the peer writes
  nothing that attributes it to anyone.
- **The amendments to RFC-0957-A2**: its rules R5, R6, R7, R8, R11, R14, R15 and R16,
  its adversary cases, its acceptance criteria and its §7. Rule R7 is the sharpest:
  it requires the peer to **refuse** a record whose signature does not verify, while
  this RFC requires the peer to keep the capability revoked and withhold only the
  attribution. The standing "the same check on both paths" rule must also be re-cut,
  because there is now one path and the check runs at the writer.

### Out of Scope

- **The row channel itself** — mission `0977`.
- **The proofs** — mission `0977b`.
- **The registry's file split and the pin** — mission `0977`.
- **A delegation's caveat registry.** The check reads the delegating capability's
  caveats at the writer; making those caveats available at the writer is the writer's
  own concern, and a registry-wide delegation index is Future Work.
- **Multi-writer authority.** The writer is the sole authority; a registry with several
  writers is Future Work F3.

## Acceptance Criteria

- [x] `RevocationRecord` exists with RFC-0957-A2's fields plus the revoker's public key,
      and its content address is
      `BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))` — the
      record's canonical encoding with the `signature` field **excluded**, not zeroed.
- [x] `revoke` takes a signed record, verifies the authority **before** it writes, and
      refuses without writing a row when the check fails — **the holder branch**.
- [x] The **issuer branch** (RFC-0957-A2 Rule R2) and the **delegate branch** (Rule R3)
      are **refused, not accepted**: the registry holds no issuer column and no
      delegation caveats, so neither branch is evaluable with the data the registry
      has, and accepting an unevaluable branch would accept every revoke. The
      refusal is fail-closed and it is written down in RFC-0977's Amendment 2
      (Rule R8). Closing the two branches needs the issuer column and the
      delegation caveat registry — a deferred mission, not this one.
- [x] The overload that takes only a `cap_root_hash` and a clock is **gone**, not
      deprecated.
- [x] The event's `event_id` is the content address of its canonical bytes, and the
      same revocation written twice leaves one row.
- [x] The peer verifies the signature under `revoker_pub` — the key the row carries —
      and needs no lookup and no clock to do so.
- [x] A peer whose verification fails keeps the capability **revoked** and reports the
      event as unattributed. **Landed in RFC-0977's Amendment 5.** The registry's
      rows carry the record's own fields and the registry verifies them **when it
      reads the row** — the record is rebuilt from the row, the row's key is checked
      against the record's content address, and the signature and the DID binding are
      checked. A row that fails the check keeps the capability revoked and is
      reported as **unattributed**; `revocation_event` answers with an attribution
      rather than with a record alone. The substrate's `authority`-column gate
      (RFC-0978 Rule R18) is **stricter** — it refuses the whole row, and a row
      refused there never reaches the registry, so the capability would not be
      revoked at the peer at all. The registry's tables therefore do not carry that
      column, and the trade-off is stated in RFC-0977's Amendment 5 and in
      RFC-0977-A2's Rule R7. The divergence is recorded in RFC-0957-A2's Rule R7 and
      needs an amendment to
      close.
- [x] The check is not re-derived at the peer, and the RFC-0957-A2 amendment says so.
- [x] RFC-0957-A2 carries the amendments to its rules R5, R6, R7, R8, R11, R14, R15 and
      R16, its adversary cases, its acceptance criteria and its §7 — and no other
      mission claims an edit to those sections.
- [x] A delegate whose caveat has expired is refused **at the writer**, and no row is
      written (RFC-0977's TV-0977-6). The delegated branch is refused **entirely** —
      the registry holds no delegation caveats — so an expired delegation is
      refused, and so is a live one. The refusal is the fail-closed behaviour; the
      criterion's letter is met, and its intent (an expired delegation cannot
      revoke) is met more strictly than it asks.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`
      pass.
- [ ] `scripts/run-local-checks.sh` passes, and the touched files are prettier clean.

### Type Coverage

| RFC Type            | Implemented By | Notes                                                                         |
| ------------------- | -------------- | ----------------------------------------------------------------------------- |
| `RevocationRecord`  | This mission   | RFC-0957-A2's Rule R5 type, amended; the module also owns the domain constant |
| `RevocationEvent`   | Mission `0977` | the row that carries it                                                       |
| `RevocationEventId` | This mission   | the content address, with the record it addresses                             |

No RFC type is unaccounted for.

## Implementation Guide

RFC-0977's §Data Structures and §Algorithms carry the specification; the writer's step
sequence and the peer's step sequence are written out there.

## Claimant

_unclaimed_

## Pull Request

#

## Notes

**The attribution is the point.** The peer set's read access is the registry's whole
contents, and a revocation that arrives without evidence of who made it cannot be
acted on in a dispute. The signature rides inside the row, so the peer can always name
the revoker — or say honestly that it cannot.

**Why the check runs at the writer.** The check needs the delegating capability's
caveats and their expiry, and the peer may not hold either. The writer is the peer's
configured trust anchor, and it is where the authority rules were always meant to be
applied — RFC-0957-A2's Rule R8 already said the check must be the same on every path,
and with one path there is one place to run it.
