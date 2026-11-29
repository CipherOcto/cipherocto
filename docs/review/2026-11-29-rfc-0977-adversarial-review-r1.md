# RFC-0977 — Adversarial Review, Round 1

> **Date:** 2026-11-29. **Subject:** `rfcs/draft/networking/0977-the-propagation-model.md`
> (Draft v0.2). **Reviewers:** five independent lenses, read-only.
> **Outcome:** the RFC is **not** promotable as written. The two-channel core is
> withdrawn and the RFC is rewritten as v0.3 (one channel, an insert-only registry,
> and the substrate requirements stated as requirements).

## 1. How the review ran

Five lenses ran in parallel against the draft, each reading the RFC and the tree
independently and none reading the others' findings:

| Lens | Focus                                                                               | Report      |
| ---- | ----------------------------------------------------------------------------------- | ----------- |
| 1    | the safety claim — the tombstone, the convergence rules, the fork's apply semantics | 12 findings |
| 2    | the security surface — attribution, the peer set, the sovereignty rules             | 18 findings |
| 3    | the build — the pin, the feature, the layer direction, every factual claim          | 14 findings |
| 4    | house-rule conformance — the template, the amendment set, the missions              | 18 findings |
| 5    | the devil's advocate — is the model itself right                                    | 7 findings  |

Severity is BLUEPRINT's: CRITICAL (consensus-breaking, security vulnerability, or
spec violation) / HIGH / MEDIUM / LOW.

**Totals: 6 CRITICAL, 21 HIGH, 20 MEDIUM, 4 LOW.**

## 2. The findings that decided the outcome

### 2.1 CRITICAL — the two channels write the same fact through two different physical addressings

Lens 1, finding 1.

The fork applies a WAL entry by **physical row id**, not by primary key:

```rust
// fork: src/storage/mvcc/engine.rs:1001-1010
WALOperationType::Insert | WALOperationType::Update => {
    if let Ok(row_version) = deserialize_row_version(&entry.data) {
        if let Ok(store) = self.get_version_store(&entry.table_name.to_lowercase()) {
            store.apply_recovered_version(entry.row_id, row_version);   // row_id, not PK
        }
    }
}
```

`apply_recovered_version` (`version_store.rs:4618`) checks only _data equality_; anything
else falls through to `add_version` (`version_store.rs:664`), which **overwrites the
arena slot at that row id**. Row ids are a per-table, per-node counter starting at 1.

