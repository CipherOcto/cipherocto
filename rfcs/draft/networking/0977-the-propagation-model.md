# RFC-0977 (Networking): The Propagation Model — the row carries the state, the notice carries the authority

> **Status:** **Draft (v0.2)** (2026-11-29). This document states the model that
> answers a question two drafts in two repositories answered differently: **where does a
> revocation cross a node boundary, and what does the receiving node believe when it
> arrives?** It specifies the model, not the wiring; the wiring lands with the missions
> named in §Implementation Phases.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

**Draft (v0.2) — 2026-11-29.** This RFC is a **draft** because it is a design decision, and
because two of the documents it sits between are themselves drafts: RFC-0957-A2 (the
revocation authority and convergence amendment) has never been reviewed, and the
propagation model here changes what its §3.5 means.

**v0.2 adds the data-sovereignty rule** — the tier that decides whether a database is
opened with the sync at all. It was added because the propagation model has a security
consequence the first draft left implicit: the WAL is table-agnostic, so opening a
database with the sync replicates **every row of every table in that file**, and the tree
holds stores whose rows are credentials. Rules T1–T6 state the tier, and the amendment
set below is **unchanged** — v0.2 amends nothing new.

On acceptance, this RFC makes **two amendments**, and no other document is amended:

| amended document                                                       | what is amended                                                         | the replacement                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------------------------------------------------------------------- | ----------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0957-A2 §3.5, Rules R14, R15 and R16                               | the fan-out is described as _the_ sync                                  | _The fan-out is the **notice channel** of a two-channel propagation model: it carries the signed notice of a revocation, never a row. The **row channel** carries the committed row and is the only channel that guarantees completeness. The two channels converge on one state: a peer that has applied both holds the state it would hold from the row channel alone (RFC-0977 §Specification, Rules P4, C1–C3)._ |
| RFC-0862 (Networking): Stoolap Data Sync Protocol §Key Files to Modify | the fork's `sync` feature is enabled by a package outside the workspace | _The fork's `sync` feature is enabled by **the crate that owns the binding** — `crates/octo-sync-binding` — and by nothing else. The Layer A storage substrate does not decide whether the sync is wanted; the Layer D binding crate does, and Cargo's feature unification makes that choice the build's choice (RFC-0977 Rule B2)._                                                                                 |

**No other RFC is amended.** RFC-0957-A1 is **not** amended: it defines the holder
registry and the revocation mechanism, and this RFC keeps both — though it changes the
registry's **storage shape**, which is a change to RFC-0957-A1's artifact and not to its
rules, and it is stated in §Implementation Phases as a **clean break** rather than as an
amendment. RFC-0862's **wire** is not amended: the row channel is RFC-0862's protocol as
it stands. RFC-0871 is **not** amended: the notice travels in the envelope RFC-0871
defines. RFC-0957-A2's §3.1–§3.4 (the authority rules, the record, the caveat, the apply
path) are **not** amended: they stand.

Where this document and RFC-0957-A2 differ, this document governs **the propagation
model** and RFC-0957-A2 governs **the authority**.

## Summary

A fact that must cross a node boundary in CipherOcto crosses it by one of **two
channels**, and there is no third. The **row channel** carries the committed row — the
WAL entry, the snapshot segment — and it is the only channel that guarantees
completeness: a peer that has applied the writer's WAL up to an LSN holds the writer's
state. The **notice channel** carries a signed notice of that row, and it is the only
channel that carries **who** did it and **under what authority**: a WAL entry attests
only that the writer wrote it.

The two channels are not two truths, because they are constrained to converge: a peer
that has applied both holds exactly the state it would hold from the row channel alone.
That convergence is not free — it requires the revocation to be stored as a **tombstone**
rather than as a mutable column, because the row channel applies whole rows, and a row
that carries "not revoked" would otherwise clear a revocation that the notice channel
had already applied. The tombstone is the mechanism that makes the two-channel model
safe, and it is the design's central requirement.

The model also fixes what the tree gets wrong today: the holder registry's peer sync is
a stub that returns `Ok(())` and names a completed mission as its owner; the fork's
`sync` feature — the one that provides the only production `DatabaseSyncAdapter` — is
enabled in exactly one manifest in the tree, and that package is excluded from the
workspace; and the build carries **two** `stoolap` packages, the same commit under two
URLs, so an adapter built over one copy cannot be handed a ledger built over the other.

And it answers the question the data-sovereignty vocabulary asks: **which database is
opened with the sync at all?** A ledger needs some of its data replicated — the
revocation tombstone, the holder record, the audit trail — or it cannot verify, refuse a
revoked capability, or be audited. Other data must never be replicated at all: a private
key, a session token, a message body. The tree documents that vocabulary and implements
none of it, and the WAL is table-agnostic, so opening a database with the sync replicates
**every row of every table in that file**. The tier therefore decides the open, and a
synced database holds no secret.

## Dependencies

**Requires:**

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel: the WAL tail, the
  snapshot segments, the LSN order, the `DatabaseSyncAdapter` trait.
- RFC-0957-A1 (Economics): Holder Registry + Catalog Storage — the registry, the
  `HolderRecord`, the `revoke` mechanism and `lookup_active` this model propagates.
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope a notice
  travels in.

**Optional:**

- RFC-0957-A2 (Economics) — the draft whose §3.5 this RFC supersedes on acceptance. It
  is a Draft, and this RFC assumes it reaches Accepted; if it does not, this RFC's notice
  channel is the authority on its own.
- RFC-0852 (Networking): Deterministic Gossip Protocol — the transport the notice rides.
- RFC-0873 (Networking): DID String Forms — the signature-form DID a notice names as its
  revoker.

> **A note on the number 0862.** Two Accepted RFCs carry it: the data-sync protocol named
> above, and the writer-election bootstrap. A bare reference to "RFC-0862" is therefore
> ambiguous, and RFC-0957-A2's own dependency list resolves it to the **writer-election**
> document — which is the wrong one, since the data-sync document is the one that has the
> peer set and the sync. This document names the title wherever the number alone would be
> ambiguous, and records the collision itself as Future Work F1. The tree's convention —
> a reference carries the number alone — is not broken by the collision; the collision is
> the defect, and it is the tree's to fix.

## Design Goals

