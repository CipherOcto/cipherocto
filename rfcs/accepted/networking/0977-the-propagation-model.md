# RFC-0977 (Networking): The Propagation Model — the row carries the state and the authority

> **Status:** **Accepted (v0.7, amended to v0.17)** (promoted 2026-11-29). This document states how a fact
> crosses a node boundary in the holder registry, and what the receiving node believes
> when it arrives. It specifies the model, not the wiring; the wiring lands with the
> missions named in §Implementation Phases.
> **Author:** @mmacedoeu
> **Maintainer:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review
> Process. Rounds 1 and 2 are complete; their reports are
> `docs/reviews/2026-11-29-rfc-0977-adversarial-review-r1.md` and
> `docs/reviews/2026-11-29-rfc-0977-adversarial-review-r2.md`.

## Authors

- @mmacedoeu

## Maintainers

- @mmacedoeu

## Status

**Accepted (v0.16) — 2026-12-06.**

**v0.15 re-cuts three of Amendment 2's rows, because RFC-0957-A2 reached
Accepted.** The amendment set was written against A2 as it stood before A2's own
eight-round adversarial review, and three rows had fallen behind the text that
review produced. A2's round 1 graded one of them **CRITICAL**: the R8 row
mandated verification "over the record's **canonical bytes**" while R6 signs the
**content address**, so an implementer following this RFC alone would have
rejected every genuine revocation — and the refusal would have looked exactly
like a forgery. The R16 row mandated a rule conditional on R14, which A2's round
2 rejected as a form that would become vacuous the moment a composition root
appeared. The AC4/AC5 row said "refused" where A2's model is "never applied **as
a revocation**". All three now match A2's accepted text. **This is a correction
of rows that had become wrong, not a change of design** — A2's rules govern, and
this set now says so. §Dependencies records that A2 is Accepted and that
Amendment 2 is therefore live rather than void.

**v0.12 records that the substrate meets S1–S8**, which is the condition Rule S9
names, and it names the work that is left: Rule S10's cipherocto-side limb and Rule
F7's staleness gate, carried by mission `0977c`. The proof is in the tree — RFC-0978
is at v1.1.1 with all twenty-eight requirements landed, and mission `0978` — archived
as completed — executes its thirty-one vectors over a text-keyed table and a real
adapter, none blocked.

**v0.13 amends the model for the staleness gate**, on two findings that two
independent reviews converged on. First, the rule could not be met on the path it
names: `lookup_active` had no channel to carry a mark, so a behind peer returned an
unmarked record that no caller could tell from an authoritative one — and an additive
method that no caller calls is not compliance. The answer now carries a **verdict**
(§Data Structures). Second, a gate adds state the model said did not exist, so
§Lifecycle Requirements now says what it adds. The gate's first cut is landed by
mission `0977c`; the comparison it needs is **not**, and §The registry's facts says why.

**Promoted on the maintainer's instruction.** Three rounds of adversarial review ran,
and the reports are in `docs/reviews/`:

| Round | Verdict                                                                |
| ----- | ---------------------------------------------------------------------- |
| 1     | **not promotable** — the two-channel core withdrawn; the RFC rewritten |
| 2     | **not promotable** — the model verified; the amendment sets re-cut     |
| 3     | **not promotable** — 0 CRITICAL, 5 HIGH; the HIGHs fixed in v0.6       |

**v0.7 promotes the RFC** on the maintainer's instruction. **One maintainer approval is
recorded here; the second approval the house process asks for is outstanding and is to
be recorded by the organisation account.** Round 3's verification pass is recorded as
complete in §Multi-Round Review, and its five HIGH findings were fixed before the
promotion rather than carried into it.

**v0.6 closed round 3's findings.** The signed bytes had three inconsistent
definitions, and are now one: the signature covers the record's **content address**,
the content address has a domain constant with a value and a home, and the peer's
check names the key the row carries. The signature-form DID is gone from every place
it survived. The amendment set gained the sweep that replaces "gossip" with the row
channel across RFC-0957-A1, the lifecycle's `Revoked` transition and state row, and
the `HolderRecord` schema bullet in RFC-0957-A2's §7. Rule F2.1 makes the
second-revoke no-op a numbered MUST with an owner and a vector.

**v0.5 corrected the pin.** The build now carries one `stoolap` package: the two dead
rev-pinned declarations are deleted.

**v0.4 closes round 2.** The second review confirmed the model's core — the one
channel, the insert-only registry, the authority at the writer, the substrate
requirements — and found the **amendment sets** incomplete: several amended sections
were named wrongly or not at all, and three amended documents kept standing text that
contradicts the new design. RFC-0957-A2's Rule R7 was the sharpest: it requires the
peer to **refuse** a record whose signature does not verify, while this RFC's Rule F5
requires the peer to keep the capability revoked and withhold only the attribution.
The amendment set is re-cut below, and the content address is made a real address — a
domain separator, a named canonical encoding, and a uniqueness constraint on the
capability.

**v0.3 was a rewrite, not an amendment.** The adversarial review of v0.2 found that the
two-channel model rested on three claims that the tree's code contradicts, and that the
model's own rules contradicted each other. The review's report is
`docs/reviews/2026-11-29-rfc-0977-adversarial-review-r1.md`; the findings that decided
the outcome were:

1. **The row channel is byte-agnostic.** `read_wal_range` takes no table filter and no
   payload interpretation, and a WAL entry carries the row's post-image. A **signed**
   revocation stored as a row's content therefore travels the row channel with its
   signature intact. The second channel bought nothing but delivery before the writer
   commits — and the draft's own performance table showed that upside inverted (row
   convergence ≤ 5 s, notice convergence ≤ 30 s, WAL tail budget 50 ms p50).
2. **The substrate addresses rows by physical row id, not by key.** Two channels
   writing one fact into one table therefore alias: the writer's row id 1 overwrites the
   peer's own row id 1, a _different_ capability's revocation. The model was asking the
   substrate for a guarantee it does not have.
3. **The draft's rules contradicted each other.** The notice was required to apply
   before the row and required to be refused when the row was absent; the row path was
   exempted from the authority check that RFC-0957-A2's Rule R8 applies to _both_ paths,
   while the draft claimed R8 stood.

**What v0.3 keeps.** The tier rules (data sovereignty) survive unchanged in substance
and are restated at the right granularity. The diagnosis of the mutable column survives
— a reader's apply does not re-run the writer's guard — but the fix changes: the
registry becomes **insert-only**, and replay-safety is re-derived from **content
invariance** rather than from "insert-only-ness", which is a property of the writer's
SQL and not of the reader's apply.

**What v0.3 adds.** A §Substrate Requirements section: the substrate's apply semantics
are the binding constraint on this design, the fork does not currently meet them, and
the RFC now says so instead of assuming otherwise.

This RFC makes the amendments stated in §Amendments, and no other document is
amended.

## Summary

A fact that must cross a node boundary in CipherOcto crosses it by **one** channel: the
**row channel** — the WAL tail and the snapshot segments of RFC-0862. The row channel
carries the state, and it carries the **authority** too, because the revocation row
holds the revoker's signature over the row's **content address** (Rule F3).

The registry is therefore **insert-only**. A holder record is written once, at the mint.
A revocation is written once, at the revoke, as a **signed, content-addressed event
row**. Nothing is ever updated, so a replayed post-image is byte-identical to what is
already there and the apply is harmless, and a stale row can never clear a revocation
because a revocation lives in its own row and no row is ever removed.

The completeness measure is the **writer's** LSN watermark. The peer tracks the
writer's LSN, not the adapter's local counter — the distinction matters, because the
fork's apply overwrites the incoming LSN with a fresh local one and therefore cannot
detect a regression.

The design has one dependency it does not control and must not pretend to: the
substrate's apply semantics. RFC-0862 already requires the adapter to be idempotent
and not to advance the LSN on a replay; the fork does neither, applies rows by physical
row id, replaces a version store when a table is created, silently drops rows for a
table it does not have, and has no reader-side snapshot install. **Until the substrate
meets the §Substrate Requirements, the row channel propagates a revocation in a way
that can lose it.** That is stated here, as a requirement and a prerequisite, and the
missions are blocked on it.

And the tree's data-sovereignty vocabulary — which exists in the whitepaper and in no
Rust type — decides the other half: **which database is opened with the sync at all.**
The WAL is table-agnostic, so opening a file with the sync replicates every row of
every table in it. A file may be opened with the sync only if every table in it is
replicable and none of them holds a secret. The registry must therefore live in its own
credential-free file, and the allowlist is a list of tables permitted in a synced file
— checkable today, without the classification type the tree does not have.

## Dependencies

**Requires:**

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel: the WAL tail,
  the snapshot segments, the LSN order, and the `DatabaseSyncAdapter` trait.
- RFC-0957-A1 (Economics): Holder Registry and Catalog Storage — the registry, the
  `HolderRecord`, the revoke mechanism and `lookup_active` this model propagates.
- RFC-0957-A2 (Economics): Revocation Authority and Revocation Convergence — the
  authority rules and the record this model propagates. **It is Accepted**, so
  the amendment set below is live: it amends **twelve rows across six sections**
  of it. The rows were written against A2 as it stood before A2's own adversarial
  review, and three of them were **re-cut in v0.15** to match the text A2's review
  produced — see the Amendment 2 note.

**Optional:**

- RFC-0872 (Networking): Node Identity and Keys — the key a revocation is signed with.
- RFC-0873 (Networking): DID String Forms — the rule that keeps the signature form out
  of a stored record, and the canonical DID the revocation row stores.

**External dependency, outside this repository.** The substrate's apply semantics must
meet §Substrate Requirements. The Stoolap fork is a dependency with its own RFC and
mission process; the work belongs there, and this RFC states the requirement it must
meet. CipherOcto does not specify the fork's storage semantics, and this RFC does not
try to.

**That requirement is now written down.** RFC-0978, _The Replicated Apply Contract_,
states it as twenty-eight requirements (R1–R28) against the fork's own apply path, with
that path's defects written down with their evidence. RFC-0978 was promoted to
**Accepted** on 2026-12-03, after sixteen rounds of adversarial review against the
landed substrate; the requirements are stable, and the substrate's compliance with the
five it does not yet meet is tracked in RFC-0978's landing ledger. The correspondence is not one to one,
and RFC-0978 says where it is not: this RFC's Rules S1–S10 are the cipherocto-side
statement of the guarantees, and RFC-0978's Appendix A maps each S-number onto the
R-numbers that carry it, recording the five S-numbers that do not map cleanly.

The document lives **here**, not in the fork. The fork's own convention puts a draft
RFC at `0001`, and its `rfcs/` directory has no such document; this programme keeps the
Stoolap-side documents in this repository, and the fork receives code. So the fork-side
filing is **not yet made**: the requirement is stated, and the fork's own RFC process
has yet to adopt it. That is what Rule S9 exists to hold — see §Amendment 1, which
carries S9's blocking semantics into RFC-0978 rather than dropping them.

> **A note on the number 0862.** Four documents carry it: the data-sync protocol named
> above, the writer-election bootstrap, the draft spend-ledger document, and a
> writer-election draft. A bare reference to "RFC-0862" is therefore ambiguous, and
> RFC-0957-A2's own dependency list resolves it to the **writer-election** document —
> the wrong one, since the data-sync document is the one that has the peer set and the
> sync. This document names the title wherever the number alone would be ambiguous, and
> records the collision as Future Work F1.

## Design Goals