So the notice path's peer-local tombstone (row id 1) and the row channel's
writer-authored tombstone (the writer's row id 1, a _different capability_) alias. The
peer ends up holding the writer's capability A at row id 1 — **overwriting** the peer's
own tombstone for capability B. Two revocations are silently destroyed, on the normal
path, not on a stale replay.

Rule C4 ("one tombstone per revoked capability") is violated by construction, and the
tombstone's insert-only shape is irrelevant: the erase is a cross-key overwrite, not a
column reset.

**Consequence for the design.** This is not a detail the RFC can fix by choosing a
table name. The model of "two channels writing one fact into one table" requires the
substrate to address rows by key, and the substrate does not.

### 2.2 CRITICAL — the row channel's completeness measure does not exist

Lens 1, finding 2; lens 3, finding 7.

- The peer has **no LSN guard**: `apply_wal_entry` (`engine.rs:880`) never compares the
  entry's LSN to a watermark, and `apply_recovered_version` never compares versions.
  An **older** post-image applied after a newer one wins.
- The trait's contract — _"MUST be idempotent: replaying the same entry twice is a
  no-op … MUST NOT advance the LSN counter on replay"_ (`octo-sync/src/adapter.rs:119`)
  — is **not achievable** with this fork: `apply_wal_entry_relay` re-appends the entry
  into the peer's own WAL with a **fresh local LSN**
  (`engine.rs:3515`, `wal_manager.rs:1304`).
- The peer's LSN is therefore a **local counter**, unrelated to the writer's. Rule P2
  ("a peer that has applied the writer's WAL entries up to LSN `W` holds the writer's
  state at `W`") and Rule W4 (the LSN watermark as the completeness measure) are **not
  expressible**: the two `W`s are different number spaces.
- The reader's only deduplication is an in-memory byte-hash cache
  (`octo-sync/src/session.rs:244-270`); `LsnTracker` is never consulted by the apply
  path, and the cache is lost on restart.

### 2.3 CRITICAL — Rule N3 and Rule N5 contradict each other

Lens 1 finding 3, lens 2 finding F9.

- Rule N3: the notice applies the tombstone **before** the row channel delivers the row.
- Rule N5: _"A notice for a capability the peer does not hold is refused: the peer
  writes no holder row **and no tombstone**."_

In the ordering N3 exists for, the peer does not hold the row — so N5 refuses, no
tombstone is written, and the notice must be retried after the row lands. The RFC's
entire safety story is a proof about an ordering its own rules forbid, and the notice
channel's only benefit (latency) is gutted.

### 2.4 CRITICAL — Rule W6 contradicts RFC-0957-A2's Rule R8 while §Status says R8 stands

Lens 2, finding F1.

RFC-0957-A2's R8: _"The authority check is the **same** check on both paths, so a
revocation that could not have been made locally cannot arrive from a peer."_

RFC-0977's W6 exempts the row path from the per-revocation authority check, and
§Status declares R8 unamended. The same revocation can therefore be **refused on one
channel and accepted on the other**, so Goals G3 and Rule C1 do not hold — and the RFC
is self-contradictory on the exact property it exists to protect.

### 2.5 CRITICAL — the tier rule is violated by the RFC's own subject store

Lens 2, findings F4 and F5; lens 4, finding 2.

The holder registry is not in a file of its own. `StoolapHolderRegistry::open_in_memory`
opens one database and runs `quota_router_storage::migrations::apply_pending`
(`crates/octo-ident-storage/src/holder_registry.rs:130-133`), and that catalog is
**one file's worth of 23 migrations** (`crates/quota-router-storage/src/migrations.rs:100-134`),
including:

- `outbox.payload BLOB` — typed `canonical_ser(MarketDeliveryEnvelope)`, which carries
  `bearer: BearerCapsule` and `capability_token: String`
  (`crates/octo-wallet/src/capability/market_delivery.rs:142-150`);
- `litellm_users.email`, `scim_users.email / given_name / family_name / display_name`
  — personal data (`migrations/v018__litellm_scim_persistence.sql`).

Because the WAL is table-agnostic (the RFC's own correct diagnosis), opening that file
with the sync replicates **all of it**. Rule T2 says a synced database holds no secret;
Rule T4 and the tier table say that file is opened with the sync. **The RFC's subject
store violates the RFC's hard rule**, and the tier is stated per table while the
decision is per file — which is how the violation slipped in.

### 2.6 CRITICAL — the notice's authority check is not performable by a peer, and is not deterministic

Lens 2, findings F2 and F3.

- N6 requires the peer to decide "holder, issuer, or a delegate with a **live** caveat".
  The holder row has **no issuer column** (`migrations/v005__create_holder_registry.sql`),
  `ask_id` is nullable, the registry has **no lookup by holder DID**
  (`crates/octo-cap-macaroon/src/holder_registry.rs:35-50`), and the notice carries **no
  delegation evidence** — the delegator's caveats live in a row the peer may not hold.
  The peer can evaluate only the holder branch. TV-0977-6 is untestable as written.
- The live-caveat branch needs a **wall clock**, which the RFC's own Determinism
  Requirements forbid ("No wall clock appears in the state machine") and which makes the
  apply **Class A**-incompatible. The same genuine notice is applied at one peer and
  refused at another, purely on arrival time.

### 2.7 CRITICAL — the two-channel model is unnecessary: the row channel is byte-agnostic

Lens 5, §1.

`StoolapAdapter::read_wal_range` returns `Vec<Vec<u8>>` with **no table filter and no
payload interpretation** (fork `src/sync_adapter.rs:202-213`); the WAL entry carries the
row's post-image (`engine.rs:1001-1010`). **A signed revocation record stored as the
content of a registry row travels the row channel unchanged, with its signature
intact.**

Everything the RFC credits to the notice channel — attribution, authority, the signed
bytes — is a property of _what the bytes contain_, not of _which channel carries them_.
The one thing the notice channel buys is delivery **before the writer commits the row**
(Rule N3), and the RFC's own performance table shows that upside is inverted: row
convergence ≤ 5 s against notice convergence ≤ 30 s, with the WAL tail's own budget at
50 ms / 200 ms p99 (`missions/archived/0862a-wal-tail-streamer.md:71-72`).

The tree's principle against parallel abstractions applies with full force: the notice
channel is a second way for a fact to reach a peer, with no completeness measure and
its own health-check system, nobody watching.

### 2.8 HIGH — the substrate requirements are the binding constraint, and the RFC names none of them

Lens 1, findings 4–6; lens 5, §4.

| Substrate defect                                                                 | Evidence                                                                                       | Consequence                                                                                              |
| -------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| A missing table is **silently dropped**, and the peer still advances its LSN     | `engine.rs:1004-1008` discards the `TableNotFound` error                                       | a peer without the tombstone table loses every revocation and believes it is caught up — fail-open       |
| `CreateTable` **replaces** the peer's version store                              | `engine.rs:885-908` (`stores.insert(table_name, version_store)`)                               | the peer's locally applied rows in that table are **wiped**                                              |
| No reader-side snapshot install exists                                           | the trait has no apply-snapshot method; the fork's `apply_snapshot` does not exist             | a peer that missed the WAL window **cannot** catch up                                                    |
| Snapshots are **per table**, with no common cut                                  | `create_snapshot_for_table` → `pm.create_checkpoint(vec![])` per table (`engine.rs:3581-3671`) | a revocation committed between two tables' snapshots is missed                                           |
| The advertised watermark is the writer's **current** LSN, not the snapshot's cut | `octo-sync/src/segment.rs:177-186`                                                             | the peer is told it is at the head while holding an older cut — the missing window is never re-requested |
| "Insert-only" is a comment, not a rule                                           | `Delete`/`TruncateTable`/`DropTable` are all propagated (`engine.rs:1011`, `:1050`, `:910`)    | a delete of a tombstone clears it at every peer                                                          |

RFC-0862 **already specifies** the contract the fork violates ("MUST be idempotent …
MUST NOT advance the LSN counter on replay", `E_SYNC_SCHEMA_DRIFT`). The fork does not
meet it, and nothing in the tree tracks the gap.

## 3. The conformance findings (lens 4)

1. **The amendment set is incomplete (CRITICAL).** RFC-0957-A1 (Accepted) _rules_ are
   changed, not merely its artifact: the `HolderRecord` struct (`0957-a1:209`), the
   trait contract (`:300-307`), the DDL, the **lifecycle table** (`:686-696`, whose
   `Revoked --> [*] gossip GC after 30 days` Rule L1 deletes), the RFC-0008 class row
   (`:732`), the role table (`:675-676`) and **TV14** (`:1224-1229`). RFC-0957-A2 §5 AC1
   ("B's record carries the revocation") also breaks. RFC-0977 claimed "no other RFC is
   amended".
2. **The replacement text is a paraphrase, not a rule (CRITICAL).** The amendment to
   R14–R16 drops R14's three requirements (the fan-out must exist, must be measured, and
   while unimplemented the stub "MUST say so in a way that cannot be read as done"), and
   gives **R16 no replacement at all**. RFC-0862's §Key Files has no such line to
   replace — it says `octo-sync` is excluded from the workspace, which is now false.
3. **Missions were filed in the wrong directory (HIGH).** BLUEPRINT's mission state
   table: `Open` = "RFC Accepted, no claimant"; `Deferred` = "upstream blocker (RFC
   pending)". These three are the only missions in `missions/open/` blocked on a draft.
   Two precedents exist in `missions/deferred/`.
4. **Prerequisite alignment fails (HIGH).** The RFC _Requires_ RFC-0871, which no
   mission lists; mission `0977a` _requires_ RFC-0957-A2, which the RFC lists as
   **Optional**.
5. **RFC references carry status and version qualifiers (HIGH).** Seven instances,
   against `CLAUDE.md` §RFC Reference Conventions ("use only the number"). The missions
   also pin a stale RFC version.
6. **Four documents carry the number 0862**, not two — including the draft spend-ledger
   RFC, which owns the `spend_ledger` table the tier table rules on.
7. **Template gaps (MEDIUM).** No `## Authors` / `## Maintainers`; no "Categories to
   Audit"; the 5-Question Adversary Test is prose, not the required **decision table**;
   no Severity Classification or Multi-Round Review section; no Token Economics
   Reference heading; no forward-engineering guidance in §Compatibility.
8. **No payload kind is allocated (HIGH)** for the notice, while the RFC claims it needs
   none — RFC-0871 requires a `PayloadKindId` UUID per message type.
9. **Type Coverage is incomplete and self-contradictory (MEDIUM).** `PeerEndpoint`
   appears in no mission's table while both claim "no RFC type is unaccounted for";
   `SyncPeerSet`/`SyncPeer` are claimed by two missions.
10. **"The eight lint gates pass" is not checkable (MEDIUM).** No document defines that
    set.

## 4. What the review verified as sound

These claims were attacked and held. They are the RFC's accuracy record, and they
survive into v0.3.

- _"A reader's apply path applies whole rows and does not re-run the writer's
  `WHERE` clause"_ — **true**. The guard lives in the writer's SQL
  (`crates/octo-ident-storage/src/holder_registry.rs:318-320`) and is never re-evaluated
  on the reader. The diagnosis of why a mutable column is dangerous is correct.
- _"The WAL is table-agnostic"_ — **true**. `read_wal_range` has no table parameter, and
  the subscribed-table list is "only used for subscription / event filtering"
  (`crates/quota-router-storage/src/sync.rs:1-21`). The sovereignty argument is sound.
- _"A WAL entry carries no signature and no authority"_ — **true**. The apply path
  validates magic, version, header size, length and CRC32. Nothing attests _who_ wrote
  a row.
- _"The trait's table lists eight methods; the trait has nine"_ — **true**
  (`octo-sync/src/adapter.rs:56-67` against `:195`), and the same miscount is in
  RFC-0862 (`:750`).
- _"The only implementation of the trait in the workspace is `MockAdapter`"_ — **true**.
- _"Every construction of a `SyncSessionManager` in the workspace is inside
  `#[cfg(test)]`"_ — **true**.
- _"The `sync_peers` stub returns `Ok(())` and names a completed mission"_ — **true**
  (`crates/octo-ident-storage/src/holder_registry.rs:326-330`; mission 0959-c is closed).
- _"The tree has no privacy-level type"_ — **true**; the deferred mission's own words.
- _The tier assignments for the session stores_ — **true**: the Matrix store holds
  `access_token`/`refresh_token`, the Telegram session a 256-byte `auth_key`, the
  WhatsApp file the noise, identity and advanced-secret keys and message secrets.
- _`outbox.payload` really is a credential_ — **true**, and the crate's own `Debug`
  already redacts it as such.
- _"A WAL entry is the only thing that crosses"_ — **true**, and it is the fact that
  makes the one-channel model possible.

## 5. The decisions this round took

1. **The two-channel model is withdrawn.** The notice channel is deleted; the row
   channel carries the state **and** the authority, because the row channel carries
   opaque bytes.
2. **The tombstone becomes a signed, content-addressed revocation event row**, and the
   registry becomes insert-only. The replay-safety property is re-derived: it comes
   from **content invariance** — a replayed post-image is byte-identical to what is
   there — not from "insert-only-ness", which is a property of the writer's SQL and not
   of the reader's apply.
3. **The substrate requirements are stated as requirements**, in the RFC, on the fork:
   key-addressed apply, LSN guard, content idempotency, PK conflict handling,
   non-destructive `CreateTable`, a schema-drift error, and a reader-side snapshot
   install with a common cross-table cut. The fork's compliance is a **prerequisite**,
   recorded as such and not assumed.
4. **The tier rules stay**, restated at file granularity, with the registry split into
   a credential-free file and the lint inverted into an allowlist of tables permitted in
   a synced file — a check that is implementable today, without the classification type
   the tree does not have.
5. **The authority rule is one rule, at one place.** The writer is the authority for
   every propagated fact; the peer authenticates the writer and verifies the embedded
   signature for attribution. RFC-0957-A2's R8 is amended to match.
6. **The amendment set is re-cut**: RFC-0957-A1 (artifact, trait, DDL, lifecycle, class
   row, TV14), RFC-0957-A2 (§3.4 R11, §3.5 R14–R16, §5 AC1, R8) and RFC-0862 (the
   trait count, the workspace statement, the substrate requirements).
7. **The missions move to `missions/deferred/`**, their prerequisites are aligned with
   the RFC's Requires, and the lint criterion names the scripts.

## 6. What round 2 must check

- That v0.3's single channel really carries the attribution (the signature is inside
  the row, and the peer's verification is a pure function of the row).
- That the convergence property is stated over the ordering that now exists — the row
  channel is the only path, so "convergence" is the substrate's LSN watermark, and the
  RFC must say what it owes the substrate.
- That no rule still depends on the notice channel, on a peer-local write, or on a
  second peer set.
- That the amendment set is complete and every replacement is in MUST form.
- That the missions' acceptance criteria are checkable and that the fork's compliance
  is a stated prerequisite rather than an assumption.