| Goal | Target                                                | Metric                                                            |
| ---- | ----------------------------------------------------- | ----------------------------------------------------------------- |
| G1   | A revocation on node A reaches node B                 | convergence across N peers in ≤ 30s (RFC-0957-A1's G4 metric)     |
| G2   | Every revocation a peer applies is attributable       | the peer names the revoker and the authority, and can check it    |
| G3   | The two channels never disagree                       | the state after both equals the state after the row channel alone |
| G4   | The notice channel is never required for completeness | a peer that missed every notice still converges via the WAL       |
| G5   | The apply path stays fail-closed                      | a stale, forged or duplicate revocation is refused                |
| G6   | The build carries exactly one `stoolap` package       | one `stoolap` in `Cargo.lock`                                     |
| G7   | The revocation is a tombstone                         | no write path can set a revocation back to "not revoked"          |
| G8   | A synced database holds no secret                     | no replicated row carries secret material                         |
| G9   | Every store's tier is stated                          | no store is replicated or local without saying which it is        |

## Motivation

### 1. The question is asked from outside

The wallet tree's spec — _"a revocation must reach the peers"_ — asks what node B sees
when node A revokes a capability. The substrate's answer, in draft form, is a fan-out of
signed records. The wallet's own survey of the substrate answers the same question at a
different seam: the WAL carries the row natively, and the record-level surfaces should be
retired.

Both answers are plausible. They cannot both be the answer, because each makes the
other's plumbing unnecessary — and because the tree's own principles call out parallel
abstractions as a defect.

### 2. The two answers are not equally good, and the difference is not about the build

The row channel is table-agnostic: it carries any row mutation, and it carries
completeness (an LSN watermark, and a snapshot for a peer that missed the window). The
notice channel is record-shaped: it carries one kind of fact, and it carries **evidence**
— a signature, and therefore the authority under which the revocation was made.

The second half of that sentence is the reason this RFC takes both channels rather than
one. A WAL entry says _"the writer wrote this row"_. It does not say _who_ revoked the
capability, and it cannot: a row carries no signature. The notice channel is the only
channel that can answer that question, and RFC-0957-A2's authority rules are built on it
(R1–R3 say who may revoke; R7 says a peer verifies the signature before it applies).

So the two channels carry **different things**: the row carries the _state_, the notice
carries the _authority_. That is not a parallel abstraction — it is a layering, and it
is the same shape as the tree's rule that a proof and a payload travel separately.

### 3. What is compiled today, and what is not

The row channel is **compiled**: `octo-sync` is a workspace member, the
`DatabaseSyncAdapter` trait is there, the session manager, the segment indexer and the
WAL-tail streamer are there, and the consumer in `crates/octo-network/src/sync` is
generic over `Arc<dyn DatabaseSyncAdapter>`. The **only** implementation of that trait
in the tree is `MockAdapter`, in `octo-sync/src/test_util.rs`.

The binding is missing for three separate reasons, and each is a different kind of work:

1. **The feature is off.** The fork's `sync` feature — the one that provides
   `StoolapAdapter` — is enabled in exactly one manifest in the tree, and that package
   (`sync-e2e-tests/stoolap-node`) is in the workspace's `exclude` list.
2. **The build has two `stoolap` packages.** Same commit, two GitHub URLs, and Cargo
   treats two source URLs as two packages. The revocation ledger's `MVCCEngine` belongs
   to the rev-pinned copy; an adapter built over the branch-pinned copy could not be
   handed that ledger — the types do not meet.
3. **The registry is not a database that can be synced.** `HolderRegistry` has exactly one
   constructor, `open_in_memory`. An in-memory instance has no WAL to stream and no
   snapshot to catch up from.

The workspace's `[patch."https://github.com/CipherOcto/cipherocto"]` already redirects
the fork's git dependency on `octo-sync` to the workspace path. That patch exists so
that the fork's adapter and the substrate's consumer share **one** `octo-sync` and
therefore one trait. It is installed and dormant: nothing enables the feature that would
activate it.

### 4. Why two channels are not two truths — and where that could go wrong

The obvious objection to two channels is that a peer could end up holding two different
answers. The model forecloses it with one structural requirement and one algebraic one:

- **Structural (G7).** The revocation is a **tombstone**: an insert-only row, never a
  mutable column. A stale row that says "not revoked" cannot clear a tombstone, because
  it does not carry one. This matters _today_: `revoke` updates the `revoked_at_millis_unix`
  column with a `WHERE … IS NULL` guard. That guard protects the **writer's** statement.
  It does not protect a **reader's** apply path, which applies whole rows and does not
  re-run the writer's `WHERE` clause.
- **Algebraic (G3).** Applying the notice and then the row, or the row and then the
  notice, yields the state the row alone yields.

Without the tombstone, the two-channel model is unsafe: the notice applies the
revocation, and then the row channel delivers the pre-revocation row and clears it. That
is the failure this RFC exists to prevent.

## Roles and Authorities

| Role            | Identifier                                  | Authority Scope                        | Lifecycle                                                     | Source/Ref                              |
| --------------- | ------------------------------------------- | -------------------------------------- | ------------------------------------------------------------- | --------------------------------------- |
| Registry writer | the node holding the registry's writer role | write (registry rows), relay (notices) | stateless per node; the writer is designated by configuration | RFC-0862 §Roles and Authorities         |
| Registry peer   | a member of the registry's peer set         | read (registry rows), apply (notices)  | stateless per node; membership is configured                  | RFC-0977 §Specification, Rule S1        |
| Revoker         | the holder, the issuer, or a delegate       | revoke (one capability)                | stateless                                                     | RFC-0957-A2 §Specification, Rules R1–R3 |
| Notice relay    | the registry writer                         | relay (signed notices, unaltered)      | stateless                                                     | RFC-0977 Rule N2                        |

**The writer is trusted by configuration, not by election.** RFC-0862's trust model says
so, and this RFC does not change it. The peer's view of the writer is the mission key
(RFC-0862 §Algorithms, the identity and trust subsection): a peer that cannot authenticate
the writer is not served.

### Role/Authority Coverage Table

| Role            | Identifier                 | Authority Scope | Lifecycle                                       | Source/Ref                      |
| --------------- | -------------------------- | --------------- | ----------------------------------------------- | ------------------------------- |
| Registry writer | `SyncNodeId` (RFC-0862)    | write, relay    | stateless per node; designated by configuration | RFC-0862 §Roles and Authorities |
| Registry peer   | `SyncPeerId` (RFC-0862)    | read, apply     | stateless per node; membership is configured    | RFC-0977 Rule S1                |
| Revoker         | `WireDid` (signature form) | revoke one      | stateless; a delegation expires with its caveat | RFC-0957-A2 Rules R1–R3, R9     |
| Notice relay    | the writer                 | relay           | stateless; the relay is the writer              | RFC-0977 Rule N2                |

**Out-of-scope roles.** The wallet node's own operation (which calls the sync it owns) is
RFC-0957-A2's Rule R16 and is not restated here. The peer **discovery** mechanism is out
of scope: RFC-0862's peer set is configured, and this RFC keeps it configured — see
§Implicit Assumptions Audit, the configuration row.

## Specification

### System Architecture

```mermaid
graph LR
    subgraph Writer["The writer node"]
        R["Holder registry<br/>(Stoolap, file-backed)"]
        W["WAL"]
        S["Revoke handler"]
        N["Notice fan-out"]
        R --> W
        S --> R
        S --> N
    end

    subgraph Peer["A peer node"]
        R2["Holder registry<br/>(Stoolap, file-backed)"]
        T["Tombstone table"]
        A["Notice apply"]
        W2["WAL apply"]
        R2 --> T
        A --> T
        W2 --> R2
    end

    W -- "row channel:<br/>WAL entries, snapshot segments" --> W2
    N -- "notice channel:<br/>signed RevocationRecord" --> A
```

The two channels converge on the **tombstone table**: the row channel's revocation row
and the notice channel's revocation record produce the same tombstone, and the peer that
holds both holds one state.

### The two channels

**Rule P1 (two channels, and no third).** A fact that crosses a node boundary crosses it
by the **row channel** or by the **notice channel**. A third mechanism — a bespoke
per-fact sync — is not introduced, and an existing artifact that would be one is retired
by the missions in §Implementation Phases.

**Rule P2 (the row channel is the completeness channel).** The row channel is the only
channel that guarantees completeness. After a peer has applied the writer's WAL entries
up to LSN `W`, the peer's registry state equals the writer's registry state at LSN `W`,
for every table the sync carries. The notice channel never carries this guarantee.

**Rule P3 (the notice channel is the attribution channel).** The notice channel carries
the signed notice of a committed fact: the revoker's signature, and therefore the
authority under which the fact was made. A row delivered by the row channel attests only
that the writer wrote it — a WAL entry carries no signature and no authority.

**Rule P4 (one state, two carriers).** For every fact `f` that both channels carry, the
state a peer holds after applying both equals the state it holds after applying the row
channel alone. This is stated as the convergence rules C1–C3, and it is the property
that makes this a layering rather than a pair of truths.

**Rule P5 (the notice never clears).** A notice never clears a revocation, and never
clears any other tombstone. This is RFC-0957-A2's Rule R12 and Rule R13, restated
because the row channel gives a second path by which a stale copy could arrive.

**Rule P6 (the notice is not a row).** The notice channel carries `RevocationRecord`s —
signed and attributable — and never bare `HolderRecord`s, which carry neither a signature
nor an authority. This is RFC-0957-A2's Rule R15, restated for the same reason.

### What is in scope, and what is not

**Rule D1 (the capability revocation is in scope).** The fact this model propagates is
the revocation of a capability in the holder registry, keyed by `cap_root_hash`. The
registry's database is the substrate's ledger: the same storage, the same determinism,
the same sync.

**Rule D2 (the session-token revocation is a different artifact).** The revocation store
in `crates/octo-runtime-revocation-store` revokes an **attach token**, keyed by
`session_id`. It is a different table in a different crate, and it is **out of scope**
here. Its cross-process test proves that two processes sharing one ledger file see each
other's writes — which is a shared filesystem, not a node-to-node sync. It is named here
because it is the tree's only existing example of a **file-backed** ledger, and the
registry's storage is to be shaped like it.

**Rule D3 (the model is generic; this RFC binds one fact).** The two-channel model is
stated for facts in general, and this RFC specifies it for the capability revocation,
which is the fact the wallet tree asks about. A second fact is a second application of
the same rules, not a second model.

### The row channel

**Rule W1 (the registry is a synced, file-backed database).** The holder registry MUST be
backed by a **file-backed** Stoolap database opened with the sync enabled, and its
revocation rows MUST be rows of a table the WAL carries. A registry opened in memory has
no WAL and no snapshot: it is a **cache**, and it MUST say so — an in-memory registry
MUST NOT be described as a propagating registry.

**Rule W2 (the tombstone).** A revocation MUST be stored as a **tombstone**: an
insert-only row, keyed by `cap_root_hash`, in its own table. The revocation MUST NOT be
a mutable column on the holder row. The holder row's `revoked_at_millis_unix` column is
**retired** — deleted in the same change that introduces the tombstone table.

> **Why this is the load-bearing rule.** `revoke` today updates the `revoked_at_millis_unix`
> column under a `WHERE … IS NULL` guard. That guard is in the **writer's** statement. A
> **reader's** apply path applies whole rows and does not re-run the writer's `WHERE`
> clause, so a row that arrives late — carrying `revoked_at_millis_unix = NULL` — would
> clear a revocation. Under the notice channel, the revocation is applied first and
> cleared second: the notice applies the tombstone, the row channel then delivers the
> pre-revocation row, and the tombstone is gone. An insert-only row cannot be cleared by
> a row that does not carry one, so the tombstone is what makes Rule P4 true.

**Rule W3 (one writer).** The registry has one writer. The writer is the only node that
may write registry rows; the peers are readers. This is RFC-0862's single-leader model,
applied to the registry — and it is the assumption RFC-0862's reader-untrusted trust model
rests on.

**Rule W4 (completeness is the LSN watermark).** A peer's completeness is measured by its
LSN watermark against the writer's. A peer that has acknowledged LSN `W` holds the
writer's state at `W`.

**Rule W5 (catch-up).** A peer that missed a WAL window catches up by requesting the
missing LSN range; a peer that missed beyond the WAL's retention catches up by a snapshot
segment. Both paths apply rows, and both are subject to Rule W2: a catch-up that delivers
a pre-revocation row cannot clear a tombstone.

**Rule W6 (the writer is the authority on the row path).** A revocation delivered by the
row channel is applied as **the writer's** revocation, on the strength of the writer's
authentication (the mission key). The per-revocation authority check — RFC-0957-A2's
Rules R1–R3 — runs on the **notice** path, where the evidence for it travels. A
revocation that is not the writer's own MUST NOT enter by the row channel.

### The notice channel

**Rule N1 (the notice is the signed record).** A notice is a `RevocationRecord` — the
type, the canonical bytes and the signature of RFC-0957-A2's Rules R5–R6.

**Rule N2 (the relay is the writer, and it relays unaltered).** The writer relays the
notice to the peer set. The relay MUST NOT alter the signed bytes, and a peer MUST
verify the signature under the DID the record names before it applies anything. The
relay is not the authority: the revoker is.

**Rule N3 (the notice applies early).** A peer that holds the capability's holder row
and receives a valid notice writes the tombstone **before** the row channel delivers the
row. This is the latency the notice channel exists for, and it is the only thing the
notice channel buys.

**Rule N4 (the notice is idempotent and order-independent).** Applying the same notice
twice leaves one tombstone. Applying the notice before the row and the row before the
notice leave the same state. The peer MUST NOT report an error for a notice it has
already applied — the notice path's idempotence is a property of the tombstone, not of
the apply's error handling.

**Rule N5 (the notice never creates a record).** A notice for a capability the peer does
not hold is refused: the peer writes no holder row and no tombstone. This is RFC-0957-A2's
Rule R11, and it is what keeps the notice channel from becoming a way to invent rows.

**Rule N6 (the authority check runs on the notice path).** A notice whose revoker is
neither the holder, nor the issuer, nor a delegate with a live caveat is refused, and the
capability stays active at the peer. This is RFC-0957-A2's Rules R7 and R8.

### The peer set

**Rule S1 (the peer set is configured, and it is named).** The registry's peer set is
**configured**, not discovered: the writer serves a set of peers the operator names.
RFC-0862 names no peer-set type, and RFC-0957-A2 refers to "RFC-0862's peer set" — which
does not exist under that name. This RFC names the artifact: a `SyncPeerSet`, holding
the peers a writer serves, each entry a peer identifier and its endpoint, bound to the
registry's mission.

**Rule S2 (a peer in the set can read the registry).** Membership in the peer set is a
grant of read access to the registry. It is therefore a configuration item, not an
advertisement item: **an unauthenticated advertisement MUST NOT be able to add a peer to
the set**, and a peer that cannot authenticate against the mission key is not served.

**Rule S3 (the peer set is per-registry).** The peer set is bound to one registry and one
mission. Two registries do not share a peer set, and a peer in one registry's set is not
served by another's writer.

### The build

**Rule B1 (one `stoolap`).** The build MUST carry exactly **one** `stoolap` package. The
tree currently carries two — the same commit under two GitHub URLs — and Cargo treats two
source URLs as two packages, so the two `stoolap::Database` types do not meet. This is a
prerequisite for the binding and it is independent of every other rule in this RFC: an
adapter built over one copy cannot be handed a ledger built over the other.

**Rule B2 (the feature is owned by the binding crate).** The fork's `sync` feature MUST
be enabled by **the crate that owns the binding** — `crates/octo-sync-binding` — and by
nothing else. Cargo unifies features across a build, so the enabling crate's choice is
the build's choice: a one-way door in the dependency graph, opened deliberately, in the
crate that owns the sync. The Layer A storage substrate does not decide whether the sync
is wanted.

**Rule B3 (the trait is ours and it stays open).** The `DatabaseSyncAdapter` trait lives
in `octo-sync`; the implementation lives in the Stoolap fork. The workspace's
`[patch."https://github.com/CipherOcto/cipherocto"]` is what makes them one crate and
therefore one trait. The trait MUST NOT be sealed: an open trait with a registry of
implementations is the tree's extension pattern, and sealing it would make the fork's
adapter the only one that can ever exist.

**Rule B4 (the adapter reaches the engine).** The production path constructs the fork's
adapter and hands it to the sync session manager as `Arc<dyn DatabaseSyncAdapter>`. Until
that happens, the consumer in `crates/octo-network/src/sync` has only ever been handed a
mock, and nothing in the tree propagates a row.

**Rule B5 (the trait's documented surface is the trait's surface).** The trait's
doc-comment table lists eight methods; the trait has nine — `regenerate_snapshot` is
missing from the table. The table is corrected to match the trait. A trait whose own
documentation miscounts its methods is a defect an implementer reads as a specification.

### Data sovereignty: which database is opened with sync

The tree documents a data-classification vocabulary and never implements it. The
whitepaper names four classifications and an execution policy for each, the
system architecture's privacy-container table adds a **Storage** column, and a
deferred mission records the absence in the tree's own words:

> "A repo-wide search for a privacy-level enum (`PrivacyLevel`, `DataLevel`,
> `Confidential`, `SHARED`) finds nothing in Rust. […] Nothing in the tree can
> represent the distinction. The specification has a vocabulary the implementation
> never adopted."
> — `missions/deferred/rfc-0960-security-section-names-a-constraint-evaluator-nobody-built.md`