| Goal | Target                                                                                | Metric                                                                                                                                   |
| ---- | ------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | A revocation on node A reaches node B                                                 | convergence across N peers in ≤ 30 s (RFC-0957-A1's G4 metric)                                                                           |
| G2   | Every revocation a peer applies is attributable, unless its signature does not verify | the peer names the revoker and can verify the signature; when it cannot, it withholds the attribution and keeps the revocation (Rule F5) |
| G3   | A revocation is never cleared                                                         | no row, replayed or stale, removes a revocation                                                                                          |
| G4   | The revocation travels one way                                                        | one path, one completeness measure, one health check                                                                                     |
| G5   | The apply path stays fail-closed                                                      | a stale, forged or duplicate revocation is refused or is inert                                                                           |
| G6   | The build carries exactly one `stoolap` package                                       | one `stoolap` in `Cargo.lock`                                                                                                            |
| G7   | The registry's rows are written once                                                  | no row is ever updated                                                                                                                   |
| G8   | A synced file holds no secret                                                         | no replicated row carries secret material                                                                                                |
| G9   | Every database file's tier is stated                                                  | no file is replicated or local without saying which it is                                                                                |
| G10  | The design does not assume what the substrate does not do                             | every requirement it relies on is stated as a requirement                                                                                |

## Motivation

### 1. The question is asked from outside

The wallet tree's spec — _"a revocation must reach the peers"_ — asks what node B sees
when node A revokes a capability. The substrate's answer, in draft form, is a fan-out of
signed records. The wallet's own survey of the substrate answers the same question at a
different seam: the WAL carries the row natively, and the record-level surfaces should
be retired.

The review confirmed the survey's instinct and corrected the substrate's draft: the WAL
carries the row, **and it can carry the signature too**, because the row's post-image is
opaque bytes. One channel is enough.

### 2. What is compiled today, and what is not

The row channel is **compiled**: `octo-sync` is a workspace member, the
`DatabaseSyncAdapter` trait is there, the session manager, the segment indexer and the
WAL-tail streamer are there, and the session manager is generic over
`Arc<dyn DatabaseSyncAdapter>`. The **only** implementation of that trait **in the
workspace** is `MockAdapter`, in `octo-sync/src/test_util.rs`.

The binding is missing for four separate reasons, and each is a different kind of work:

1. **No manifest in the tree enables the fork's `sync` feature.** The only
   `sync`-enabled build anywhere is `sync-e2e-tests/stoolap-node`, which depends on an
   **absolute path** to a local clone of the fork — a path package, not the fork's git
   package — and sits outside the workspace by its own `[workspace]` table.
2. **The build carried two `stoolap` packages**, the same commit under two GitHub URLs,
   and Cargo treats two source URLs as two packages. The duplicate declarations were the
   rev-pinned ones in `crates/octo-runtime` and `crates/octo-runtime-revocation-store`,
   which used no raw `stoolap::` type in source; the storage substrate and everything
   built on it used the branch-pinned copy. **The duplicate declarations are deleted**
   (2026-11-29): the build now resolves to one `stoolap` package. The fix was to delete
   the dead declarations, not to choose a URL.
3. **The registry has no sync-enabled, file-backed open.** `StoolapHolderRegistry` has
   `open_in_memory` and `from_database`; a file-backed database is constructible, but
   `octo_storage_core::Database` has **no** sync-aware open, and its conversions are
   deliberately one-way — no consumer can build a `Database` from a raw
   `stoolap::Database`. Closing that gap is a change to the storage substrate.
4. **The registry's storage is not the substrate's storage.** The registry's tables live
   in a migration catalog shared with credential-bearing and personal-data tables. See
   §Data Sovereignty: this is the finding that decides which file may be opened with the
   sync at all.

### 3. Why the registry must be insert-only

`revoke` today updates a mutable column under a `WHERE … IS NULL` guard. That guard is
in the **writer's** statement; a **reader's** apply path applies whole rows and does not
re-run it. A row that arrives late, carrying "not revoked", would therefore clear a
revocation that had already been applied.

There are two ways out, and the review chose the second:

- **A tombstone table** — a revocation in its own insert-only row. This was v0.2's
  design, and it has a defect the review found in the substrate: the apply addresses
  rows by **physical row id**, so a peer-local tombstone and a writer-authored tombstone
  in the same table alias, and one capability's revocation overwrites another's.
- **An insert-only registry** — no row is ever updated, so every replayed post-image is
  byte-identical to what is already there, and a revocation lives in a row that no other
  row can touch. This needs no substrate change to be safe against replay; it needs the
  substrate to be key-addressed only to avoid _duplicate_ rows for the same fact, which
  the content-addressed primary key already prevents.

The insert-only registry is also cheaper: it removes the mutable column, so a stale
holder row cannot carry "not revoked" at all.

## Roles and Authorities

| Role              | Identifier                                  | Authority Scope                             | Lifecycle                                          | Source/Ref                              |
| ----------------- | ------------------------------------------- | ------------------------------------------- | -------------------------------------------------- | --------------------------------------- |
| Registry writer   | the node holding the registry's writer role | write (registry rows)                       | stateless per node; designated by configuration    | RFC-0862 §Roles and Authorities         |
| Registry peer     | a member of the registry's peer set         | read (registry rows)                        | stateless per node; membership is configured       | RFC-0977 Rule M1                        |
| Revoker           | the holder, the issuer, or a delegate       | revoke (one capability)                     | stateless                                          | RFC-0957-A2 §Specification, Rules R1–R3 |
| Revocation signer | the revoker's key                           | sign the revocation event's content address | stateless; the signature's lifetime is the event's | RFC-0977 §Specification, Rule F3        |

### Role/Authority Coverage Table

| Role              | Identifier                 | Authority Scope | Lifecycle                                                                | Source/Ref                      |
| ----------------- | -------------------------- | --------------- | ------------------------------------------------------------------------ | ------------------------------- |
| Registry writer   | `SyncNodeId` (RFC-0862)    | write           | stateless per node; designated by configuration                          | RFC-0862 §Roles and Authorities |
| Registry peer     | `SyncPeerId` (RFC-0862)    | read            | stateless per node; membership is configured                             | RFC-0977 Rule M1                |
| Revoker           | `WireDid` (canonical form) | revoke one      | stateless; a delegation expires with its caveat                          | RFC-0957-A2 Rules R1–R3, R9     |
| Revocation signer | the revoker's key          | sign one event  | stateless; the signature is checked by every peer that applies the event | RFC-0977 Rule F3                |

**The writer is trusted by configuration, not by election.** RFC-0862's trust model says
so, and this RFC does not change it. A peer's view of the writer is the mission key
(RFC-0862 §Algorithms, the identity and trust subsection): a peer that cannot
authenticate the writer is not served.

**Out of scope.** The wallet node's own call site is RFC-0957-A2's Rule R16; this RFC
names it and does not restate it. Peer **discovery** is out of scope: RFC-0862's peer
set is configured, and this RFC keeps it configured.

**Rule M1 (membership is configured, never advertised).** The registry's peer set is
**configured**: the writer serves the peers the operator names. Membership is a grant of
read access to the registry, so it is never established by an advertisement, and an
unauthenticated advertisement MUST NOT be able to add a peer to the set. A peer that
cannot authenticate against the mission key is not served (RFC-0862's auth failure).
The peer set is the sync session's configured peers: this RFC adds **no** second
peer-set artifact, and no second health check.

## Specification

### System Architecture

```mermaid
graph LR
    subgraph Writer["The writer node"]
        R["Holder registry<br/>(Stoolap, file-backed,<br/>insert-only)"]
        W["WAL"]
        S["Revoke handler"]
        R --> W
        S --> R
    end

    subgraph Peer["A peer node"]
        R2["Holder registry<br/>(Stoolap, file-backed,<br/>insert-only)"]
        V["Signature check"]
        W2["WAL apply"]
        R2 --> V
        W2 --> R2
    end

    W -- "the row channel:<br/>WAL entries, snapshot segments" --> W2
```

One channel, one direction of authority, one completeness measure. The peer verifies
the signature **on the row it applied** — attribution travels inside the row.

### The one channel

**Rule P1 (one channel).** A fact that crosses a node boundary crosses it by the **row
channel** — RFC-0862's WAL tail and snapshot segments — or not at all. A second
propagation mechanism for the same fact is not introduced.

**Rule P2 (the row carries the state).** The row channel carries the committed row: the
holder record at the mint, the revocation event at the revoke. A peer's registry state
after applying the writer's entries through the writer's LSN `W` is the writer's
registry state at `W`.

**Rule P3 (the row carries the authority).** A revocation event row carries the
revoker's signature over its own **content address** (Rule F3) — not over the
canonical bytes, which are the address's input and not the signed message. A WAL entry carries no signature, so
**without** the signature inside the row a peer could not name the revoker or check the
attribution. Writing the signature into the row is what lets one channel serve both
purposes.

**Rule P4 (the completeness measure is the writer's LSN).** A peer's completeness is
measured by the **writer's** LSN, carried in the protocol and tracked by the peer. The
adapter's local LSN counter is a different number space and is not a completeness
measure: the fork's relay path overwrites the incoming LSN with a fresh local one.
**Rule P5 (a revocation is never cleared).** A revocation event row is never removed and
never modified, and no other row can affect it, because no row is ever updated and no
row is ever deleted. This is the tree's terminality rule, and it is a property of the
**schema**, not of any single write path.

**Rule P6 (the revocation travels once).** A revocation is one fact, carried by one
row, applied idempotently. The same fact is never carried by two mechanisms, so no
ordering between mechanisms has to be reasoned about, and there is no second health
check to watch.

### The registry's facts

**Rule F1 (the registry is insert-only).** A holder record is written once, at the
mint. A revocation event is written once, at the revoke. **No row in the registry is
ever updated.** The holder row's `revoked_at_millis_unix` column is retired — deleted
in the same change that introduces the revocation events table.

**Rule F2 (a revocation is a signed, content-addressed event).** A revocation is a row
in the registry's `revocation_events` table. Its primary key is the **content address**
of the record:

`event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN || canonical_ser(record_unsigned))`

where `record_unsigned` is the record's canonical encoding with the signature
**excluded**, and `canonical_ser` is the tree's canonical scheme. The domain separator
and the named encoding are stated because a content address without them is not an
address: two fact types must not share a hash space, and the same convention is
RFC-0968's for its reputation events.

The table MUST carry `UNIQUE (cap_root_hash)`. A capability therefore has **one**
revocation event even if it is revoked twice: the writer preserves the first
revocation's timestamp, the second write is byte-identical, and the duplicate insert is
a no-op. Without the uniqueness constraint, the second revoke — a millisecond later,
with a different timestamp — would be a different address, and a second row.

**Rule F2.1 (a second revoke of the same capability is a no-op).** A second revoke of
the same capability MUST reuse the first event row's `revoked_at_millis_unix` and its
signature, so the second write is byte-identical to the first; the insert MUST be
conflict-tolerant (`INSERT … ON CONFLICT DO NOTHING`). Without this rule the second
revoke would carry a different wall clock, hash to a different address, and collide
with the uniqueness constraint as a **violation** rather than a no-op.

The content address is what makes the write idempotent and the replay harmless: the
same revocation written twice has the same key, and a duplicate insert is a no-op.

**Rule F3 (the signature is over the content address).** The signature covers the
record's **content address**:

`event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))`

where `record_unsigned` is the record's canonical encoding with the `signature` field
**excluded** — not zeroed — and `canonical_ser` is the tree's canonical scheme, whose
unsigned form is length-prefixed binary fields in the fixed order `cap_root_hash`,
`revoked_by_did`, `revoker_pub`, `revoked_at_millis_unix`. The domain constant is
declared in the record's own module:

```rust
// crates/octo-cap-macaroon/src/revocation.rs — new.
/// The domain separator for a revocation event's content address.
/// A content address without one is not an address: two fact types would
/// share a hash space.
pub const BLAKE3_REVOCATION_EVENT_DOMAIN: &[u8] = b"cipherocto/revocation/event/v1";
```

This is RFC-0968's convention for its reputation events, and it is a **deliberate
divergence** from the tree's `SignedPayload::canonical_bytes`, which zeroes its HMAC
slot instead of excluding it: a content address must not depend on a field's value,
and a zeroed signature slot is a value.

A peer verifies the signature under `revoker_pub` — the key the row carries — and needs
no lookup and no clock to do so.

**Rule F4 (the writer is the authority; the peer checks the signature).** The authority
check of RFC-0957-A2's Rules R1–R3 runs **at the writer**, before the writer writes the
row. The peer does not re-derive the revoker's authority: it authenticates the writer
(mission key) and verifies the signature over the row. The reason is practical as well
as architectural: the delegation's caveats live in the delegator's row, which the peer
may not hold, and the peer has no lookup by holder DID — so a peer-side authority check
would fail closed exactly in the delegated case, and would need a wall clock to do it.

**Rule F5 (the peer's attribution check is fail-safe).** If a revocation event's
signature does not verify, the peer **still treats the capability as revoked** — the
fact came from the trusted writer, and a capability that may or may not be revoked is
the dangerous state. What the peer withholds is the **attribution**: it does not report
the revoker, and it reports the event as unattributed. A peer must never use an
unattributed revocation to accuse a holder.

**Where the check happens.** The peer verifies the row **when it reads the row**: the
record is rebuilt from the row's own fields, the row's key is checked against the
record's content address, and the record's signature and its DID binding are checked.
The registry's `revocation_event` therefore answers with an **attribution** rather than
with a record: either the record, or the fact that the row could not be attributed and
why. The revocation itself is unaffected — the row exists, so the capability is revoked
(Rule F6), and `is_revoked` says so without verifying anything.

The peer writes **nothing** that attributes the revocation to anyone, and the audit
chain's representation of an unattributed revocation is **out of scope**: the audit
event has no revoker field, and adding one is a change to RFC-0012 that this RFC does
not make (Future Work F10).

**Rule F6 (the read predicate).** A capability is revoked **iff** a revocation event row
exists for it. `lookup_active` answers from the holder record and that predicate
together. There is no field on the holder row to clear, and no second place where the
revocation can live.

**Rule F7 (the peer knows when it is stale).** A peer whose tracked writer-LSN is behind
the writer's advertised watermark **MUST NOT** answer `lookup_active` as authoritative.
It either refuses or marks the answer stale. A peer restored from a snapshot older than
the revocation would otherwise serve a revoked capability as active.

> **The verdict travels on the answer (v0.13).** Rule F7 names `lookup_active`, and
> the signature that answered it had no channel for a mark: a behind peer returned an
> unmarked record, indistinguishable from an authoritative one. The answer now carries
> the verdict (§Data Structures). That is a clean break under BLUEPRINT §Compatibility,
> and it is tree-only, because the pinned fork does not implement `HolderRegistry` — so
> there is no pin bump. A caller that needs authority acts only on an authoritative
> answer, and the wallet's verify path reads through `LookupAnswer::authoritative_record`
> and treats anything else as not active.
>
> **The comparison is not yet possible, and the first cut says so.** One thing is
> unmet, and it is outside the gate: the advertisement is **not in the writer's
> number space**. The summary's `lsn_watermark` is filled from this node's own
> file-LSN counter, a relay's chunk `to_lsn` is that relay's own cut, and a node
> holding nothing of an epoch answers `to_lsn = from_lsn` — the requester's own number —
> with `is_last: true`. Comparing against those can make a behind node look **level**,
> which is worse than not comparing.
>
> **Contiguity is now observable.** `held_writer_state` answers
> `is_contiguous && opening_is_attested`, and nothing in the tree ever calls
> `note_writer_start`, so a caught-up contiguous reader reports `holds_state == false`
> forever — but that flag is no longer the only thing there is to read. The adapter
> trait carries `held_writer_is_contiguous`, which asks contiguity **alone**, so a
> torn hold can be told from an ordinary one without degrading every node.
>
> So a replicating node answers `Unknown`, which is never authoritative, and a node
> that replicates nothing answers `NeverSeen`. **The registry never refuses**: no
> forge-proof refusal trigger exists in the tree, and a trigger that fires on
> ordinary readers is worse than none.
>
> **A caller that requires authority denies, and that is why the source is not wired
> yet.** The wallet's verify path reads through `authoritative_record` and treats any
> non-authoritative verdict as not active. Since a replicating node answers `Unknown`
> for an **unbroken** hold — there is no admissible advertisement to compare against —
> wiring the freshness source into a replicating registry today would deny **every**
> capability verification on that node: an authorization outage, not a degradation.
> The first cut therefore lands the **mechanism and the seam**, and the gate keeps
> failing **open**: a registry built without a freshness source answers `Authoritative`,
> exactly as it did before. The rule is met when the number space is fixed, at which
> point a level node can be told from a behind one and only the behind ones are denied.

### Substrate Requirements

The substrate's apply semantics are the binding constraint on this design. RFC-0862
already requires part of what follows — the adapter "MUST be idempotent: replaying the
same entry twice is a no-op" and "MUST NOT advance the LSN counter on replay"
(RFC-0862's `DatabaseSyncAdapter` trait section) — and the fork does not meet it. The
requirements below are therefore stated as **requirements on the substrate**, not as
descriptions of it, and the fork's compliance is a **prerequisite** for the missions.

**Rule S1 (the apply is addressed by key).** The apply MUST install a row at the row's
**primary key**, not at a physical row id. Two facts with different keys MUST NOT be
able to occupy one another, and the same key MUST NOT be able to hold two rows.

**Rule S2 (the apply is LSN-guarded).** An entry whose LSN is at or below the applied
watermark MUST be refused, and a regression MUST be reported rather than applied. The
watermark is the **writer's** LSN.

**Rule S3 (the apply is idempotent by content).** Applying the same entry twice MUST
leave the state unchanged, and MUST NOT advance the watermark. This is RFC-0862's
existing clause, restated because the fork violates it.

**Rule S4 (the apply checks the key).** A row whose key already holds different content
MUST be refused or resolved by the registry's own rule. The apply path MUST NOT write
two rows under one key, and MUST NOT blind-write the indexes.

**Rule S5 (the DDL is non-destructive).** Creating a table on a peer that already has it
MUST NOT replace the peer's existing state in that table. A schema mismatch MUST be
reported.

**Rule S6 (a missing table is an error).** An entry for a table the peer does not have
MUST abort the apply with a clear error — RFC-0862's `E_SYNC_SCHEMA_DRIFT` — and MUST
NOT advance the watermark. Silently dropping the row and reporting progress is
fail-open: the peer loses every revocation in that table and believes it is caught up.

**Rule S7 (a snapshot install exists, with a common cut).** A peer MUST be able to
install a snapshot segment into its database, and the snapshot MUST cover every
replicated table at **one** LSN — a single cut — so that a fact committed between two
tables' snapshots cannot be missed. The watermark advertised with a snapshot MUST be
the snapshot's cut, not the writer's current LSN.

**Rule S8 (destructive operations on replicated tables are refused).** A `DELETE`, a
`TRUNCATE` and a `DROP` on a replicated table MUST be refused by the apply, or MUST
require an explicit administrative path that is not part of the row channel. The row
channel propagates the writer's writes; the registry's tables are append-only, and the
apply is the last place that can say so.

**Rule S9 (the substrate requirements are blocking).** The missions in
§Implementation Phases do not start until the substrate meets S1–S8. Until then the row
channel propagates a revocation in a way that can lose it, and the RFC says so rather
than assuming otherwise.

The requirement is written down as RFC-0978 in this repository, which keeps the
Stoolap-side documents here; S1–S10 and R1–R28 are the same guarantees stated from
each side, and RFC-0978's Appendix A maps them onto each other.

> **The condition S9 names is met (v0.12).** The substrate meets S1–S8: RFC-0978 is
> at v1.1.1 with every one of its twenty-eight requirements landed, and mission
> `0978` — archived as completed — executes its thirty-one vectors over a text-keyed
> table and a real adapter, none blocked. The **fork's own** RFC process has still not
> adopted the requirement as a fork-side document, and this programme cannot make that
> filing: the Stoolap-side documents live here, and the fork receives code. So the
> condition this repository owns is met, and the formality that remains is stated
> rather than assumed away. The work that S9 was holding is carried by mission
> `0977c`.

**Rule S10 (the peer tracks the writer's LSN).** The peer MUST track the **writer's**
LSN per peer, taken from the protocol's own fields — the WAL tail chunk's `to_lsn` and
the summary's `lsn_watermark` — and MUST persist it across restarts. The adapter's
local LSN counter is not it.

> **The two numbers this rule names are told apart (v0.12).** Rule F7 compares the
> peer's **tracked** writer-LSN against the writer's **advertised** watermark, and the
> sentence above reads as if it named one number. It names two: the peer tracks where
> **it** is in the writer's number space, and the writer **advertises** where it is,
> through the protocol's own fields. Both are in the writer's number space — the
> reader's hold of the writer's keys and the writer's own watermark — and that is what
> makes them comparable. The **advertised** one comes from the chunk's `to_lsn` and the
> summary's `lsn_watermark`; the **tracked** one is the reader's own hold of the
> writer, which RFC-0978's R14 and R17 landed and persist. The adapter's local LSN
> counter is neither: it counts this node's own writes.

> **This requirement is cipherocto-side, not fork-side, and its cipherocto-side limb
> is still unmet (corrected in v0.12).** The note this replaces said the reader's apply
> path deduplicates by a byte hash in an in-memory cache and never reads the chunk's
> LSN range, and that the session's LSN tracker exists but is never advanced. Both were
> true when it was written; neither is true now. The reader's apply path tracks the
> **writer's** keys and persists them across restarts (RFC-0978's R14 and R17), and
> the session's tracker advances on the LSN ack. What is still unmet is the other half
> of the comparison Rule F7 makes: the peer does not **hold** the writer's advertised
> watermark. The summary response carries it and the chunk carries `to_lsn`, and both
> are decoded for the anti-entropy comparison — the watermark is logged, not kept — so
> there is nothing to compare the reader's hold against, and a peer cannot say whether
> it is behind. Mission `0977c` carries that half and the gate.

### Data Structures

The registry's revocation row **is** RFC-0957-A2's `RevocationRecord`, stored with the
content address as its primary key. There is **one** record type for one fact.

```rust
// crates/octo-cap-macaroon/src/revocation.rs — new.
// The content address of a revocation record's unsigned canonical bytes.
// It lives with the record it addresses, and with the domain constant
// the address is taken over — one module, one fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevocationEventId([u8; 32]);
```

The record itself, as amended by this RFC, carries the revoker's **canonical** DID and
the revoker's **public key**. The signature-form DID is not stored: RFC-0873's Rule F2
forbids the signature form in a stored record, and a stored key is what the peer needs
to verify the signature anyway.

The two tables of the registry, in the registry's own file:

| Table               | Primary key                      | Written       | Updated | Deleted |
| ------------------- | -------------------------------- | ------------- | ------- | ------- |
| `holder_registry`   | `cap_root_hash`                  | at the mint   | never   | never   |
| `revocation_events` | `event_id` (the content address) | at the revoke | never   | never   |

The `revocation_events` table:

| Column                   | Type       | Notes                                                                     |
| ------------------------ | ---------- | ------------------------------------------------------------------------- |
| `event_id`               | `BLOB(32)` | PRIMARY KEY — the content address (Rule F2)                               |
| `cap_root_hash`          | `BLOB(32)` | NOT NULL, **UNIQUE** — one revocation event per capability                |
| `revoked_by_did`         | `TEXT`     | the revoker's **canonical** DID                                           |
| `revoker_pub`            | `BLOB(32)` | the revoker's public key — the signature is verified against it           |
| `revoked_at_millis_unix` | `INTEGER`  | NOT NULL — the revoker's clock; informational (§Determinism Requirements) |
| `signature`              | `BLOB(64)` | the revoker's signature over the content address (Rule F3)                |

The `holder_registry` table loses its `revoked_at_millis_unix` column — a **clean
break**, under BLUEPRINT §Compatibility: the old shape is deleted in the same change,
with no window and no dual-write period, because there is no deployment to be
compatible with.

**Both tables are `APPEND ONLY`.** The substrate enforces that in the apply path: an
append-only table refuses a replicated `DELETE`, a `TRUNCATE` and a `DROP` (Rule S8,
RFC-0978's Rule R12). The registry's rows are written once and never leave (Rule L1),
and a channel that can delete a row can delete a revocation. The kind is a property of
the **schema**, so the refusal does not depend on the peer asking nicely: it holds for
the writer's rows and the reader's rows alike.

**There is no new envelope payload kind.** The revocation travels as a WAL row, not as
an envelope payload, so RFC-0871's payload-kind allocation does not apply to it. That is
a consequence of the one-channel model, and it is why the review's finding about a
missing `PayloadKindId` is resolved by removal rather than by an allocation.

#### The answer's verdict (v0.13)

`lookup_active` answers with a record **and** a statement about how much of the
writer's log this node has applied. The two travel together, because an answer without
the second half is a claim this node cannot support: a node that has fallen behind can
hold a capability the writer has since revoked.

```rust
// crates/octo-protocol/src/staleness.rs
pub enum Staleness {
    Authoritative,
    Stale,
    Torn,
    Unknown,
    NeverSeen,
}

// crates/octo-cap-macaroon/src/holder_registry.rs
pub struct LookupAnswer {
    pub record: Option<HolderRecord>,
    pub staleness: Staleness,
}
```

| Verdict         | Means                                                                         | A caller that needs authority |
| --------------- | ----------------------------------------------------------------------------- | ----------------------------- |
| `Authoritative` | this node can speak for the writer at the position it holds                   | may act                       |
| `Stale`         | this node is behind: it holds less than the writer published                  | must ask someone else         |
| `Torn`          | this node's hold is not a state — a cut below a hole plus a fragment above it | must ask someone else         |
| `Unknown`       | this node cannot tell: it has seen the writer advertise and cannot compare    | must ask someone else         |
| `NeverSeen`     | this node replicates no writer it could be behind                             | may act                       |

`Unknown` and `NeverSeen` are **distinct** because they require opposite behaviour: a
node that has never seen a writer's advertisement is not behind anything, and a node
that saw one and lost the means to compare is exactly the case Rule F7 exists for.
Collapsing them promotes a behind node back to authoritative.

The verdict type lives in `octo-protocol` because the verdict is a statement about
**replication** while the registry is an identity crate. Both `octo-cap-macaroon` and
`octo-sync` depend on that crate, so neither has to depend on the other, and a Layer-B
identity crate does not grow a sync-protocol vocabulary of its own.

A registry consults a `FreshnessSource` for the verdict. A registry with no source
answers `Authoritative`: it replicates nothing, so there is no writer it could be
behind. The source is consulted **per answer** and is a pure function of what the node
holds — there is no state machine and no transition to get stuck in.

### Algorithms

**The writer's revoke** (on the writer node):

```text
1. Check the authority (RFC-0957-A2's Rules R1-R3): holder, issuer, or a delegate
   with a live caveat. A failure refuses the revoke. The check happens HERE, at
   the writer, and it is a precondition of the write.
2. Build the record's unsigned canonical bytes — the canonical encoding with the
   `signature` field excluded (Rule F3) — and compute the content address over them:
   event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN || canonical_ser(unsigned)).
3. Sign the content address with the revoker's key. The signature covers the
   `event_id` (Rule F3).
4. Assemble the row: the content address, the capability hash, the revoker's canonical
   DID, the revoker's public key, the timestamp, and the signature.
5. Insert the row into revocation_events with a conflict-tolerant insert. A duplicate
   key is a no-op, and so is a second revocation of the same capability: the writer
   MUST reuse the first event row's timestamp and signature (Rule F2.1), so the second
   row is byte-identical to the first and the UNIQUE constraint on cap_root_hash
   holds.
```

**The peer's apply** (on applying a WAL entry):

```text
1. Apply the row through the adapter (the substrate's contract). The apply is
   idempotent by content and does not advance the watermark on a replay
   (Rules S2, S3).
2. If the row is a revocation event, the peer verifies it **when it reads the
   row**: the record is rebuilt from the row, the row's key is checked against
   the record's content address, and the record's signature and its DID binding
   are checked. A failure does NOT un-revoke the capability (Rule F5): the
   revocation stands, and the peer withholds the attribution and reports the
   event as unattributed.
3. If the row is a holder record, write it as it comes. It carries no revocation
   state, so it cannot clear one (Rules F1, P5).
```

**The read predicate** (on the peer):

```text
revoked(cap_root_hash) = exists a row in revocation_events
                          where cap_root_hash = ?
```

### Lifecycle Requirements

The actors are stateless per node. The stateful actor is the **peer's sync session**,
and its state machine is RFC-0862's (`SyncLifecycle`, seven states). This RFC adds no
state and no transition to it.

**The gate's state (v0.13).** The paragraph above says this RFC adds no state and no
transition to the session's state machine, and that remains true of the session. The
staleness gate adds one thing the model did not have: a **per-epoch advertisement
record**, holding the advertised value, the peer that delivered it, and a retired-epoch
floor. It is not session state and it is not a transition — it is what a node remembers
about what it was told, and it is written down so that a restart cannot promote a node
that was behind. A single retired-epoch floor bounds it, so a peer cannot grow it by
naming epochs, and an epoch that has been retired stays retired. Mission `0977c`
carries it; the first cut does not yet write it, because no advertisement is admissible
yet (§The registry's facts).

**Rule L1 (a revocation has no lifecycle).** A revocation is present or absent, and it
never leaves. There is no "un-revoked" state, no expiry, and no transition out of
revoked. RFC-0957-A1's `HolderRecord` state machine ends its `Revoked` state with a
gossip GC after 30 days; this RFC retires that transition, because a revocation that
disappears is a capability that revives.

### Determinism Requirements

- The write of a revocation event is a deterministic function of the record's canonical
  bytes: the same record yields the same `event_id` and the same row.
- The peer's verification is a pure function of the row: signature verification over
  the row's content address, with no clock, no lookup and no network.
- **The timestamp orders nothing.** `revoked_at_millis_unix` is the revoker's wall
  clock. It is informational: it MUST NOT be used to order two revocations, to decide
  which of two records is newer, or to expire anything. The writer's LSN orders rows.
- No wall clock appears in the apply path, in the read predicate, or in the writer's
  authority check **as it is performed on the peer** — which is why the authority check
  is performed at the writer (Rule F4).

### RFC-0008 Execution Class Mapping

| Operation                             | Class | Rationale                                                                                            |
| ------------------------------------- | ----- | ---------------------------------------------------------------------------------------------------- |
| Apply a WAL entry into the registry   | A     | the order and the result are determined by the writer's LSN; two peers applying the same entry agree |
| Write a revocation event              | A     | the content address and the row are a pure function of the canonical bytes                           |
| Verify a revocation event's signature | A     | Ed25519 over the content address; no clock, no lookup                                                |
| Check the authority (at the writer)   | B     | it consults the delegation's caveats, which carry an expiry; it is the writer's decision             |
| Relay a WAL entry downstream          | C     | a network act; it carries no consensus-relevant state                                                |
| Advance the watermark                 | A     | a function of the applied entries                                                                    |
| Configure the peer set                | C     | an operator act, outside any consensus path                                                          |

### Error Handling

| Condition                                    | Behaviour                                                                                                  | Recovery                                 |
| -------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| The authority check fails at the writer      | the revoke is refused; **no row is written**                                                               | none; the caller may not revoke          |
| The signature does not verify at the peer    | the capability **stays revoked**; the peer withholds the attribution and reports the event as unattributed | the writer's record is the defect to fix |
| The peer cannot authenticate the writer      | the peer is not served; the session terminates (RFC-0862's auth failure)                                   | re-authenticate                          |
| The peer lacks a replicated table            | the apply aborts with the drift error; the watermark does not advance (Rule S6)                            | create the table, then re-request        |
| The same entry is applied twice              | a no-op; the state and the watermark are unchanged (Rule S3)                                               | none                                     |
| A row arrives that is not a revocation event | it is written as it comes; it carries no revocation state                                                  | none                                     |
| The peer's watermark is behind the writer's  | `lookup_active` refuses or marks the answer stale (Rule F7)                                                | catch up                                 |

## Data Sovereignty: which database is opened with the sync

The tree documents a data-classification vocabulary and never implements it. The
whitepaper names four classifications and an execution policy for each, the system
architecture's privacy-container table adds a **Storage** column, and a deferred
mission records the absence in the tree's own words:

> "A repo-wide search for a privacy-level enum (`PrivacyLevel`, `DataLevel`,
> `Confidential`, `SHARED`) finds nothing in Rust. […] Nothing in the tree can
> represent the distinction. The specification has a vocabulary the implementation
> never adopted."
> — `missions/deferred/rfc-0960-security-section-names-a-constraint-evaluator-nobody-built.md`

**Rule T1 (the tier is a property of the file).** Every database file is in exactly
one tier, and the tier is decided by what the data **is**:

| Tier           | Meaning                                       | Carries                               |
| -------------- | --------------------------------------------- | ------------------------------------- |
| **local**      | belongs to one node and is never replicated   | secrets, credentials, private content |
| **replicated** | replicated to a mission's peer set            | verifiable state a peer needs         |
| **public**     | part of the ledger's shared, auditable record | the audit trail and the evidence      |

The whitepaper's classifications map onto these tiers: **PRIVATE** and **CONFIDENTIAL**
are local; **SHARED** is replicated; **PUBLIC** is public. The mapping is this RFC's,
because the tree's own Storage column (`docs/03-technology/system-architecture.md`
§Privacy Containers) names encryption at rest, which is a different question from
replication.

**Rule T2 (a synced file holds no secret).** A database file opened with the sync
enabled MUST contain **no secret material** — no private key, no seed, no bearer token,
no session credential, no capability secret.

> **Why this is a hard rule.** The WAL is **table-agnostic**: `read_wal_range` takes no
> table filter and returns opaque encoded entries, each of which carries the row's
> **post-image** with the table's identity inside the encoding.
> Opening a file with the sync enabled replicates **every row of every table in that
> file** to every peer in the mission. The list of tables a node subscribes to
> (`crates/quota-router-storage/src/sync.rs`) is a subscription hint, not an enforcement
> boundary. There is no way to sync one table of a file and leave another behind.

**Rule T3 (the ledger requires some data to be replicated).** Replication is not only a
disclosure; it is a **requirement**:

- The **revocation event** MUST be replicated, or a peer cannot refuse a revoked
  capability — which is the wallet tree's own spec.
- The **holder record** MUST be replicated, or a mint on one node is not verifiable on
  another, which RFC-0957-A1 states as its own goal.
- The **audit chain and the slash evidence** MUST be _available to the auditor_. In
  this tree they live in local files — the audit chain in `crates/octo-audit`, the slash
  ledger in the quota-router catalog — and their tier is **declared by their own RFCs**,
  not by this one. This RFC therefore does not rule on them: a file whose tier is
  unstated is local (Rule T4), and the audit chain is local here.

What these rows hold, stated per artifact rather than in one blanket claim: a holder
record is a public key, a DID and a caveat list; a revocation event is a capability
hash, a DID, a timestamp and a signature. They are verifiable by anyone who holds the
capability — **and by every peer in the mission, which is a wider audience than the
capability's holders.** The audit chain and the slash evidence are public **because
RFC-0855p-b says so**, and the slash evidence is free-form content (a transcript of
coordinator misbehaviour), not "verifiable state".

**Rule T4 (the tier decides the open).** A database file is opened with the sync
enabled **iff** every table in it is tiered replicated or public. A file whose tier is
**not stated** is local until it is stated: the default is the safe one.

**Rule T5 (the tree has no classification type, and this RFC does not invent one).**
The four-flag vocabulary exists in the whitepaper, in `CLAUDE.md` and in three RFCs, and
in no Rust type. The only implemented privacy-level type is
`MissionPrivacy { Private, Public }` (`octo-sync/src/mission_crypto.rs`), and it is a
**carrier**-level switch — a private mission's payloads are encrypted in transit — not a
storage-tier decision. This RFC therefore states the tier rule in terms of **secret
material versus verifiable state**, which is checkable today, and names the missing
classification type as Future Work F6.

**Rule T6 (the tier is enforced, not documented).** The set of tables that may live in a
synced file is an **allowlist**, and a lint over the migration catalogs fails the build
when a table is added to a synced file without being added to the allowlist. The
allowlist is inverted deliberately: it is a list of tables **permitted** in a synced
file, so it needs no classification of columns and is implementable today.

**The registry's file is split.** The registry's tables live in a migration catalog
shared with the credential-bearing `outbox` table (whose payload is typed to carry a
bearer capsule and a capability token) and with personal-data tables (`litellm_users`,
`scim_users`). Opening that file with the sync would replicate all of it. The registry
therefore moves to **its own file**, with its own migration catalog, holding only
`holder_registry` and `revocation_events`. The split is the RFC's own work, not a
deferred item: without it, Rule T2 and the registry's own design contradict each other.

The tier of the tree's files, as it stands. **The registry's file is the only
synced file**, and the substrate now opens it that way
(`octo_storage_core::Database::open_with_sync`); every other file in the tree
is local, and the allowlist that says so is enforced by
`scripts/lint-sync-allowlist.py` (Rule T6). The column is the decision the
lint enforces, not a claim:

| File (DSN)                          | Tables                                                                                                                                                                                                                                                                                                                                                                                           | Tier                 | Opened with the sync                                                                  |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------- | ------------------------------------------------------------------------------------- |
| The registry file (new, split out)  | `holder_registry`, `revocation_events`, `registry_schema_version`                                                                                                                                                                                                                                                                                                                                | replicated           | **yes** — the subject of this RFC                                                     |
| The quota-router catalog file       | `asks`, `chain_metadata`, `consumed_receipt_index`, `did_migration_map`, `did_migration_state`, `did_registry`, `ledger_chain_registry`, `litellm_keys`, `litellm_users`, `litellm_user_vault_link`, `outbox`, `policy_kind_authority`, `policy_registry`, `scim_group_members`, `scim_groups`, `scim_users`, `settlement_events`, `slash_ledger`, `spend_ledger`, `unverified_identity_markers` | local                | **never** — it holds a bearer capsule and personal data                               |
| The quota-router state-machine file | `asks`, `canonical_receipts`, `cipherocto_migrations`, `consumed_envelopes`, `consumed_receipt_index`, `events_shard_{N}`, `policy_catalog`, `shard_migration_log`, `shard_registry`                                                                                                                                                                                                             | local                | **never**                                                                             |
| The reputation file                 | `auditor_nonces`, `governance_proofs`, `governance_snapshots`, `reputation_aggregates`, `reputation_anchors`, `reputation_attestations`, `reputation_attestors`, `reputation_events`, `reputation_gossip_seen`, `reputation_recorders`, `schema_migrations`                                                                                                                                      | local                | **never** — its tier is declared by its own RFC                                       |
| The vault file                      | `vaults`, `transfer_events`, `vault_balance_projection_cache`                                                                                                                                                                                                                                                                                                                                    | local                | **never** — its tier is declared by its own RFC                                       |
| The audit file                      | `audit_events`                                                                                                                                                                                                                                                                                                                                                                                   | public (RFC-0855p-b) | **not by this RFC** — Rule T3 does not rule on a file whose tier another RFC declares |
| The Matrix session store            | a Rust struct holding the access and refresh tokens                                                                                                                                                                                                                                                                                                                                              | local                | **never**                                                                             |
| The Telegram MTProto session        | the session with its 256-byte `auth_key`                                                                                                                                                                                                                                                                                                                                                         | local                | **never**                                                                             |
| The WhatsApp adapter store          | the noise, identity and advanced-secret keys, message secrets                                                                                                                                                                                                                                                                                                                                    | local                | **never**                                                                             |
| The wallet's identity index         | public keys and DIDs only                                                                                                                                                                                                                                                                                                                                                                        | local                | **never** — a file, not a database                                                    |
| The wallet's keystore               | the wallet's secret material                                                                                                                                                                                                                                                                                                                                                                     | local                | **never**                                                                             |

## Performance Targets

| Metric                     | Target      | Notes                                                |
| -------------------------- | ----------- | ---------------------------------------------------- |
| Revocation convergence     | ≤ 30 s      | across N peers; RFC-0957-A1's G4 metric              |
| Row convergence (WAL tail) | ≤ 5 s       | a peer that is online and within the WAL's retention |
| Row convergence (snapshot) | ≤ 60 s      | 1M rows; **blocked on Rule S7**                      |
| WAL tail latency           | < 50 ms p50 | the streamer's own budget; a revocation rides this   |
| Revocation write           | ≤ 5 ms      | one Ed25519 signature plus the content address       |
| Signature verification     | ≤ 5 ms      | one Ed25519 verification over the content address    |

The revocation rides the WAL tail, whose own budget is 50 ms p50 / 200 ms p99. The 30 s
target is RFC-0957-A1's G4 metric, inherited; the design consumes a small fraction of
it.

**The failure conditions are stated, not papered over.** The revocation does not reach
a peer when the peer has no live sync session with the writer, when the peer is not
bound to the mission, or when the WAL's retention has passed and the snapshot catch-up
is unavailable. Those are operational conditions on the sync session, and they are the
conditions a second channel would have masked rather than fixed.

## Implicit Assumptions Audit

| Assumption                                               | Where Relied Upon         | Blast Radius if False                                                                                                                                        | Mitigation / Status                                                                                                                                   |
| -------------------------------------------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| The writer is honest                                     | Rules F4, W-equivalent    | a malicious writer can revoke anything it likes; the peers' state is worthless                                                                               | RFC-0862's trust model: the writer is trusted by configuration and authenticated by the mission key. The registry's writer is the operator's own node |
| The operator configures the peer set correctly           | Rule M1                   | a peer in the set can read the registry it should not                                                                                                        | configuration, not advertisement (Rule M1); membership is a grant of read access                                                                      |
| **The substrate meets Rules S1–S8**                      | Rules P2, P4, F1, G3      | **a revocation is silently lost** — the fork's apply drops rows for a missing table, overwrites by physical row id, has no LSN guard and no snapshot install | **stated as a blocking prerequisite (Rule S9)**; the fork-side work is recorded as an external dependency                                             |
| The writer's revoke path runs the authority check        | Rule F1 (writer's step 1) | any caller that reaches the registry API can revoke any capability it knows                                                                                  | the check is a **precondition of the write** in this RFC's design; today the path takes no authority argument at all, so this is new work             |
| The revoker's clock is roughly right                     | §Determinism Requirements | a wrong timestamp, and nothing else — the timestamp orders nothing                                                                                           | informational by rule; never used to order, expire or compare                                                                                         |
| The registry's table set is stable across nodes          | Rules S1, S7              | a schema drift aborts the apply (Rule S6)                                                                                                                    | the drift error terminates the session; the table set is the registry file's, fixed by the split                                                      |
| Peers run a version that understands the registry's rows | Rule P1                   | a peer without the registry's tables fails the drift check and refuses to serve                                                                              | the registry file's schema is fixed and its tables are named in the migration                                                                         |
| The peer is reachable by the writer                      | Rule P1                   | the revocation arrives late, or by the snapshot catch-up                                                                                                     | the snapshot path, once Rule S7 exists                                                                                                                |

## Security Considerations

**Consensus attacks.** None of these operations is consensus-critical. The revocation is
a registry fact, not a ledger fact.

**Economic exploits.** A capability is a bearer instrument; a revocation is the
instrument's death. The exploit this model forecloses is the double-spend: a holder
whose capability was revoked on the writer spends it at a peer that has not learned of
the revocation. Under this model the peer learns of it in the same WAL window as every
other row.

**Proof forgery.** No proofs are involved. The revocation event carries an Ed25519
signature, and the peer verifies it over the content address.

**Replay attacks.** Replaying an entry is a no-op: the content address makes the
duplicate write a conflict on the primary key, and the substrate's apply is required to
be idempotent by content (Rule S3). Replaying a revocation **after a restore** re-adds
the revocation the restore removed — which is correct, because the revocation is true.

**Determinism violations.** The write is a pure function of the canonical bytes; the
verification is a pure function of the row. The timestamp orders nothing.

**Downgrade.** There is no second channel to downgrade to. A peer that cannot reach the
writer does not learn the revocation — and Rule F7 makes it say so rather than serve a
stale answer as authoritative.

**The failure the tombstone design would have had.** In v0.2, a peer-local tombstone
and a writer-authored tombstone in one table aliased, because the apply addresses rows
by physical row id. The insert-only registry removes the class: no two mechanisms write
one fact, and the one that does writes it at a content address.

## Adversarial Review

### Categories to Audit

| Category              | Applicable | Where addressed                                                           |
| --------------------- | ---------- | ------------------------------------------------------------------------- |
| Consensus             | No         | no operation here is consensus-critical                                   |
| Timing / liveness     | Yes        | Rule P4, Rule F7, the failure conditions in §Performance Targets          |
| Network / transport   | Yes        | Rule P1, Rule M1                                                          |
| Cryptography          | Yes        | Rule F3, Rule F5                                                          |
| Privacy / data        | Yes        | §Data Sovereignty, Rules T1–T6                                            |
| Denial of service     | Yes        | the allowlist and the drift check bound what a peer must hold             |
| Identity              | Yes        | Rule F4, the signature-form DID                                           |
| Economics             | Yes        | §Economic Analysis                                                        |
| Platform trust        | Yes        | the substrate's requirements are stated, not assumed (Rule S9)            |
| Identity stability    | Yes        | the revocation event names the revoker's DID; a DID change is a new event |
| Resource availability | Yes        | Rule S7's snapshot cut, the watermark's cost, the store's growth          |

### Severity Classification

| Severity     | Definition                                                             | Action                   |
| ------------ | ---------------------------------------------------------------------- | ------------------------ |
| **CRITICAL** | Consensus-breaking, security vulnerability, or spec violation          | MUST fix before Accept   |
| **HIGH**     | Missing required sections, incorrect types, broken cross-references    | SHOULD fix before Accept |
| **MEDIUM**   | Incomplete coverage, naming inconsistencies, missing optional sections | SHOULD fix               |
| **LOW**      | Style, dead code, minor improvements                                   | NICE to fix              |

### Multi-Round Review

| Round | Date       | Outcome                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ----- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | 2026-11-29 | **6 CRITICAL, 21 HIGH, 20 MEDIUM, 4 LOW.** The two-channel core was withdrawn and the RFC rewritten as v0.3. Report: `docs/reviews/2026-11-29-rfc-0977-adversarial-review-r1.md`                                                                                                                                                                                                                                                                            |
| 2     | 2026-11-29 | **2 CRITICAL, 18 HIGH, 14 MEDIUM, 3 LOW.** The model verified; the amendment sets were a third complete and were re-cut, and the content address gained a domain separator and a uniqueness constraint. Report: `docs/reviews/2026-11-29-rfc-0977-adversarial-review-r2.md`                                                                                                                                                                                 |
| 3     | 2026-11-29 | **0 CRITICAL, 5 HIGH, 12 MEDIUM, 3 LOW.** The verification pass: the model held, the amendment targets all existed, and the five HIGH findings were the signed bytes' three definitions, the surviving signature-form DID, the peer's apply naming a keyless DID, A1's gossip text and `Revoked` state, and A2's "the `HolderRecord` schema is unchanged". All five were fixed in v0.6. Report: `docs/reviews/2026-11-29-rfc-0977-adversarial-review-r3.md` |

## Adversary Analysis

### Decision Table

| #   | Decision                                                                                                        | Who benefits from breaking it                                                                             | Cost to them                                                                                | What they gain                                                   | Our defense                                                                                                                                                                                       | Cost to legitimate operation                                                                 | Residual risk                                                                                                                                             | Acceptable?                                                                                                        |
| --- | --------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| D1  | **The writer is the sole authority for a propagated fact**; the peer verifies the signature, not the delegation | An attacker holding a delegated authority over one capability                                             | They must get the writer to write the row — the writer's decision under the authority rules | A capability revoked everywhere without the writer's involvement | Rule F4: the writer authenticates to the peer by the mission key, and the writer applies the authority check before it writes; the peer verifies the signature, so it can always name the revoker | **One writer per registry** — the model does not scale to many writers and does not claim to | A compromised writer can revoke anything; that is the writer's authority                                                                                  | Yes, for a registry whose writer is the operator's own node; not for mutually distrusting writers (Future Work F3) |
| D2  | **The revocation is a signed, content-addressed event row** — the signature travels inside the row              | An attacker who wants a peer to accept a revocation they did not authorize                                | A valid Ed25519 signature under the revoker's key, or the writer's cooperation              | A capability dead at every peer                                  | Rule F3 and F5: the signature is verified on the row; a failure withholds the attribution (fail-safe), and the writer's authority check happened before the write                                 | One signature per revoke (≤ 5 ms)                                                            | A peer that receives a forged row from a compromised writer holds a revocation it cannot attribute                                                        | Yes — the writer is the trust anchor, and the attribution gap is reported rather than hidden                       |
| D3  | **The registry is insert-only; no row is ever updated**                                                         | An attacker holding an older copy of a holder row, hoping to replay it and resurrect a revoked capability | Nothing; a replay is free                                                                   | A revoked capability becomes spendable again                     | Rules F1, P5, G3: the revocation lives in its own row, no row is ever updated or deleted, and the substrate's apply is required to refuse destructive operations (Rule S8)                        | A schema change and one extra write per revoke; the registry's rows only grow                | A peer restored from an older snapshot holds a capability that is revoked upstream; Rule F7 makes it refuse or mark the answer stale rather than serve it | Yes, with Rule F7 in place                                                                                         |
| D4  | **The substrate's requirements are blocking**                                                                   | An operator who wants the wiring landed now                                                               | Nothing; the work is waiting                                                                | —                                                                | Rule S9: the missions do not start until S1–S8 are met, and the RFC states the gap instead of assuming it away                                                                                    | The propagation work is delayed by a fork-side change the tree does not own                  | The fork's change may not land on the tree's timeline, and the wallet's 30 s expectation stays unmet meanwhile                                            | Yes — the alternative is a propagation path that can silently lose a revocation                                    |

### Decision 1 — the writer is the authority; the peer checks the signature

1. _Who benefits from breaking it?_ An attacker holding a delegated authority over one
   capability and wanting it revoked on every peer without the writer's involvement.
2. _What does it cost them?_ They must first get the writer to write the row, which is
   the writer's decision under the authority rules.
3. _What do they gain if successful?_ A capability dead at every peer, without the
   writer's knowledge.
4. _Our defense and its cost:_ the writer is the sole writer and is authenticated by the
   mission key; the authority check is a **precondition of the write**; and the peer's
   check is the signature, which is why the peer needs neither a lookup it does not have
   nor a clock. The cost to legitimate operation is a **single writer**, which the model
   states and does not hide.
5. _Residual risk, and is it acceptable?_ A compromised writer can revoke anything.
   That is the writer's authority, and it is the price of the single-writer model the
   tree already runs. Acceptable for a registry whose writer is the operator's own node.

### Decision 2 — the revocation is a signed, content-addressed event row

1. _Who benefits from breaking it?_ An attacker who can inject a revocation for a
   capability the peer holds.
2. _What does it cost them?_ A valid signature under the revoker's key — the holder's,
   the issuer's, or a delegate's — or the writer's cooperation.
3. _What do they gain if successful?_ A capability revoked at the peer before the
   writer has committed anything.
4. _Our defense and its cost:_ the signature is verified on the row (Rule F3), and the
   content address makes the row's identity verifiable against its own bytes. The
   defense is the signature; the cost is that a **legitimate** revocation is
   irreversible — which is why a revocation is terminal (Rule L1) and why that rule is
   not relaxed.
5. _Residual risk:_ a forged event from a compromised writer holds a revocation the
   peer cannot attribute. Rule F5 handles it in the fail-safe direction: the capability
   stays revoked, and the peer says it cannot name the revoker.

### Decision 3 — the registry is insert-only

1. _Who benefits from breaking it?_ An attacker holding an older copy of a holder row,
   hoping to replay it and resurrect a revoked capability.
2. _What does it cost them?_ Nothing; a replay is free.
3. _What do they gain if successful?_ A revoked capability becomes spendable again.
4. _Our defense and its cost:_ the revocation lives in its own row, and no row is ever
   updated or deleted (Rules F1, P5), so a replayed holder row is byte-identical to
   what is there. The cost is a schema change and a growing registry.
5. _Residual risk:_ a peer restored from a snapshot older than the revocation holds a
   capability that is revoked upstream. Rule F7 makes that peer refuse or mark the
   answer stale. It is stated, not closed.

### Decision 4 — the substrate's requirements are blocking

1. _Who benefits from breaking it?_ An operator who wants the wiring landed now.
2. _What does it cost them?_ Nothing now; the cost is later.
3. _What do they gain if successful?_ A propagation path that looks landed and can
   silently lose a revocation.
4. _Our defense and its cost:_ Rule S9 states the requirement and blocks the missions
   on it. The cost is a delay the tree does not control.
5. _Residual risk:_ the fork's work may not land on the tree's timeline, and the
   wallet's 30 s expectation stays unmet meanwhile. That is a fact to publish, not one
   to paper over.

## Economic Analysis

A revocation is the death of a bearer instrument, and the instruments this model
propagates are capability tokens that carry a price. The economic attack this model
forecloses is the double-spend: a holder whose capability was revoked on the writer
spends it at a peer that has not learned of the revocation. Under this model the peer
learns of it in the same WAL window as every other row.

This RFC introduces no new role and does not change any stake requirement. For any
future RFC that puts participants behind this propagation path, the dual-stake
requirement applies: 1,000 OCTO global stake plus the role-specific stake per
`docs/04-tokenomics/token-design.md`.

### Token Economics Reference

The dual-stake model is unchanged by this RFC: no new role, no new stake requirement,
and no change to the existing role tokens.

## Compatibility

**The tree is pre-production.** There is no deployment, no testnet, no generated DID and
no stored DID. This RFC states a **clean break**, and specifies no window, no dual-write
period and no deprecation schedule.

The breaks this RFC makes:

1. **The holder registry's `revoked_at_millis_unix` column is deleted**, in the same
   change that introduces the `revocation_events` table and the registry's own file. A
   registry written by the old shape is not read by the new one.
2. **The registry's `revoke` signature changes**: it takes the signed record, because
   the authority check is a precondition of the write. The convenience overload that
   takes only a `cap_root_hash` and a clock goes with it.
3. **The registry's file is split** from the quota-router catalog, and the credential-
   bearing `outbox` table and the personal-data tables stay behind in the local file.
4. **The registry's `apply_gossip_record` path is retired.** It carries a bare
   `HolderRecord` with no signature and no authority, and it inserts a row — including
   its revocation field — straight from a peer. It is the tree's only existing
   cross-node apply path, and it is unauthenticated. The row channel replaces it.

**The wire discipline holds.** The revocation travels as a WAL row, not as an envelope
payload, so no new payload kind is allocated. When the revocation's shape must change
under a fleet that exists, the change gets a new kind id — and the kind is the version.

**Forward-engineering guidance.** When the deployment arrives, the mechanism will be:
the registry's file is opened with the sync by the writer; peers are added to the
writer's peer set; each peer opens the same registry file from its own copy. The cost
is one replicated copy of the registry's rows per peer, plus the substrate's apply
overhead per row. For it to be safe: the substrate must meet Rules S1–S8, the peer set
must be authenticated, and a peer that cannot reach the writer must not serve
authoritative answers (Rule F7). None of that is an obligation until a deployment
exists; it is written down so the question is answered when it is asked.

## Test Vectors

| ID         | Input                                                                             | Expected                                                                                                        |
| ---------- | --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| TV-0977-1  | A revokes capability C; the writer's WAL holds the event row; the peer applies it | the peer's `lookup_active` refuses C; the peer holds one event row                                              |
| TV-0977-2  | The same entry applied twice                                                      | one event row; the state and the watermark unchanged (Rule S3)                                                  |
| TV-0977-3  | A pre-revocation holder record is applied after the event row exists              | the event row survives; C stays revoked (Rules P5, G3)                                                          |
| TV-0977-4  | A holder record is applied twice with different content                           | refused, or resolved by the registry's rule; never two rows under one key (Rule S4)                             |
| TV-0977-5  | An event row whose signature does not verify                                      | C stays revoked; the peer withholds the attribution and reports the event as unattributed (Rule F5)             |
| TV-0977-6  | A revoke attempted by a delegate whose caveat has expired, at the writer          | refused; **no row is written** (Rule F1's writer step 1)                                                        |
| TV-0977-7  | The same revocation written twice at the writer                                   | one row: the content address makes the second write a no-op (Rule F2)                                           |
| TV-0977-8  | The peer lacks the `revocation_events` table                                      | the apply aborts with the drift error; the watermark does not advance (Rule S6)                                 |
| TV-0977-9  | A peer that missed the WAL window catches up by snapshot                          | the peer converges, including C — **blocked on Rule S7**                                                        |
| TV-0977-10 | A peer restored from a snapshot older than the revocation                         | the peer refuses or marks the answer stale until it has caught up (Rule F7)                                     |
| TV-0977-11 | The event row's `revoked_at_millis_unix` is in the future by a year               | accepted; the timestamp changes nothing; C stays revoked                                                        |
| TV-0977-12 | A `DELETE` on the `revocation_events` table reaches a peer                        | refused by the apply (Rule S8)                                                                                  |
| TV-0977-13 | `cargo metadata` over the workspace                                               | exactly one `stoolap` package in the graph                                                                      |
| TV-0977-14 | The trait's doc-comment table versus the trait's methods                          | the table lists every method                                                                                    |
| TV-0977-15 | A table is added to a synced file's migration catalog without being allowlisted   | the build fails (Rule T6)                                                                                       |
| TV-0977-16 | The registry file is inspected                                                    | it holds only `holder_registry` and `revocation_events`; no credential-bearing or personal-data table (Rule T2) |

**Where the proofs are.** The vectors above are proved in
`crates/octo-ident-storage/tests/revocation_proofs.rs`, one test per vector, each
naming the vector it carries. The two-node proofs run over a **real adapter and a real
registry file**: the writer's WAL is read through the substrate's `read_wal_range` and
applied at the peer through the substrate's `apply_wal_entry`, so the thing under test
is the row channel and not a stand-in for it.

**A blocked vector is a fact.** TV-0977-9 (the snapshot catch-up) and TV-0977-10 (the
staleness gate) are **blocked on the substrate** — Rule S7's snapshot install and Rule
S10's per-peer writer-LSN tracking — and the tests say so in their own bodies, with the
requirement each waits for. They do not pass for the wrong reason, and they are not
deleted.

## Alternatives Considered

| Approach                                                          | Pros                                                                                                         | Cons                                                                                                                                                                                                                                         |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **One channel, an insert-only registry (chosen)**                 | one path, one truth, one health check; the signature rides inside the row; replay-safe by content invariance | the registry grows; the substrate's apply must meet S1–S8; the writer is a single point of authority                                                                                                                                         |
| Two channels — the row channel and a signed-record fan-out (v0.2) | the notice arrives before the writer commits; a peer's delegation caveats are checked locally                | the row channel is byte-agnostic, so the signature could ride inside the row anyway; the two channels alias under a row-id-addressed apply; the notice's authority check needs a clock and evidence the peer may not hold; two health checks |
| The row channel only, with an unsigned revocation                 | the smallest possible design                                                                                 | the peer cannot name the revoker, so G2 is unmet and the wallet's attribution requirement is unanswered                                                                                                                                      |
| A signed registry root for completeness                           | detects a missing revocation without shipping the WAL                                                        | it is a **detection** mechanism, not a delivery one; a periodic root is slower than the WAL tail; Future Work F8                                                                                                                             |
| A record-level gossip fan-out (RFC-0957-A2 as drafted)            | small, record-shaped, carries the signature                                                                  | no completeness; a peer that missed a record never converges; one fact per protocol                                                                                                                                                          |
| Multi-writer with a CRDT merge                                    | no single point of authority; a grow-only set merges deterministically                                       | the tree rejects CRDTs at the consensus boundary — a revocation registry is not at that boundary, so this is viable later; Future Work F3                                                                                                    |

## Implementation Phases

### Phase 1 — The substrate

- The substrate meets Rules S1–S8 (**external**: the Stoolap fork, under its own
  process). Until it does, nothing below is safe. **Met (2026-12-04)**: RFC-0978 is
  at v1.1.1 with every one of its twenty-eight requirements landed, proved by mission
  `0978`. The fork's own RFC filing of the requirement is still outstanding, and this
  programme cannot make it.
- ~~Settle the `stoolap` pin~~ — **done (2026-11-29)**: the two dead rev-pinned
  declarations are deleted and the build carries one package.
- Give the storage substrate a sync-aware open, so a file can be opened with the sync
  (Rule W-equivalent in the substrate's terms).
- Correct the trait's method table (8 listed, 9 declared).

### Phase 2 — The registry's storage

> **A consequence the split must not lose.** The outbox's migration notes say the
> outbox is written **in the same transaction** as the `holder_registry` inserts.
> Splitting the registry into its own file separates the two. The split therefore MUST
> either carry the registry's writes into the outbox's transaction explicitly — the
> outbox row is written to the local catalog and the registry row to the registry's
> file, so the two are no longer atomic — or the registry's write path MUST stop using
> the outbox and say so. This is named in the mission, not left to the implementer.

- Split the registry into its own file and its own migration catalog: `holder_registry`
  and `revocation_events`, and nothing else.
- Add the `revocation_events` table, keyed by the content address; drop the holder
  row's `revoked_at_millis_unix` column — a clean break.
- Make the registry insert-only: `revoke` writes an event row and updates nothing.
- Retire `apply_gossip_record` and `serialize_for_gossip`.

### Phase 3 — The authority

- The authority check becomes a precondition of the write, at the writer, taking the
  signed record; the convenience overload goes.
- The peer's check: verify the signature over the content address; withhold the
  attribution on failure and keep the revocation.

### Phase 4 — The peer set and the staleness gate

- The peer set is the sync session's configured peers; the RFC adds no second peer-set
  artifact.
- The peer-side watermark (Rule S10): the reader tracks the writer's LSN from the
  protocol's own fields and persists it. **The cipherocto-side limb is owed** — the
  tracker is in memory — and it is mission `0977c`.
- The staleness gate (Rule F7): a peer behind the writer's watermark refuses or marks
  its answer. **Owed**, and it is mission `0977c`.

### Phase 5 — The proofs

- The vectors above, including the ones that are blocked on the substrate.
- The two-node convergence test over a real adapter and a real registry file.

### Phase 6 — The text

- Apply the amendments in §Amendments to RFC-0957-A1, RFC-0957-A2 and RFC-0862.

## Amendments

Stated once, here. Each replacement is normative where the amended text is normative;
the rows that state an artifact are declarative statements of the new artifact. Every
section named below **exists** under the name given, and the round-2 review verified
each one against the target document.

### Amendment 1 — RFC-0957-A1 (Economics): Holder Registry and Catalog Storage

| amended section                                                                                                                                      | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ---------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| §Summary                                                                                                                                             | _The `HolderRecord` field list is `(cap_root_hash PK, kind, holder_did, holder_pub, audience_did, caveats_canonical, ask_id, mint_at_millis_unix, ttl_millis_unix)` — the `revoked_at_millis_unix` field is **removed**. The `HolderRegistry` trait's `revoke` MUST take a signed revocation record. The trait's `sync_peers` method is **removed**._                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| §Scope                                                                                                                                               | _The registry's artifacts are the `holder_registry` table, the `revocation_events` table, and the `RevocationRecord` type. The `revoked_at_millis_unix` field is no longer an artifact._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| §Data Structures, `HolderRecord`                                                                                                                     | _The `revoked_at_millis_unix` field MUST be removed from `HolderRecord`. A revocation MUST be a row in the `revocation_events` table, keyed by `event_id`, carrying `cap_root_hash`, `revoked_by_did`, `revoker_pub`, `revoked_at_millis_unix` and the signature._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| §HolderRegistry Trait, `revoke`                                                                                                                      | _`revoke` MUST take a signed revocation record and MUST verify the authority (Rules R1–R3) before it writes. A failed check MUST refuse the revoke and MUST NOT write a row. A convenience overload that takes only a `cap_root_hash` and a clock MUST NOT exist, because it cannot carry the authority._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| §HolderRegistry Trait, `lookup_active`                                                                                                               | _`lookup_active` MUST answer from the holder record together with the revocation predicate: a capability is revoked **iff** a revocation event row exists for it._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| §HolderRegistry Trait, `sync_peers`                                                                                                                  | _The `sync_peers` method MUST be removed from the trait. The registry's propagation is the row channel, and the peer set is the sync session's configured peers._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| §StoolapHolderRegistry Schema, the tracker table                                                                                                     | _The registry's own migration catalog MUST use a **distinct tracker table** — `registry_schema_version` — and not the substrate's `cipherocto_schema_version`. The two catalogs number their migrations independently, and a shared tracker would make the registry's first migration look already applied._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| §StoolapHolderRegistry Schema                                                                                                                        | _The schema keeps the `holder_registry` table and its constraints, **minus** the `revoked_at_millis_unix` column, and **adds** a `revocation_events` table: `event_id BLOB(32) PRIMARY KEY`, `cap_root_hash BLOB(32) NOT NULL UNIQUE`, `revoked_by_did TEXT NOT NULL`, `revoker_pub BLOB(32) NOT NULL`, `revoked_at_millis_unix INTEGER NOT NULL`, `signature BLOB(64) NOT NULL`. The two tables live in the registry's **own** database file and migration catalog. No other table may live in that file, because the file is the unit the row channel replicates._                                                                                                                                                                                                                                                     |
| §Lifecycle Requirements                                                                                                                              | _The `Revoked --> [*]` and `Expired --> [*]` transitions MUST be removed, the `Revoked / Expired` row of the state table MUST be removed, and the §Time Bounds bullet "GC removes Revoked/Expired rows after 30 days" MUST be replaced with: "**No row is ever deleted.** A revocation has no lifecycle: it is present or absent and never leaves."_                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| §Implicit Assumptions Audit, IA-7                                                                                                                    | _IA-7 is replaced with: "The revocation is a separate row, not a field on the holder row. A stale holder row therefore cannot clear a revocation."_                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| §Design Goals, G4                                                                                                                                    | _The metric is unchanged — convergence across N peers in ≤ 30s — but the mechanism is the **row channel** (RFC-0862), not a gossip benchmark._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| §Performance Targets                                                                                                                                 | _The convergence row's mechanism column MUST read "the row channel (RFC-0862)", and the "gossip benchmark" wording MUST be removed._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| §Security Considerations                                                                                                                             | _"Gossip envelopes are signed by the originating node (RFC-0862's Gossip Envelope section)" MUST be replaced with: "A revocation event carries the revoker's signature **inside the row**; the peer verifies it before it attributes the revocation. The peer set is **configured**, never advertised." The registry poisoning finding's mitigation is unchanged in substance._                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| §RFC-0008 Execution Class Mapping                                                                                                                    | _The `HolderRegistry::revoke` row MUST read: "**A** — INSERT into `revocation_events` (PK `event_id`); a duplicate key is a no-op." The `HolderRegistry::sync_peers()` row MUST be removed, with the method._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| §Test Vectors TV4 and TV14                                                                                                                           | _Both MUST assert against the revocation event row: the holder record carries no revocation field, and the revocation is asserted by the presence of the event row._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| §Roles and Authorities                                                                                                                               | _The `HolderRegistry` role's lifecycle MUST read "**replicated by the row channel** to the writer's peer set", not "gossip-replicated". The `Sync Peer` role's authority MUST read "reads the registry over the row channel", not "gossip holder_registry deltas"._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| §Adversary Analysis, findings A6 and A7                                                                                                              | _Finding A6's defense MUST read: "a peer whose watermark is behind the writer's MUST NOT answer authoritatively; it refuses or marks the answer stale." Finding A7's defense MUST read: "the revocation event carries the revoker's signature inside the row; the peer verifies it before it attributes the revocation."_                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| §Recovery Semantics                                                                                                                                  | _"On RFC-0862 gossip partition … on reconnection, RFC-0862 delta replay catches up" MUST be replaced with: "On a lost sync session, the writer's WAL tail and the snapshot segments carry the rows; on reconnection the peer resumes from its watermark."_                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| §Dependencies, §Motivation, §Liveness Check, IA-2, §Compatibility, TV5, §Alternatives (e), §Future Work F1, Appendix A, and the A6 and A7 **titles** | _Every occurrence of "gossip" as the registry's propagation mechanism MUST be replaced with "the row channel" — in particular "RFC-0862 — persistence + gossip for the holder registry table", "Cross-node sync via RFC-0862 gossip", "the RFC-0862 gossip heartbeat", "RFC-0862 gossip peers trust each other", "Cross-node sync: RFC-0862 gossip evolves", "node B syncs (RFC-0862 gossip)", "Stoolap table per node + RFC-0862 gossip", "`holder_registry` gossip delta", "Node syncs via RFC-0862 gossip", "Holder registry **gossip** converges across N peers", and the titles "Registry gossip partition" and "Holder DID enumeration via gossip". The four references to RFC-0862 sections that do not exist — the Gossip Envelope and Gossip Heartbeat sections, `delta_log` and `peer_set` — MUST be dropped._ |
| §Lifecycle Requirements, the `Active` to `Revoked` transition and the state table's `Revoked` row                                                    | _The transition MUST become "Active to Revoked: revoke (the writer writes a revocation event row)", and the state table's row MUST name the `revoke(signed record)` signature, a revocation event row as the effect, and the row channel as the carrier. Neither may name `revoked_at_millis_unix` nor the `revoke(cap_root_hash)` signature._                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| §StoolapHolderRegistry Schema, the GC sweep's input                                                                                                  | _The wallet's capability GC sweep MUST take its revocation input from the revocation events table rather than from the holder record's `revoked_at_millis_unix` field. A GC that reads a field the clean break removes has no input, and a revoked capability that is collected is a capability that revives._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| §Summary, §Scope and the manual `Debug` impl, the `revoked_at_millis_unix` leftovers                                                                 | _The field MUST be removed from the §Summary's redacted-field list, from §Scope's artifact list ("New `HolderRecord` struct with `revoked_at_millis_unix` field"), and from the manual `Debug` implementation's redaction list._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

### Amendment 2 — RFC-0957-A2 (Economics): Revocation Authority and Revocation Convergence

> **Three rows were re-cut in v0.15, when A2 reached Accepted.** This amendment
> set was written against A2 as it stood **before** A2's own eight-round
> adversarial review, and three rows had fallen behind the text that review
> produced. A2's round 1 graded one of them **CRITICAL**: the R8 row below
> mandated verification "over the record's **canonical bytes**", while R6 signs
> the **content address** — so an implementer following this RFC alone would
> have rejected every genuine revocation, and the refusal would have looked
> exactly like a forgery. The R16 row mandated a rule **conditional on R14**,
> which A2's round 2 rejected as a form that "would make the rule vacuous the
> moment a composition root appeared". The AC4/AC5 row mandated "refused" where
> A2's model is "never applied **as a revocation**" — the same refusal-versus-
> no-op distinction A2's round 1 had already litigated. **The rows below now
> match A2's accepted text.** This is a correction of rows that had become
> wrong, not a change of design: A2's rules govern, and this set now says so.

| amended section                                             | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| §3.2, Rule R5                                               | _The record MUST carry the revoker's **canonical** DID and the revoker's **public key**, alongside the capability hash, the timestamp and the signature. The signature form of the DID MUST NOT be stored (RFC-0873 Rule F2). The record's identity is its **content address**: `event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))`._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| §3.2, Rule R6                                               | _The signature covers the record's **content address**: `event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))`, where `record_unsigned` is the record's canonical encoding with the `signature` field **excluded** — not zeroed — and `canonical_ser` is the tree's canonical scheme. The content address is the digest that is signed._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| §3.2, Rule R7                                               | _A peer MUST verify the record's signature under `revoker_pub` before it attributes the revocation. A record whose signature does not verify MUST be applied as an **unattributed** revocation — the capability is revoked, and the revoker is not reported — and MUST NOT be used to attribute a revocation to any holder or issuer. A peer MUST NOT re-derive the revoker's authority: Rules R1–R4a are evaluated by the writer, and R4a makes an unevaluable branch refuse._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| §3.2, Rule R8                                               | _The authority check runs where the fact is authored: the writer MUST NOT write a revocation event that fails R1, R2, R3 or R4a. A peer MUST verify the signature over the record's **content address** — the digest R6 defines, and the message the shared crate actually signs — **when it reads the row** (R7), and MUST report the event as unattributed if the signature does not verify. **A peer MUST NOT verify at apply time and drop the row on failure:** the verification decides the **attribution**, never the revocation, and a peer that dropped a non-verifying row would leave the capability **active** — the state Rule F5 exists to avoid. The authority check is **not** re-derived by the peer, because the delegation's caveats may live in a row the peer does not hold, and because the check would otherwise require a wall clock._                                                                                                                           |
| §3.4, Rule R11                                              | _The registry MUST treat a duplicate `event_id` as a **no-op**: the row is not written twice, the state is unchanged, and no error is returned. The paths that may add a revocation are the writer's `revoke`, and the application of a revocation event row._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| §3.5, Rule R14                                              | _The fan-out is the registry's own row channel: a revocation is a row, and the writer's WAL carries it to the peer set. The channel **is implemented** at the substrate level, but **no composition root wires it**, so **no propagation is claimed** and the rule MUST say so in a way that cannot be read as done._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| §3.5, Rule R15                                              | _The channel carries revocation event rows — signed and attributable — and never bare holder records **as a way of asserting a revocation**, which carry neither a signature nor an authority. An ordinary replicated holder-record insert is not a revocation and is not what this rule forbids._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| §3.5, Rule R16                                              | _A node that holds the registry and serves requests against it MUST open the registry's file with the sync. A node that cannot sync MUST NOT serve authoritative answers (RFC-0977 Rule F7). The requirement is **unconditional**: no node satisfies it today, because no composition root exists, and a conditional form would make the rule vacuous the moment one appeared._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| §4, the adversary cases                                     | _Every case that assumes a peer re-derives the authority, or that a plain holder record arrives from a peer, MUST be re-worded to the one-channel model: the peer verifies the signature; a plain holder record from a peer is **never applied as a revocation** — an ordinary replicated insert, not a refusal; a duplicate is a no-op._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| §5, Acceptance Criterion AC1                                | _Node B's `lookup_active` refuses the capability, and B holds the revocation event row. B's **holder record** no longer carries the revocation._                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| §5, Acceptance Criteria AC4 and AC5                         | _AC4 MUST read: "The apply is idempotent, and terminality holds. The same event applied twice leaves one row, the state unchanged, and no error; a stale holder row does not clear a revocation; a replicated `DELETE` against `revocation_events` is refused (R13a)." AC5 MUST read: "A plain holder record from a peer is never applied **as a revocation**; a revocation event whose signature does not verify is applied as an **unattributed** revocation and is never used to accuse a holder." **Both criteria are now MET (2026-12-06)**: AC4's three halves are each carried by a named test, and AC5's first half — which had no test in the tree at all — is carried by a new mutation-checked gate. This row's former note, that AC4's idempotence half is a requirement and not a demonstrated property, is **superseded**: the pinned engine reports a unique-index collision as a structured `UniqueConstraint`, and `revoke()` matches it by variant and by index name._ |
| §7, "What this amendment changes, and what it leaves alone" | _Two bullets MUST be replaced. "The revocation mechanism — `revoke(cap_root_hash, clock)` stays idempotent" MUST become: "The revocation mechanism — `revoke` now takes a signed revocation record, and the authority check is a precondition of the write." "The `HolderRecord` schema. It is unchanged." MUST become: "The `HolderRecord` schema changes: the `revoked_at_millis_unix` field is removed, and a revocation is a row in the registry's `revocation_events` table (RFC-0977 Amendment 1)."_                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |

### Amendment 3 — RFC-0862 (Networking): Stoolap Data Sync Protocol

| amended section                                                  | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| §Trait Surface, the method list and count                        | _The trait surface code block MUST list `regenerate_snapshot` with the other methods, and the count MUST read "**9 methods total: 5 RFC-0862 ops + 1 backpressure + 1 snapshot regeneration + 2 auxiliary. The other 8 are required**", `set_paused` being the defaulted one._                                                                                                                                                             |
| §The `DatabaseSyncAdapter` trait, the idempotency clause         | _An implementation MUST apply a row **by its primary key**; MUST refuse an entry at or below the applied watermark; MUST leave the state unchanged on a replay; MUST NOT write two rows under one key; MUST NOT replace a peer's existing state when a table is created; MUST abort with a clear error when the entry's table is absent; and MUST NOT advance the watermark in any of those cases. The watermark is the **writer's** LSN._ |
| §The `DatabaseSyncAdapter` trait, the LSN advancement clause     | _"MUST advance `current_lsn()` if the entry's LSN exceeds the current value" MUST be replaced with: "The adapter's local `current_lsn()` is a local counter and is NOT the completeness measure. The completeness measure is the **writer's** LSN, carried by the protocol and tracked per peer by the reader."_                                                                                                                           |
| §Data Structures, `SyncSummary.lsn_watermark`                    | _Every per-table `SyncSummary` in a session MUST carry the **session's** writer LSN, so that one watermark describes the session rather than one counter per table. The reader MUST track that watermark per peer and MUST persist it across restarts (RFC-0977 Rule S10)._                                                                                                                                                                |
| §4.3.3 and §4.3.4, the WAL application and the snapshot segments | _The reader MUST apply entries in the writer's LSN order and MUST refuse an entry at or below its watermark. A snapshot MUST cover **every replicated table at one LSN** — a single cut — so that a fact committed between two tables' snapshots cannot be missed; the watermark advertised with a snapshot MUST be the snapshot's cut, not the writer's current LSN._                                                                     |
| §Error Handling, `E_SYNC_LSN_REGRESSION`                         | _The cause MUST read: "an entry at or below the reader's applied watermark, or a gap in the writer's LSN sequence"._                                                                                                                                                                                                                                                                                                                       |
| §Architecture and §Phase 0, the `octo-sync` statements           | _"octo-sync (leaf workspace, excluded from main cipherocto workspace)" MUST be replaced with "octo-sync (a workspace member of this repository)", in every place the phrase appears, and the dependency on it MUST be stated as a **path** dependency rather than a git one._                                                                                                                                                              |
| §Key Files to Modify, the `octo-sync` rows                       | _`octo-sync` is a **workspace member** of this repository; it is no longer excluded. The rows' file inventory is unchanged._                                                                                                                                                                                                                                                                                                               |

### Amendment 4 — RFC-0862 (Networking): the writer-LSN accessor

Amendment 3's method-count row is **superseded**: RFC-0862 v1.8.0 gives the trait a
writer-LSN accessor, so the count it mandates no longer holds. This amendment restates
the row against the trait as it now stands.

| amended section                                               | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| §Trait Surface, the method list and count (Amendment 3's row) | _The trait surface code block MUST list every declared method — `regenerate_snapshot` and `held_writer_state` among them — and the count MUST read "**11 methods total: 7 RFC-0862 ops + 1 RFC-0978 writer-LSN accessor + 1 backpressure + 2 auxiliary. The other 10 are required**", `set_paused` being the defaulted one._                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| §Trait Surface, a new section on the accessor                 | _The trait MUST expose a reader's statement of what it holds: given a **writer epoch**, the adapter MUST report the writer LSN the reader holds and whether it holds that writer's **state** or only a **cut** of it. The watermark is the last **contiguous** writer LSN applied, so a hole always sits **above** the cut: a reader that applied an entry past the hole holds a torn state, and says so rather than letting a peer read the cut as completeness. The two claims MUST travel together, `None` MUST mean that the reader holds nothing of that writer at all, and the accessor MUST be keyed by the writer's epoch rather than by peer. The reader's state is looked up **by key**, so the reader-state read this statement needs is **deferred** until RFC-0978's R1 and R2 land._ |

**Why the accessor is keyed by the epoch and not by the peer.** A writer rotation
resets the number space the writer's LSNs live in, so a cut from one rotation cannot
be compared against a cut from another. The per-peer binding — which peer this
statement is about, and the authenticated session that established it — is the
cipherocto engine's to hold, because the engine is what knows which session
established which peer's stream. The substrate reports what it holds; it does not
claim to know who asked.

**What this amendment does not do.** It does not discharge Rule S10. S10's
per-peer and persistence limbs stay where they are: the accessor is a read of state
the substrate already holds, and it says nothing to a peer that the peer did not ask
for. The reader-state read that would make a test vector assertable is deferred, and
the deferral is recorded in RFC-0978 as an open limb rather than rounded away.

### Amendment 5 — the attribution is separate from the revocation

| amended section                   | the replacement                                                                                                                                                                                                                                                                                                                   |
| --------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| §Algorithms, the peer's apply     | _Step 2 MUST verify the row when the peer reads it: the record is rebuilt from the row, the row's key is checked against the record's content address, and the record's signature and its DID binding are checked. A failure MUST NOT un-revoke the capability: the revocation stands and the attribution is withheld (Rule F5)._ |
| §Data Structures                  | _Both of the registry's tables MUST be declared `APPEND ONLY`. The substrate enforces that in the apply path: an append-only table refuses a replicated `DELETE`, a `TRUNCATE` and a `DROP` (Rule S8, RFC-0978's Rule R12)._                                                                                                      |
| Rule F5                           | _The peer MUST verify the row when it reads it, and the registry's `revocation_event` MUST answer with an **attribution** — the record, or the fact that the row could not be attributed and why — rather than with a record alone._                                                                                              |
| §Data Sovereignty, the tier table | _The registry's file holds `holder_registry`, `revocation_events` **and** `registry_schema_version`. The tracker table is the catalog's own bookkeeping, carries no credential material and no personal data, and lives with the tables it tracks because a catalog's tracker and its migrations belong to the same file._        |

**Why the registry's rows do not carry the substrate's `authority` column.** RFC-0978's
Rule R18 puts the signature check in the substrate's apply path, and the substrate
**refuses** a row whose authority does not verify. A row refused there never reaches
the registry, so through that gate the capability is not revoked at all — which is the
opposite of Rule F5, and the opposite of what the wallet's own specification asks for:
a revocation that does not reach the peer is a revocation that did not happen.

The registry's rows therefore carry the record's **own fields** — the signature, the
revoker's key and the content address — and the registry verifies them when it reads
the row. The trade-off is stated rather than hidden: a writer that is not the registry
can install a row the peer cannot attribute, and the peer will refuse the capability
rather than serve it. The writer is the authority (Rule F4), so a writer that misbehaves
is outside the model; and the alternative — a substrate that refuses the row — is
worse inside it, because it turns a revocation into a capability that is still active.

**The substrate's `authority` column is not removed.** It stays what it is: a column a
relayed row MAY carry, checked by the substrate when it is there. The registry's tables
simply do not use it, and this amendment says why.

## Key Files to Modify

| File                                                                                              | Change                                                                                                                                  |
| ------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-ident-storage/src/registry/revocation_events.rs`                                     | new: the registry's event table and its migration                                                                                       |
| `crates/octo-ident-storage/src/holder_registry.rs`                                                | the insert-only registry, the new `revoke`, the read predicate, the retired gossip path                                                 |
| `crates/octo-ident-storage/src/registry/`                                                         | new: the registry's own migration catalog and DSN                                                                                       |
| `crates/quota-router-storage/src/migrations.rs`                                                   | the registry's tables leave the quota-router catalog                                                                                    |
| `crates/quota-router-storage/migrations/v005__create_holder_registry.sql`                         | the revoked column is dropped in the registry's own catalog                                                                             |
| `crates/quota-router-storage/migrations/v006__create_outbox.sql`                                  | the outbox stays in the local catalog, and its same-transaction note is corrected                                                       |
| `crates/quota-router-storage/src/outbox.rs`                                                       | the outbox's **same-transaction note** is corrected: it describes code that does not exist, and the split ends the aspiration it states |
| `crates/octo-ident-storage/Cargo.toml`                                                            | the registry's own catalog dependency                                                                                                   |
| `crates/octo-cap-macaroon/src/holder_registry.rs`                                                 | the trait's `revoke` and `lookup_active`                                                                                                |
| `crates/octo-cap-macaroon/src/revocation.rs`                                                      | new: the `RevocationRecord`, the content address and the domain constant                                                                |
| `crates/octo-storage-core/src/database.rs`                                                        | a sync-aware open                                                                                                                       |
| `octo-sync/src/adapter.rs`                                                                        | the trait's doc-comment table; the trait itself is unchanged                                                                            |
| `crates/octo-network/src/sync/`                                                                   | the production adapter's hand-off                                                                                                       |
| `octo-sync/src/session.rs`, `octo-sync/src/stream.rs`                                             | the peer-side watermark of Rule S10                                                                                                     |
| `crates/octo-audit-core/`                                                                         | the unattributed revocation has no representation (Future Work F10)                                                                     |
| `Cargo.toml`, `crates/octo-runtime/Cargo.toml`, `crates/octo-runtime-revocation-store/Cargo.toml` | the `stoolap` pin: one package                                                                                                          |
| `crates/quota-router-storage/src/sync.rs`                                                         | the replicated-table list becomes an allowlist, not a hint                                                                              |
| `scripts/`                                                                                        | the lint over the migration catalogs                                                                                                    |
| `rfcs/accepted/economics/0957-a1-holder-registry.md`                                              | Amendment 1                                                                                                                             |
| `rfcs/accepted/economics/0957-a2-revocation-authority-and-convergence.md`                         | Amendment 2                                                                                                                             |
| `rfcs/accepted/networking/0862-stoolap-data-sync.md`                                              | Amendment 3                                                                                                                             |

## Future Work

- **F1 — the four RFCs numbered 0862.** The data-sync protocol, the writer-election
  bootstrap, the draft spend-ledger document and a writer-election draft all carry the
  number. This document names the title where the number alone is ambiguous; the
  tree's fix is to renumber, and the references are updated in the same change.
- **F2 — RFC-0957-A1's phantom cites.** It cites four sections of RFC-0862 that do not
  exist — the Gossip Envelope and Gossip Heartbeat sections, `delta_log` and `peer_set`.
- **F3 — multi-writer.** The registry is a replicated catalog, and RFC-0957-A1's
  "every credential minted locally is written to the registry" describes a catalog with
  several writers. A revocation set is a grow-only set of content-addressed facts, and
  its merge is a set union — deterministic, and not at the consensus boundary, so the
  tree's rejection of CRDTs does not apply. The transport can stay single-leader.
- **F4 — the snapshot indexer.** RFC-0862's Phase 2 catch-up needs a per-table snapshot
  indexer; it is a separate mission there and is not re-opened here.
- **F5 — the substrate's requirements, tracked.** Rules S1–S8 are a specification for
  the fork, under the fork's own process. This repository states the requirement; the
  fork states the design.
- **F6 — the classification type.** The whitepaper's four flags have no Rust type. Rule
  T5 states the tier rule so that it is enforceable today; the type belongs to the RFC
  that owns data classification, which does not exist yet. The whitepaper's v0.1 draft
  and its v1.0 revision also disagree on the vocabulary — v0.1 has two buckets and v1.0
  has four, and the tree's own `CLAUDE.md` follows the four.
- **F7 — the outbox payload.** The `outbox` table's `payload` column is typed to carry
  a capability token and a bearer capsule, in a store whose sibling tables are
  replicated. Rule T2 says the credential-bearing bytes must be split out of a
  replicated store; with the registry's file split (Phase 2), that store is local, and
  the split becomes a change to the outbox's schema and to RFC-0959-A1's payload rules.
  **The outbox's own same-transaction note is corrected as part of the split**, because
  it claims an atomicity that no code implements: there is no outbox writer in the
  tree, and the note's crash-recovery story is an aspiration in two comments.
  **The outbox's own same-transaction note is corrected as part of the split**, because
  it claims an atomicity that no code implements: there is no outbox writer in the
  tree, and the note's crash-recovery story is an aspiration in two comments.
- **F8 — a signed registry root.** For the _audit_ question — detecting that a peer is
  missing a revocation the writer holds — RFC-0968's `aggregate_checkpoint` pattern is
  the right tool. It is a detection mechanism, not a delivery one, and it is slower
  than the WAL tail.
- **F9 — a second fact.** The model is generic; a paid query's answer or a settlement
  receipt is a second application of these rules.
- **F10 — the audit representation of an unattributed revocation.** The audit event has
  no revoker field, so a peer that withholds the attribution has nowhere to record it.
  Adding one is a change to RFC-0012, and this RFC does not make it.

## Rationale

The tree had two answers to one question, in two repositories, at two seams, and neither
was wrong on its own terms. The row channel is the better answer to _"how does state
reach a peer"_, because it is table-agnostic and it has a completeness measure. The
record fan-out is the better answer to _"how does a peer know who did this"_, because a
signature is the only evidence that travels.

The first draft of this RFC took both, and the review showed why that does not work:
the row channel carries opaque bytes, so the signature can ride **inside** the row, and
the second channel bought only a delivery that the WAL tail already performs in
milliseconds — at the price of two mechanisms aliasing under a row-id-addressed apply,
two authority rules, and a second health check nobody would watch.

What survives is smaller and harder: one channel, one insert-only registry, one
content address, one watermark, one authority rule — and an honest statement of the
substrate the design depends on, which the tree does not control and must not pretend
to.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-29 | Initial draft: the two-channel propagation model, the tombstone, the peer set, the build requirements, and an amendment set for RFC-0957-A2 and RFC-0862.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.2     | 2026-11-29 | Adds the data-sovereignty rules (T1–T6), the tier table, the goals G8 and G9, the vectors TV-0977-16 to TV-0977-18 — withdrawn with the two-channel model in v0.3 — and the future work F6 and F7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 0.3     | 2026-11-29 | **Rewritten after the round-1 adversarial review.** The two-channel core is withdrawn: one channel, an insert-only registry, a signed content-addressed revocation event, the writer as the sole authority, the substrate's apply requirements stated as blocking prerequisites (S1–S9), the tier rules restated at file granularity, and the amendment set re-cut with MUST-form replacements for RFC-0957-A1, RFC-0957-A2 and RFC-0862.                                                                                                                                                                                                                                               |
| 0.4     | 2026-11-29 | Closes the round-2 adversarial review: the amendment sets are re-cut and extended (RFC-0957-A1's summary, scope, lifecycle, time bounds, assumptions, goals, performance, security, class row, vectors, roles, adversary findings and recovery semantics; RFC-0957-A2's rules R5, R6, R7, R8, R11, R14, R15, R16, its adversary cases, its acceptance criteria and its §7; RFC-0862's trait surface, LSN clause, watermark, snapshot cut, error cause and workspace statements); the content address gains a domain separator, a named canonical encoding and a uniqueness constraint; the peer-side watermark becomes Rule S10; and the type is unified to one record.                 |
| 0.5     | 2026-11-29 | The build carries **one** `stoolap` package: the two dead rev-pinned declarations are deleted, and the RFC's factual claim about the pin is corrected to match.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.6     | 2026-11-29 | Closes round 3's findings: the signed bytes are settled on the content address with a domain constant that has a value and a home, the signature-form DID is removed everywhere, the peer's apply names `revoker_pub`, Amendment 1 gains the gossip sweep, the `Revoked` transition and the `revoked_at_millis_unix` leftovers, Amendment 2's §7 gains the `HolderRecord` bullet, and Rule F2.1 makes the second-revoke no-op a MUST.                                                                                                                                                                                                                                                   |
| 0.7     | 2026-11-29 | **Promoted to Accepted** on the maintainer's instruction, after three rounds of adversarial review. One maintainer approval is recorded here; the second approval the house process asks for is outstanding and is to be recorded by the organisation account. The file moved to `rfcs/accepted/networking/`.                                                                                                                                                                                                                                                                                                                                                                           |
| 0.8     | 2026-11-29 | **The filing claim is corrected.** v0.7 said the substrate's requirement "is now filed" as the fork's RFC-0001, in three places. The fork has no RFC-0001: its `rfcs/` directory holds the template at 0000 and the accepted documents at 0101 upward, and the fork's convention puts a draft at 0001. The requirement is written down in this repository as RFC-0978, which states it as R1–R20; the fork's own process has not adopted it. Rule S9's blocking semantics therefore stand, and the requirement is stated rather than filed — the difference the correction turns on. The three places are §Dependencies, §Substrate Requirements and the mission `0977`'s dependencies. |

| 0.9 | 2026-11-30 | **Amendment 4: RFC-0862's trait surface is restated against the trait as it now stands.** RFC-0862 v1.8.0 gives the trait a writer-LSN accessor, so Amendment 3's mandated method count — "9 methods total", which was itself wrong, because the trait surface block omitted `regenerate_snapshot` — no longer held. The count is restated as **11 methods total: 7 RFC-0862 ops + 1 RFC-0978 writer-LSN accessor + 1 backpressure + 2 auxiliary**, and the accessor gets its own row: given a writer epoch, the adapter reports the writer LSN the reader holds and whether it holds the writer's **state** at that cut, with the two claims travelling together and `None` meaning the reader holds nothing of that writer at all. The accessor is keyed by the **writer's epoch** rather than by peer, because a writer rotation resets the number space; the per-peer binding stays with the cipherocto engine, which is what knows which session established which peer's stream. The **reader-state read** is deferred until RFC-0978's R1 and R2 land, and the deferral is recorded there as an open limb. Rule S10 is not discharged. |

| 0.10 | 2026-11-30 | **Amendment 4's second claim is corrected, and the substrate's own model is what showed it.** The amendment said the accessor reports "whether it holds that writer's **state** at that cut". The substrate's model is the other way round: the watermark is the last **contiguous** writer LSN applied, so a hole always sits **above** the cut — the cut is what the reader holds, and the hole is what it has not got. A reader that applied an entry past the hole holds a **torn** state: the cut below the hole, plus a fragment above it, and not the writer's state. The wording now says "the writer's **state** or only a **cut** of it", and the reason is stated rather than left implicit. The meaning of the flag did not change — it still says "not merely a cut" — but an implementation that took the earlier sentence literally would have built the check the wrong way round. RFC-0862 carries the same correction in v1.8.1 and RFC-0978 in v0.18. |
| 0.11 | 2026-12-02 | **Amendment 5: the attribution is separate from the revocation.** The peer verifies a revocation event row **when it reads it** — the record is rebuilt from the row, the row's key is checked against the record's content address, and the signature and the DID binding are checked — and a row that fails the check keeps the capability revoked while the attribution is withheld (Rule F5). The registry's `revocation_event` therefore answers with an **attribution** rather than with a record. Both of the registry's tables are declared `APPEND ONLY`, so the substrate refuses a replicated `DELETE`, `TRUNCATE` and `DROP` on them (Rule S8, RFC-0978's Rule R12). The registry's rows do **not** carry the substrate's `authority` column, and the amendment says why: a row refused by the substrate's gate never reaches the registry, so the capability would not be revoked at the peer at all. The tier table names the registry's tracker table, `registry_schema_version`, alongside the two registry tables. |
| 0.12 | 2026-12-04 | **The substrate now meets S1–S8, and the remaining work is named.** Rule S9's blocking condition was that the substrate meet S1–S8, and it now does: the requirement is stated in this repository as RFC-0978, and every one of its twenty-eight requirements is landed — proved in the tree by mission `0978`, whose thirty-one vectors are executed over a text-keyed table and a real adapter, none blocked. The fork's **own** RFC process has still not adopted the requirement as a fork-side document, and this programme cannot make that filing: the Stoolap-side documents live here and the fork receives code. So the condition S9 names is met on the side this repository owns, and the formality that remains is stated rather than assumed away. **Rule S10's state is corrected**: its note said the requirement was unmet and that the session's LSN tracker "exists but is never advanced", which is no longer true — the tracker advances on the LSN ack, and the substrate-side limbs of the requirement landed with R14 and R17 (the reader's watermark over the writer's keys, persisted across restarts). What is still unmet is the **cipherocto-side** limb: the per-peer tracker is in memory, and a peer therefore cannot say whether it is behind the writer's advertised watermark — which is what Rule F7 compares. That limb, and the staleness gate itself, are carried by mission `0977c`. §Implementation Phases records Phase 1's substrate condition as met and names the mission for Phase 4's remaining two items. **Rule S10's sentence is also told apart**: it names two numbers, and Rule F7 compares them — the peer's **tracked** hold of the writer, and the writer's **advertised** watermark, both in the writer's number space. The advertised one comes from the protocol's own fields; the tracked one is the reader's hold of the writer, which R14 and R17 landed and persist. |
| 0.13 | 2026-12-04 | **Amendment 6: the answer carries a verdict, and the gate's state is named.** Two independent reviews of the gate's design converged on three findings, and this amendment is what the model owes them. **Rule F7 could not be met on the path it names**: `lookup_active` returned an unmarked record, so a behind peer answered indistinguishably from an authoritative one, and an additive method that no caller calls is not compliance. `lookup_active` now returns a `LookupAnswer` — the record **and** a `Staleness` verdict — defined in §Data Structures, with `Unknown` and `NeverSeen` distinct because they require opposite behaviour. The change is a clean break under BLUEPRINT §Compatibility and is tree-only, because the pinned fork does not implement `HolderRegistry`; the wallet's verify path reads through `authoritative_record` and treats anything else as not active. **The gate adds state the model said did not exist**, so §Lifecycle Requirements now names it: a per-epoch advertisement record holding the value, the delivering peer and a retired-epoch floor. **The comparison is stated as not yet possible**, and the first cut says so rather than faking it: the advertisement is not in the writer's number space — the summary's watermark is this node's own file-LSN counter, a relay's `to_lsn` is the relay's own cut, and an empty holder echoes the requester's own number — and contiguity is not observable, because `held_writer_state` answers `is_contiguous && opening_is_attested` while nothing in the tree ever attests an opening. Until both are fixed a replicating node answers `Unknown` and a node that replicates nothing answers `NeverSeen`; nothing refuses, because no forge-proof refusal trigger exists and a trigger that fires on ordinary readers is worse than none. |

## Related RFCs

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel
- RFC-0862 (Networking): Writer Election and Bootstrap Integration — **not** the one this
  document means; the collision is Future Work F1
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope that carries
  peer-set membership
- RFC-0872 (Networking): Node Identity and Keys — the key a revocation is signed with
- RFC-0873 (Networking): DID String Forms — the signature-form DID a revocation names
- RFC-0957-A1 (Economics): Holder Registry and Catalog Storage — the registry
- RFC-0957-A2 (Economics): Revocation Authority and Revocation Convergence — the
  authority rules and the record

## Related Use Cases

- [Stoolap Data Sync via CipherOcto Network](../../../docs/use-cases/stoolap-data-sync-via-cipherocto-network.md)

## Appendices

### A. The row channel, end to end

| Stage                 | What happens                                                                                | What the peer can conclude                   |
| --------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------- |
| The writer revokes    | the authority check passes; the record is signed; the row is inserted                       | —                                            |
| The writer commits    | the row's post-image enters the WAL                                                         | —                                            |
| The WAL tail ships    | the peer receives the entry with the writer's LSN                                           | the entry is at the writer's LSN             |
| The peer applies      | the substrate installs the row at its primary key; the watermark advances (**Rule S1, S2**) | the row is present                           |
| The peer verifies     | the signature is checked over the content address                                           | who revoked, and whether that can be checked |
| The peer answers      | `lookup_active` reads the holder record and the revocation predicate                        | whether the capability is active             |
| The peer falls behind | the watermark lags the writer's advertised one                                              | it must not answer authoritatively           |

### B. What changed from v0.2, and why

| v0.2                                   | v0.3                                                          | why                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| -------------------------------------- | ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Two channels: the row and a notice     | One channel: the row                                          | the row channel is byte-agnostic; the signature rides inside the row                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| A tombstone row, insert-only           | An insert-only registry; the revocation is a signed event row | a peer-local tombstone and a writer tombstone alias under a row-id-addressed apply                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The notice applies the authority check | The writer applies it; the peer verifies the signature        | the peer cannot evaluate a delegation it does not hold, and the check needs a clock                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The peer set is a new artifact         | The sync session's configured peers                           | no second peer-set artifact, no second health check                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The tier is per table                  | The tier is per file                                          | the sync decision is per file; the table is the unit the file replicates                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| The substrate is assumed to work       | The substrate's requirements are stated and blocking          | the fork does not meet RFC-0862's existing contract, and the RFC now says so                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.14                                   | 2026-12-04                                                    | **An independent review of the landed first cut found two claims that were not true, and both are corrected here.** **Contiguity is observable now**, so v0.13's sentence saying it is not is struck: the adapter trait carries `held_writer_is_contiguous`, which asks contiguity alone, and the fork's engine answers it. What remains unmet is the number space, and only that. **"The first cut lands the mechanism and the wiring" overstated what exists.** Nothing constructs the freshness source in production, and no non-mock `DatabaseSyncAdapter` exists in the tree, so what landed is the mechanism and the **seam**. That is not an omission: the wallet's verify path treats every non-authoritative verdict as not active, and a replicating node answers `Unknown` for an **unbroken** hold because there is no admissible advertisement to compare against — so wiring the source today would deny every capability verification on that node, an authorization outage rather than a degradation. The gate therefore fails **open**: a registry built without a freshness source answers `Authoritative`, exactly as before. **"Nothing refuses" is scoped to the registry**, which never denies an answer; a caller that requires authority denies, and that is the caller's policy and not the gate's.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.15                                   | 2026-12-06                                                    | **Amendment 2's rows are re-cut, because RFC-0957-A2 reached Accepted and the set is now live.** The amendment set was written against A2 as it stood **before** A2's own eight-round adversarial review, and three rows had fallen behind the text that review produced. **The R8 row was CRITICAL:** it mandated that a peer "MUST verify the signature over the record's **canonical bytes**", while R6 signs the **content address** — so an implementer following this RFC alone would have rejected every genuine revocation, and the refusal would have looked exactly like a forgery. A2's round 1 found and fixed this inside A2; the row here still carried it. **The R16 row** mandated a rule conditional on R14, which A2's round 2 rejected as a form that "would make the rule vacuous the moment a composition root appeared"; it is now unconditional, and says that no node satisfies it today. **The AC4/AC5 row** said a plain holder record from a peer "is refused" where A2's model is "never applied **as a revocation**" — the same refusal-versus-no-op distinction A2's round 1 had already litigated — and AC4 now also carries A2's note that the idempotence half is a requirement and not a demonstrated property. §Dependencies records that A2 is Accepted, so Amendment 2 is live rather than void, and names the twelve rows across six sections it amends. **This is a correction of rows that had become wrong, not a change of design:** A2's rules govern, and this set now says so.                                                                                                                                                                                                                                                                                                                                                      |
| 0.17                                   | 2026-12-06                                                    | **Amendment 2's AC4/AC5 row carried a note that A2 has since answered.** The row said AC4 "additionally records that the idempotence half is a requirement and not a demonstrated property", which was true when v0.15 re-cut it and is false now: **AC4 and AC5 are both met.** The pinned engine reports a unique-index collision as a structured `UniqueConstraint`, `revoke()` matches it by variant and by index name, and each of AC4's three halves is carried by a named test; AC5's first half had no test in the tree at all until one was written and mutation-checked. The row now says so. **No rule of this RFC changes** — the amendment set still records what A2's text must read, and A2's rules govern.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.16                                   | 2026-12-06                                                    | **A review of the promotion commit found that v0.15's sweep had not reached everywhere, and v0.15's own row overstated what it did.** v0.15 said "All three now match A2's accepted text"; the three rows it named were correct, but **nine further sites still described the signed message as the record's canonical bytes**, and one of them is normative — **Rule P3**, which would have told an implementer to sign the address's input rather than the address. All nine now say **content address**, and P3 states that the canonical bytes are the address's input and not the signed message. **Four more Amendment 2 rows had fallen behind A2's post-review text** and are re-cut: **R7** named "Rules R1–R3" where A2's R4a makes an unevaluable branch refuse; **R14** said the row channel "is not implemented" where it **is** implemented at the substrate level and what is missing is a composition root; **R15** forbade bare holder records outright where A2 forbids them only **as a way of asserting a revocation**; and the **adversary-cases** row said a plain holder record from a peer "is refused outright" where A2's model is "never applied **as a revocation**". **The §7 row's heading** pointed at "What this amendment does not change" while A2 retitled that section "What this amendment changes, and what it leaves alone". **The re-cut R8 row was incomplete:** it carried the read-time check but omitted A2's explicit prohibition on verifying at apply time and dropping the row — the omission that matters, because a peer that dropped a non-verifying row would leave the capability **active**. **Two of this document's own version references were wrong** — a "v0.10" that was written when the re-cut landed in v0.15. **This is a correction of text that had become wrong, not a change of design.** A2's rules govern. |