**Rule T1 (the tier is a property of the data, not of the node).** Every stored
artifact is in exactly one tier, and the tier is decided by what the data **is**:

| Tier           | Meaning                                       | Carries                               |
| -------------- | --------------------------------------------- | ------------------------------------- |
| **local**      | belongs to one node and is never replicated   | secrets, credentials, private content |
| **replicated** | replicated to a mission's peer set            | verifiable state a peer needs         |
| **public**     | part of the ledger's shared, auditable record | the audit trail and the evidence      |

The whitepaper's classifications map onto these tiers: **PRIVATE** and
**CONFIDENTIAL** are local; **SHARED** is replicated; **PUBLIC** is public. The
mapping is this RFC's, because the tree's own Storage column
(`docs/03-technology/system-architecture.md` §Privacy Containers) names encryption at
rest, which is a different question from replication.

**Rule T2 (a synced database holds no secret).** A database opened with the sync
enabled MUST contain **no secret material** — no private key, no seed, no bearer
token, no session credential, no capability secret.

> **Why this is a hard rule and not a preference.** The WAL is **table-agnostic**:
> `read_wal_range` takes no table filter, and each `WALEntry` carries a
> `table_name` and the row's **post-image**. Opening a database with the sync
> enabled therefore replicates **every row of every table in that file** to every
> peer in the mission. The list of tables a node subscribes to
> (`crates/quota-router-storage/src/sync.rs`) is a subscription hint, not an
> enforcement boundary in the fork. There is no way to sync one table of a file and
> leave another behind.

**Rule T3 (the ledger requires some data to be replicated).** Replication is not only
a disclosure; it is a **requirement**, and for some artifacts it is the whole point
of the tree:

- The **revocation tombstone** MUST be replicated, or a peer cannot refuse a revoked
  capability — which is the wallet tree's own spec ("a revocation that cannot cross a
  node boundary is a revocation on one node").
- The **holder record** MUST be replicated, or a mint on one node is not verifiable on
  another, which RFC-0957-A1 states as its own goal.
- The **audit chain and the slash evidence** MUST be replicated, or the ledger cannot
  be audited after the fact — RFC-0855p-b requires the evidence to be gossiped to all
  mission participants and stored for a stated retention.

What these rows hold is public key material, hashes and signatures. Replicating them
discloses nothing that was not already verifiable by anyone who holds the capability.

**Rule T4 (the tier decides the open).** A database is opened with the sync enabled
**iff** its tier is replicated or public. A local-tier database is opened without it,
always, and no configuration may turn it on. A database whose tier is **not stated**
is local until it is stated: the default is the safe one.

**Rule T5 (the tree has no classification type, and this RFC does not invent one).**
The four-flag vocabulary exists in the whitepaper, in `CLAUDE.md` and in three RFCs,
and in no Rust type. The only implemented privacy-level type is
`MissionPrivacy { Private, Public }` (`octo-sync/src/mission_crypto.rs`), and it is a
**carrier**-level switch — a private mission's payloads are encrypted in transit —
not a storage-tier decision. This RFC therefore states the tier rule in terms of
**secret material versus verifiable state**, which is checkable today, and names the
missing classification type as Future Work F6.

**Rule T6 (the tier is enforced, not documented).** The set of stores that may be
opened with the sync enabled is an **allowlist**, and a lint fails the build when a
table with secret-bearing columns is added to a store on it. The allowlist and the
lint are the machine-checkable form of Rules T2 and T4.

The tier of the tree's stores, as it stands:

| Store                                                                                              | Tier       | Opened with sync?                                            |
| -------------------------------------------------------------------------------------------------- | ---------- | ------------------------------------------------------------ |
| Holder registry (`holder_registry`, tombstone)                                                     | replicated | **yes** — the subject of this RFC                            |
| DID registry, reputation, vault, audit, policy                                                     | replicated | **yes** — verifiable state only                              |
| Spend ledger (`spend_ledger`)                                                                      | replicated | **yes** — balances and hashes only                           |
| Wallet identity index (`store.json`)                                                               | replicated | it is a file, not a database; it holds public keys only      |
| Matrix session store (`access_token`, `refresh_token`)                                             | local      | **never**                                                    |
| Telegram MTProto session (`auth_key`)                                                              | local      | **never**                                                    |
| WhatsApp adapter store (`noise_key`, `identity_key`, `adv_secret_key`, `msg_secrets`, `tc_tokens`) | local      | **never**                                                    |
| WhatsApp query store (message bodies)                                                              | local      | **never**                                                    |
| `outbox.payload` (typed to carry a capability token and a bearer capsule)                          | local      | **never** — until the credential-bearing bytes are split out |

The last row is a latent sink rather than a live one: no writer for the outbox
exists in the tree, and the crate's own `Debug` implementation already redacts the
payload as credential-bearing. The table gives a secret a home in a store whose
sibling tables are replicated, and that is exactly the shape Rule T2 forbids.

### Convergence and terminality

**Rule C1 (the state after both equals the state after the row).** Let `n` be a notice and
`r` the row the writer committed for the same revocation, and let `S(x)` be the peer's
registry state. Then `S(apply(apply(S₀, n), r)) = S(apply(S₀, r))`.

**Rule C2 (the row after the notice does not clear it).** A row that carries no tombstone
MUST NOT remove a tombstone the peer holds. This is Rule W2 seen from the reader's side,
and it is what makes Rule C1 true of a row channel that is not monotone.

**Rule C3 (the notice after the row changes nothing).** A notice for a capability the
peer already holds as revoked leaves the state unchanged.

**Rule C4 (the tombstone is the join).** The peer holds **one** tombstone per revoked
capability, whether it arrived by notice, by row, or by both. The two channels write the
same tombstone, so "did it arrive twice" is not a question the state has to answer.

### Data Structures

```rust
// crates/octo-ident-storage/src/holder_registry.rs — the tombstone table.
// The revocation is an insert-only row. It is never updated, and never deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevocationTombstone {
    /// The capability being revoked — the registry's primary key.
    pub cap_root_hash: [u8; 32],
    /// When the revocation was made, in unix milliseconds.
    pub revoked_at_millis_unix: u64,
    /// The revoker's signature-form DID (RFC-0873 Rule F2).
    pub revoked_by_did: WireDid,
}
```

The table is created by a new migration alongside the registry's own
(`v005__create_holder_registry.sql`), and the holder table's `revoked_at_millis_unix`
column is dropped by the same migration — a **clean break**, under
BLUEPRINT §Compatibility: the old shape is deleted in the same change, with no window
and no dual-write period, because there is no deployment to be compatible with.

The notice itself is RFC-0957-A2's `RevocationRecord`, unchanged:

```rust
// crates/octo-cap-macaroon/src/revocation.rs
pub struct RevocationRecord {
    pub cap_root_hash: [u8; 32],
    pub revoked_by_did: WireDid,
    pub revoked_at_millis_unix: u64,
    pub signature: Ed25519SignatureBytes,
}
```

The peer set:

```rust
// crates/octo-sync-binding/src/peer_set.rs — the named peer set.
pub struct SyncPeerSet {
    /// The mission the set is bound to (RFC-0862's mission binding).
    pub mission_id: MissionId,
    /// The peers the writer serves. Membership is a grant of read access (Rule S2).
    pub peers: Vec<SyncPeer>,
}

pub struct SyncPeer {
    pub peer_id: SyncPeerId,
    pub endpoint: PeerEndpoint,
}

/// Where a peer is reached: the transport's own address for it, opaque to
/// this model.
pub type PeerEndpoint = Vec<u8>;
```

### Algorithms

**The notice apply** (the peer, on receiving a notice):

```text
1. Decode the notice. A decode failure is a refusal, and the peer reports it.
2. Verify the signature under revoked_by_did. A failure is a refusal (Rule N2).
3. Check the authority (Rules N1, N6): holder, issuer, or a delegate with a live caveat.
   A failure is a refusal, and the capability stays active at the peer.
4. Look up the holder row by cap_root_hash. If there is none, refuse (Rule N5):
   the notice never creates a record.
5. If a tombstone for cap_root_hash already exists, stop: the state is unchanged
   (Rules N4, C3).
6. Insert the tombstone. It is insert-only, so step 6 is the only way a tombstone
   is ever written, and step 5 is what makes it idempotent.
```

**The row apply** (the peer, on applying a WAL entry or a snapshot segment):

```text
1. Apply the row through the adapter (RFC-0862's contract): the apply is idempotent
   and does not advance the LSN on a replay.
2. If the row is a tombstone row, it is inserted. A tombstone that already exists is
   a no-op.
3. If the row is a holder row, it is written as it comes. It carries no tombstone and
   MUST NOT remove one (Rule W2, Rule C2).
```

**The convergence check** (a peer that has applied both):

```text
state_after_both = apply(apply(initial, notice), row)
state_after_row  = apply(initial, row)
assert state_after_both == state_after_row
```

The equality holds because the tombstone is insert-only (step 3 of the row apply cannot
remove it) and because the notice is refused for a capability the peer does not hold.

### Lifecycle Requirements

The actors in this RFC are stateless per node; the stateful actor is the **peer's sync
session**, and its state machine is RFC-0862's (`SyncLifecycle`, seven states). This RFC
adds no state and no transition to it.

**Rule L1 (the tombstone is not a lifecycle).** A revocation has no state machine: it is
present or absent, and it never leaves. There is no "un-revoked" state, no expiry, and no
transition out of revoked. A future RFC that wants one of those is proposing a different
fact, and the tombstone's insert-only shape is what it would have to change.

### Determinism Requirements

- The tombstone's write is a deterministic function of the notice or the row and the
  peer's current state. Two peers that have applied the same inputs hold the same rows.
- The notice's signed bytes are the record's canonical encoding with the signature slot
  zeroed (RFC-0957-A2's Rule R6) — one signing convention across the substrate.
- **The tombstone carries a timestamp, and the timestamp orders nothing.**
  `revoked_at_millis_unix` is the revoker's wall clock. It is informational: it MUST
  NOT be used to order two revocations, to decide which of two records is newer, or to
  expire anything. The writer's LSN orders rows; the notice carries no LSN. Two
  revocations of two different capabilities are unordered, and a peer that needs an order
  gets it from the row channel.
- No wall clock appears in the state machine, in the peer set, or in the convergence
  check.

### RFC-0008 Execution Class Mapping

| Operation                               | Class | Rationale                                                                                   |
| --------------------------------------- | ----- | ------------------------------------------------------------------------------------------- |
| Apply a WAL entry or a snapshot segment | A     | the order and the result are determined by the LSN; two peers applying the same entry agree |
| Apply a tombstone from a row            | A     | an insert-only row; the result is a function of the input and the peer's state              |
| Apply a notice                          | A     | signature verification and the tombstone write are deterministic                            |
| Verify a notice's signature             | A     | Ed25519 over canonical bytes                                                                |
| Relay a notice                          | C     | a network act; it carries no consensus-relevant state                                       |
| Advance the LSN watermark               | A     | a function of the applied entries                                                           |
| Configure the peer set                  | C     | an operator act, outside any consensus path                                                 |

### Error Handling

| Condition                               | Behaviour                                                                     | Recovery                                         |
| --------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------ |
| The notice does not decode              | refuse the notice; the peer stays as it was                                   | the next notice for the same capability is tried |
| The signature does not verify           | refuse the notice; **the capability stays active** at the peer (Rule N6)      | none; a forged notice is never retried           |
| The authority check fails               | refuse the notice; **the capability stays active** at the peer                | none                                             |
| The peer does not hold the capability   | refuse the notice; no row and no tombstone is written (Rule N5)               | the row channel may deliver the record later     |
| The notice is a duplicate               | no-op; the state is unchanged (Rules N4, C3)                                  | none                                             |
| A row arrives that carries no tombstone | the holder row is written; an existing tombstone is **not** removed (Rule C2) | none                                             |
| The peer cannot authenticate the writer | the peer is not served; the session terminates (RFC-0862's auth failure)      | re-authenticate                                  |
| The peer misses the WAL window          | catch-up by LSN range, or by snapshot (Rule W5)                               | automatic                                        |

## Performance Targets

| Metric                     | Target | Notes                                                |
| -------------------------- | ------ | ---------------------------------------------------- |
| Notice convergence         | ≤ 30 s | across N peers; RFC-0957-A1's G4 metric              |
| Row convergence (WAL tail) | ≤ 5 s  | a peer that is online and within the WAL's retention |
| Row convergence (snapshot) | ≤ 60 s | 1M rows, per RFC-0862's Phase 2 target               |
| Tombstone write            | ≤ 1 ms | an insert against the primary key                    |
| Notice verification        | ≤ 5 ms | one Ed25519 verification plus the authority check    |

## Implicit Assumptions Audit

| Assumption                                                    | Where Relied Upon       | Blast Radius if False                                                                         | Mitigation / Status                                                                                                                                                |
| ------------------------------------------------------------- | ----------------------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The writer is honest                                          | Rule W3, Rule W6        | a malicious writer can revoke anything it likes; the peers' state is worthless                | RFC-0862's trust model: the writer is trusted by configuration, and the peer authenticates it by the mission key. The registry's writer is the operator's own node |
| The operator configures the peer set correctly                | Rule S1                 | a peer in the set can read the registry it should not                                         | configuration, not advertisement (Rule S2); the peer set is a grant of read access and is audited as one                                                           |
| The peer set is not empty and not stale                       | Rule S1                 | a revocation reaches nobody; the model silently does nothing                                  | the convergence measurement (G1) is the peer set's health check; an empty set is an operator-visible configuration state                                           |
| The revoker's clock is roughly right                          | Rule N1 (the timestamp) | a wrong timestamp, and nothing else — the timestamp orders nothing (Determinism Requirements) | the timestamp is informational by rule; it is never used to order, expire or compare                                                                               |
| The notice arrives before the row, or after it, or not at all | Rules N3, C1–C3         | if the two disagree, the peer holds two answers                                               | the tombstone (Rule W2) and the convergence rules C1–C3; and the notice is never required for completeness (G4)                                                    |
| The fork's `sync` feature implements the current trait        | Rules B3, B4            | the adapter does not compile against the trait, and the binding does not land                 | the fork's adapter implements every method of the trait as it stands; the trait's surface is corrected by Rule B5 before the feature is enabled                    |
| The WAL's retention is longer than the longest outage         | Rule W5                 | a peer that was away too long must resync from a snapshot, which is slower                    | RFC-0862's snapshot catch-up; stated here as a risk, not a hidden one                                                                                              |
| The registry's table set is stable across nodes               | Rule W1                 | a schema drift aborts the apply (RFC-0862's schema-drift error)                               | RFC-0862's `E_SYNC_SCHEMA_DRIFT` terminates the session; schema migration is RFC-0862's Future Work                                                                |
| Every store's tier is stated, and the tier is the right one   | Rules T1, T4            | a credential-bearing store is replicated to every peer in the mission                         | the tier defaults to local until it is stated (Rule T4), and the allowlist lint fails the build when a secret-bearing table joins a synced store (Rule T6)         |
| Peers run a version that understands the notice               | Rules N1, N6            | an old peer ignores the notice kind and converges by the row channel only                     | the notice is an envelope payload kind; the kind is the version, and an unknown kind is refused by the envelope path                                               |
| The peer set's members are reachable                          | Rule S1                 | a notice does not arrive; the row channel still converges                                     | the two channels are independent by design (G4)                                                                                                                    |

## Security Considerations

**Consensus attacks.** None of these operations is consensus-critical: the row channel's
applies are Class A but no consensus path reads the registry's replicated state.

**Economic exploits.** A capability is a bearer instrument; a revocation is the
instrument's death. The exploit this model forecloses is the one the tree already names:
a peer that applies a _stale_ copy of the record and clears the revocation, leaving the
holder able to spend a revoked capability. Under the tombstone, the stale copy cannot
clear it — there is nothing to clear.

**Proof forgery.** No proofs are involved. The notice carries an Ed25519 signature, and
the peer verifies it under the DID the record names.

**Replay attacks.** Replaying a notice is a no-op (Rule N4): the tombstone is
insert-only and the second insert finds it present. Replaying a **row** is a no-op by
RFC-0862's contract — the apply is idempotent and does not advance the LSN on a replay.
Replaying a notice to a peer that has since been restored from an older snapshot is the
interesting case: the tombstone is gone, and the replayed notice re-applies it. That is
the notice channel doing its job, and it is why the notice channel is signed.

**Determinism violations.** The tombstone's write is deterministic. The notice's
timestamp is not ordered, so a skew cannot reorder anything. The convergence check is an
equality of states, and both sides of it are deterministic functions of their inputs.

**Downgrade.** An attacker who can suppress notices slows the propagation; the row
channel still converges. An attacker who can suppress the WAL **and** the notices hides
the revocation entirely — which is a property of the writer being trusted by
configuration, and is why the peer set is authenticated (Rule S2) rather than
discovered.

**The one new attack surface this model opens.** Two channels mean two paths by which a
stale copy can arrive. The tombstone is the answer, and Rule W2 is where it is stated.

**The disclosure surface the tier rule closes.** The sync's disclosure surface is not
the notice and it is not the envelope: it is **the database file**. The WAL is
table-agnostic and carries post-images, so opening a store with the sync replicates
every row of every table in it to every peer in the mission. The tree holds such
stores — the Matrix session store with its access and refresh tokens, the Telegram
MTProto session with its 256-byte `auth_key`, the WhatsApp adapter store with the noise,
identity and advanced-secret keys and the message secrets. None of them is a ledger
artifact, and none of them may ever be replicated. Rule T2 says so; Rule T4 makes the
tier decide the open; Rule T6 makes the rule a lint rather than a sentence.

## Adversarial Review

| Threat                                           | Impact | Mitigation                                                                                                        |
| ------------------------------------------------ | ------ | ----------------------------------------------------------------------------------------------------------------- |
| A stale row clears a revocation                  | High   | the tombstone is insert-only (Rule W2); a row without one removes none                                            |
| A forged notice revokes a capability             | High   | the signature is verified and the authority is checked before the write (Rules N2, N6)                            |
| A notice for an unknown capability inserts a row | Medium | the notice never creates a record (Rule N5)                                                                       |
| A duplicate notice is applied twice              | Low    | the second apply finds the tombstone and stops (Rule N4)                                                          |
| The notice channel is suppressed                 | Medium | the row channel converges independently (G4, Rule P2)                                                             |
| The WAL channel is suppressed                    | Medium | the notice still applies the revocation (Rule N3); completeness is lost, and the writer's trust is the residual   |
| An unauthenticated peer joins the set            | High   | the peer set is configured, not advertised (Rules S1, S2)                                                         |
| A notice replays after a restore                 | Medium | the replay re-applies a tombstone the restore removed — the notice is signed and the revocation is true (Rule N4) |
| Two `stoolap` copies make the adapter useless    | Medium | Rule B1 settles the pin before the binding is attempted                                                           |
| A stale peer cannot understand the notice        | Low    | the notice is a payload kind; the envelope refuses an unknown kind; the row channel carries the peer              |
| A secret-bearing table joins a synced store      | High   | the allowlist lint fails the build (Rule T6); the tier is local until it is stated (Rule T4)                      |

## Adversary Analysis

**Decision 1 — the row-delivered revocation is applied as the writer's revocation, with
no per-record signature.**

1. _Who benefits from breaking it?_ An attacker who holds a delegated authority over one
   capability and wants it revoked on every peer without the writer's involvement.
2. _What does it cost them?_ Nothing: the writer is the only node that writes the
   registry, so the attacker must first get the writer to write the row — which is the
   writer's decision under the authority rules.
3. _What do they gain if successful?_ A revocation the writer did not make — a capability
   the holder still holds is dead at every peer.
4. _Our defense and its cost:_ the writer is the sole writer (Rule W3), the row channel is
   authenticated by the mission key (Rule S2), and the writer's own revoke path runs the
   authority check before it writes. The cost to legitimate operation is a **single
   writer** — the model does not scale to many writers, and does not claim to.
5. _Residual risk, and is it acceptable?_ A compromised writer can revoke anything.
   That is the writer's authority, and it is the price of the single-leader model the
   tree already runs. Acceptable for a registry whose writer is the operator's own node;
   it would not be acceptable for a registry with mutually distrusting writers, and that
   is RFC-0862's Future Work F1, not this RFC's problem.

**Decision 2 — the notice may be applied before the row.**

1. _Who benefits from breaking it?_ An attacker who can inject a valid-looking notice for
   a capability the peer holds, to kill it early.
2. _What does it cost them?_ They need a signature the peer's `revoked_by_did` verifies
   under — that is, the holder's, the issuer's, or a delegate's key.
3. _What do they gain if successful?_ A capability revoked at the peer before the writer
   has committed anything.
4. _Our defense and its cost:_ the signature and the authority check (Rules N2, N6) and
   the refusal for an unknown capability (Rule N5). The defense is the signature; the cost
   is that a **legitimate** revocation applied early is irreversible — which is why a
   revocation is terminal (RFC-0957-A2's Rule R12) and why that rule is not relaxed here.
5. _Residual risk:_ a delegation that has expired but whose caveat was not checked by the
   peer. The peer checks the caveat's expiry (Rule N6), so the residual is the peer's
   implementation of the caveat check, which is a correctness requirement, not a policy.

**Decision 3 — the revocation is a tombstone and the holder column is retired.**

1. _Who benefits from breaking it?_ An attacker holding an older copy of a holder row,
   hoping to replay it and resurrect a revoked capability.
2. _What does it cost them?_ Nothing; a replay is free.
3. _What do they gain if successful?_ A revoked capability becomes spendable again.
4. _Our defense and its cost:_ the tombstone (Rule W2). The cost is a **schema change**
   and one extra insert on the revoke path; the benefit is that the reader's apply path
   needs no special case at all, which is the property that makes the model hold.
5. _Residual risk:_ a peer whose database was restored to a snapshot taken **before** the
   revocation, and which never receives the notice, holds a capability that is revoked
   upstream. The residual is the writer's trust (Decision 1) and the notice's arrival.
   It is stated, not closed.

**Decision 4 — the timestamp orders nothing.**

1. _Who benefits from breaking it?_ An attacker who can make a peer's clock look late
   or early relative to the writer's.
2. _What does it cost them?_ Nothing; the timestamp is the revoker's own.
3. _What do they gain if successful?_ A peer that expires a revocation early, or orders
   two revocations wrongly.
4. _Our defense and its cost:_ the timestamp is informational by rule (Determinism
   Requirements), and the ordering is the LSN's. The cost is that a peer cannot answer
   "which revocation came first" from the notice channel alone — it must ask the row
   channel.
5. _Residual risk:_ a future rule that wants chronological order across capabilities.
   That rule must use the LSN, not the clock.

## Economic Analysis

A revocation is the death of a bearer instrument, and the instruments this model
propagates are capability tokens that carry a price. The economic attack this model
forecloses is the double-spend: a holder whose capability was revoked on the writer
spends it at a peer that has not learned of the revocation. Under this model the peer
learns of it in ≤ 30 s by the notice, and eventually by the row.

This RFC does not introduce a new role and does not change any stake requirement. For
any future RFC that puts participants behind this propagation path, the dual-stake
requirement applies: 1,000 OCTO global stake plus the role-specific stake per
`docs/04-tokenomics/token-design.md`.

## Compatibility

**The tree is pre-production.** There is no deployment, no testnet, no generated DID and
no stored DID. This RFC states a **clean break**, and specifies no window, no dual-write
period and no deprecation schedule.

The breaks this RFC makes:

1. **The holder registry's `revoked_at_millis_unix` column is deleted**, in the same
   change that introduces the tombstone table. A registry written by the old shape is
   not read by the new one; the migration that introduces the tombstone table migrates
   the rows and the column goes with it.
2. **`sync_peers` stops being a stub.** The stub returns `Ok(())` and names a completed
   mission as its owner. When the notice channel lands, the stub is **deleted** and the
   method becomes the fan-out. Until then it stays a stub — and RFC-0957-A2's Rule R14
   requires it to say so in a way that cannot be read as done.

**The wire discipline holds.** The notice travels as an envelope payload kind; a change to
its shape gets a new kind id, and the kind is the version. This RFC introduces no new
envelope kind: the notice rides the envelope RFC-0871 defines.

## Test Vectors

| ID         | Input                                                                                    | Expected                                                                                              |
| ---------- | ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| TV-0977-1  | A revokes capability C; the writer's WAL holds the tombstone row; the peer applies it    | the peer's `lookup_active(C)` refuses; the peer holds one tombstone                                   |
| TV-0977-2  | The same revocation, delivered as a notice first, then the row                           | one tombstone; the state equals the state from TV-0977-1 (Rule C1)                                    |
| TV-0977-3  | The same revocation, delivered as the row first, then the notice                         | one tombstone; the state is unchanged by the notice (Rule C3)                                         |
| TV-0977-4  | The peer applies a **pre-revocation** holder row after the tombstone exists              | the tombstone survives; the capability stays revoked (Rule C2)                                        |
| TV-0977-5  | A notice whose signature does not verify                                                 | refused; the capability stays **active**; no tombstone is written (Rule N6)                           |
| TV-0977-6  | A notice from a delegate whose caveat has expired                                        | refused; the capability stays **active** (Rule N6)                                                    |
| TV-0977-7  | A notice for a capability the peer does not hold                                         | refused; no row and no tombstone are written (Rule N5)                                                |
| TV-0977-8  | The same notice delivered twice                                                          | one tombstone; the second delivery changes nothing (Rule N4)                                          |
| TV-0977-9  | A stale **active** holder row gossiped to a peer that holds the tombstone                | refused or applied as a row; the tombstone survives (Rule P5, Rule C2)                                |
| TV-0977-10 | The peer is offline across the revocation and catches up by snapshot                     | the peer converges to the writer's state, including the tombstone (Rule W5)                           |
| TV-0977-11 | The peer is offline and the WAL's retention has passed; it catches up by snapshot        | the peer converges; the tombstone is present (Rule W5, Rule C2)                                       |
| TV-0977-12 | The notice's `revoked_at_millis_unix` is in the future by a year                         | accepted; the timestamp changes nothing; the revocation holds (Determinism Requirements)              |
| TV-0977-13 | The peer set contains a peer that cannot authenticate against the mission key            | the peer is not served; the session terminates (Rule S2)                                              |
| TV-0977-14 | `cargo metadata` over the workspace                                                      | exactly one `stoolap` package in the graph (Rule B1)                                                  |
| TV-0977-15 | The trait's doc-comment table versus the trait's methods                                 | the table lists every method (Rule B5)                                                                |
| TV-0977-16 | A table with a secret-bearing column is added to a store on the sync allowlist           | the build fails (Rule T6)                                                                             |
| TV-0977-17 | Every store in the tree, checked against the tier table                                  | each is local or replicated as the table states, and no local store is opened with the sync (Rule T4) |
| TV-0977-18 | A database holding the Matrix, Telegram or WhatsApp session stores, opened with the sync | the store is not on the allowlist and cannot be opened with the sync (Rules T2, T4)                   |

## Alternatives Considered

| Approach                                     | Pros                                                                                                                                      | Cons                                                                                                                                                |
| -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Both channels (chosen)**                   | the row channel gives completeness and any-row propagation; the notice gives attribution and latency; the tombstone keeps them convergent | two paths to apply a fact, and the convergence has to be proven rather than assumed                                                                 |
| Row channel only                             | one path, one truth, table-agnostic                                                                                                       | no attribution: a WAL entry says only that the writer wrote it; a delegated revocation's evidence never travels; revocation latency is the WAL's    |
| Notice channel only (RFC-0957-A2 as drafted) | small, record-shaped, carries the signature and the authority                                                                             | no completeness: a peer that missed a notice never converges; a snapshot catch-up is unmapped; one fact per protocol                                |
| Gossip every row                             | one mechanism                                                                                                                             | the tree's own §Architectural Principles call out parallel abstractions; a per-row gossip protocol duplicates the sync protocol that already exists |
| Both, without the tombstone                  | the schema stays as it is                                                                                                                 | **unsafe**: a stale row clears the revocation, which is exactly the failure this RFC exists to prevent                                              |

## Implementation Phases

### Phase 1 — The build

- Settle the `stoolap` pin so the build carries one package (Rule B1).
- Correct the trait's method table (Rule B5).
- Create `crates/octo-sync-binding`, which owns the fork's `sync` feature (Rule B2), and
  hand the adapter to the sync session manager (Rule B4).
- **The allowlist.** The stores that may be opened with the sync become an allowlist,
  and a lint fails the build when a secret-bearing table joins one of them (Rules T2,
  T4, T6). This lands with the feature, not after it: the feature is what makes a
  store's tier load-bearing.

### Phase 2 — The registry's storage

- Add the tombstone table and its migration; retire the holder row's
  `revoked_at_millis_unix` column (Rule W2) — a clean break.
- Move `revoke` and `lookup_active` onto the tombstone.
- Give the registry a file-backed, sync-enabled database, and say plainly what an
  in-memory registry is (Rule W1).

### Phase 3 — The notice channel

- The `RevocationRecord` type and its canonical bytes (RFC-0957-A2's Rules R5–R6).
- The notice apply, with the signature check, the authority check and the tombstone
  write (Rules N1–N6).
- The named peer set and its configuration (Rules S1–S3).
- Replace the `sync_peers` stub with the fan-out, and delete the stub.

### Phase 4 — The proofs

- The two-node convergence test: the notice and the row, in both orders, and the
  equality of the states (Rules C1–C4).
- The terminality tests: the stale row, the stale active record, the duplicate.
- The attribution tests: the forged signature, the expired delegation, the unknown
  capability.

### Phase 5 — The text

- Apply the amendment set to RFC-0957-A2 §3.5 and to RFC-0862's §Key Files to Modify.
- Record the tombstone's schema change in RFC-0957-A1's artifact description.

## Key Files to Modify

| File                                                                   | Change                                                                                   |
| ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `crates/octo-ident-storage/src/holder_registry.rs`                     | the tombstone table, the revoke path, the real `sync_peers`                              |
| `crates/quota-router-storage/migrations/`                              | the tombstone's migration; the holder table's `revoked_at_millis_unix` column is dropped |
| `crates/octo-cap-macaroon/src/holder_registry.rs`                      | the trait's `revoke` and `lookup_active` semantics on the tombstone                      |
| `crates/octo-cap-macaroon/src/revocation.rs`                           | the `RevocationRecord` (RFC-0957-A2's Rule R5)                                           |
| `crates/octo-sync-binding/`                                            | the new crate that owns the fork's `sync` feature and the peer set                       |
| `octo-sync/src/adapter.rs`                                             | the trait's doc-comment table (Rule B5); the trait itself is unchanged                   |
| `crates/octo-network/src/sync/`                                        | the bridge that carries the notice, and the production adapter it is handed              |
| `Cargo.toml`                                                           | the `stoolap` pin (Rule B1)                                                              |
| `crates/quota-router-storage/src/sync.rs`                              | the replicated-table list becomes an enforcement allowlist, not a hint (Rule T6)         |
| `scripts/`                                                             | the lint that fails when a secret-bearing table joins a synced store (Rule T6)           |
| `rfcs/draft/economics/0957-a2-revocation-authority-and-convergence.md` | the amendment to §3.5                                                                    |
| `rfcs/accepted/networking/0862-stoolap-data-sync.md`                   | the amendment to §Key Files to Modify                                                    |

## Future Work

- **F1 — the two RFCs numbered 0862.** The data-sync protocol and the writer-election
  bootstrap are both Accepted and both carry the number. This document names the title
  where the number alone is ambiguous; the tree's fix is to renumber one of them, and the
  references to it are updated in the same change.
- **F2 — RFC-0957-A1's phantom cites.** It cites four sections of RFC-0862 that do not
  exist — the Gossip Envelope and Gossip Heartbeat sections, `delta_log` and `peer_set`.
  The references are to a document that was never written, and the code agrees with the
  absence: the record-level apply path verifies no signature.
- **F3 — multi-writer.** Rule W3 assumes one writer per registry. RFC-0862 defers the
  multi-leader model to its own Future Work.
- **F4 — the snapshot indexer.** RFC-0862's Phase 2 catch-up needs a per-table snapshot
  indexer; it is a separate mission there and is not re-opened here.
- **F5 — the second fact.** Rule D3 says the model is generic. A second fact — a paid
  query's answer, a settlement receipt — is a second application of these rules.
- **F6 — the classification type.** The whitepaper's four flags have no Rust type, and
  the tree's own deferred mission records the absence. Rule T5 states the tier rule in
  terms of secret material so that it is enforceable today, but the type — a
  `DataClassification` of PRIVATE / CONFIDENTIAL / SHARED / PUBLIC, and the execution
  policy that rides on it — belongs to the RFC that owns data classification, which does
  not exist yet. The whitepaper's v0.1 draft and its v1.0 revision disagree on the
  vocabulary as well: v0.1 has two buckets and v1.0 has four, and the tree's own
  `CLAUDE.md` follows the four. That divergence is a fact for that RFC to settle.
- **F7 — the outbox payload.** The `outbox` table's `payload` column is typed to carry
  a capability token and a bearer capsule, in a store whose sibling tables are
  replicated. Rule T2 says the credential-bearing bytes must be split out of a
  replicated store; doing it is a change to the outbox's schema and to RFC-0955's
  payload rules, and it is not this RFC's to make.

## Rationale

The tree had two answers to one question, in two repositories, at two seams, and neither
was wrong on its own terms. The row channel is the better answer to _"how does state
reach a peer"_, because it is table-agnostic and it has a completeness measure. The
notice channel is the better answer to _"how does a peer know who did this"_, because a
signature is the only evidence that travels.

Taking one of them would have meant deleting the other's reasoning. The row-only model
would have had to answer the attribution question with "the writer said so", which is
true and insufficient for a delegated revocation. The notice-only model would have had
to build a completeness mechanism — a snapshot protocol, a catch-up, an LSN — that
already exists and is already specified.

The reason the model needs a tombstone rather than a column is the reason it needed two
channels to be reconciled at all: a column is mutable, and the row channel applies whole
rows. The tombstone is not a nicety; it is the reason the two channels can both exist.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                 |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-29 | Initial draft: the two-channel propagation model, the tombstone, the peer set, the build requirements, and the amendment set for RFC-0957-A2 §3.5 and RFC-0862's §Key Files to Modify.                  |
| 0.2     | 2026-11-29 | Adds the data-sovereignty rule: Rules T1–T6, the store tier table, the two design goals G8 and G9, the vectors TV-0977-16 to TV-0977-18, and the future work F6 and F7. The amendment set is unchanged. |

## Related RFCs

- RFC-0862 (Networking): Stoolap Data Sync Protocol — the row channel
- RFC-0862 (Networking): Writer Election and Bootstrap Integration — **not** the one this
  document means; the collision is Future Work F1
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope the notice
  travels in
- RFC-0873 (Networking): DID String Forms — the signature-form DID a notice names
- RFC-0852 (Networking): Deterministic Gossip Protocol — the transport the notice rides
- RFC-0957-A1 (Economics): Holder Registry and Catalog Storage — the registry
- RFC-0957-A2 (Economics): Revocation Authority and Revocation Convergence — the draft
  this document supersedes on acceptance

## Related Use Cases

- [Stoolap Data Sync via CipherOcto Network](../../../docs/use-cases/stoolap-data-sync-via-cipherocto-network.md)

## Appendices

### A. The two channels, side by side

|                                      | The row channel                           | The notice channel                   |
| ------------------------------------ | ----------------------------------------- | ------------------------------------ |
| Carries                              | the committed row                         | the signed notice of it              |
| Transport                            | RFC-0862's WAL tail and snapshot segments | the envelope, over the gossip        |
| Completeness                         | yes — the LSN watermark                   | no                                   |
| Attribution                          | no — "the writer wrote this"              | yes — the revoker's signature        |
| Can create a record                  | yes — it is a row                         | no (Rule N5)                         |
| Can clear a tombstone                | no — the tombstone is insert-only         | no (Rule P5)                         |
| Requires the peer to hold the record | no                                        | yes (Rule N5)                        |
| Fails closed when                    | the schema drifts, or the LSN regresses   | the signature or the authority fails |
| Measured by                          | the LSN watermark                         | the 30-second convergence metric     |

### B. The amendments this RFC makes on acceptance

| amended document                                                       | what is amended                                                        |
| ---------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| RFC-0957-A2 §3.5, Rules R14, R15 and R16                               | the fan-out is the notice channel of a two-channel model, not the sync |
| RFC-0862 (Networking): Stoolap Data Sync Protocol §Key Files to Modify | the fork's `sync` feature is enabled by the binding crate              |

Both replacements are stated once, in §Status, and are not repeated here.
